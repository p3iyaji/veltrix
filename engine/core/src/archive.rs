//! Deterministic release archives (Deployment Spec §6.1, §7.3; E18-10).
//!
//! Two kinds of release are a `tar.gz` rather than an image:
//! - **static:** the output folder of a `static_build` stage ([`from_dir`]);
//! - **release directory** (Laravel): the app directory of the built, tested image, copied out
//!   of a container that is created and never started ([`from_image`]).
//!
//! The same files always give the same archive, so the archive's SHA-256 is the release's
//! identity (`release.digest`, DP3) (owner decisions 2026-12-15):
//! - entries sorted by path (bytes), with every parent folder present;
//! - modification times 0, owner and group 0 without names, no extended attributes;
//! - modes normalised: folders and executable files `0755`, other files `0644`, links `0777`;
//! - gzip without a file name or time, the "unknown" OS byte and a fixed level.
//!
//! The first entry is [`MANIFEST`] (`.veltrix-manifest`): JSON listing every other entry, with
//! each file's size, mode and SHA-256 and each link's target. Extracted into `releases/<rid>/`
//! it is what the server-side checks verify (§7.3).
//!
//! Refused (`JOB_ARCHIVE_REFUSED`): more than [`MAX_ENTRIES`] entries or [`MAX_BYTES`] of file
//! contents; devices, sockets and pipes; symbolic links that are absolute or lead outside the
//! archive; names that aren't UTF-8 or that clash with the manifest. Files are never followed
//! through links, and a file that changes while it is archived fails the archive.

use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use bollard::Docker;
use bollard::models::{ContainerCreateBody, HostConfig};
use bollard::query_parameters::{
    CreateContainerOptions, DownloadFromContainerOptionsBuilder, RemoveContainerOptions,
};
use flate2::{Compression, GzBuilder};
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::artefacts::{self, Store};
use crate::cancel::{CancelToken, Cancelled};
use crate::db::Database;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::{hex, uuid_string};
use crate::runtime::container::{Labels, runtime_error};

/// The manifest's name, at the top of the archive.
pub const MANIFEST: &str = ".veltrix-manifest";
/// File contents allowed in one archive, uncompressed (2 GiB).
pub const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Entries allowed in one archive (files, folders and links).
pub const MAX_ENTRIES: usize = 200_000;
/// gzip level: the default, a balance for outputs up to [`MAX_BYTES`].
const LEVEL: u32 = 6;
/// gzip's "unknown" operating system, so the host doesn't change the bytes.
const OS_UNKNOWN: u8 = 255;

/// What the archive holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Static,
    ReleaseDirectory,
}

impl Kind {
    fn artefact(self) -> artefacts::Kind {
        match self {
            Self::Static => artefacts::Kind::StaticArchive,
            Self::ReleaseDirectory => artefacts::Kind::ReleaseArchive,
        }
    }
}

/// `.veltrix-manifest`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Manifest {
    pub version: u32,
    pub kind: Kind,
    /// The image a release directory was copied from (its ID).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_image: Option<String>,
    /// Every entry but the manifest, in archive order.
    pub entries: Vec<Entry>,
}

/// One entry of the manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Entry {
    Directory {
        path: String,
    },
    File {
        path: String,
        size: u64,
        /// `0644` or `0755`.
        mode: String,
        /// Hex SHA-256 of the contents.
        sha256: String,
    },
    Symlink {
        path: String,
        target: String,
    },
}

/// A finished archive in the artefact store.
#[derive(Debug, Clone)]
pub struct Archive {
    /// `sha256:<hex>` of the `tar.gz`: the release's identity.
    pub digest: String,
    /// Size of the `tar.gz`.
    pub size: u64,
    pub path: PathBuf,
    /// Regular files archived.
    pub files: u64,
    /// Their total size, uncompressed.
    pub bytes: u64,
    pub manifest: Manifest,
}

fn refused(why: impl Into<String>) -> RpcError {
    let why = why.into();
    RpcError::veltrix(
        "JOB_ARCHIVE_REFUSED",
        format!("The build output can't be archived: {why}"),
        json!({ "reason": why }),
    )
}

fn failed(why: impl std::fmt::Display) -> RpcError {
    RpcError::veltrix(
        "JOB_ARCHIVE_FAILED",
        format!("The release archive couldn't be written: {why}"),
        json!({}),
    )
}

/// Where a file's contents are read from.
#[derive(Debug, Clone)]
enum Data {
    /// A file in the output folder.
    Disk(PathBuf),
    /// At this offset in the spooled `tar` copied out of a container.
    Spool(u64),
}

#[derive(Debug, Clone)]
enum Node {
    Dir,
    File { size: u64, exec: bool, data: Data },
    Link(String),
}

#[derive(Debug, Clone)]
struct Item {
    path: String,
    node: Node,
}

/// Entries gathered so far, within the limits.
#[derive(Default)]
struct Collected {
    items: Vec<Item>,
    bytes: u64,
}

impl Collected {
    fn push(&mut self, path: String, node: Node) -> Result<(), RpcError> {
        if self.items.len() >= MAX_ENTRIES {
            return Err(refused(format!(
                "it has more than {MAX_ENTRIES} files, folders and links"
            )));
        }
        if let Node::File { size, .. } = &node {
            self.bytes = self.bytes.saturating_add(*size);
            if self.bytes > MAX_BYTES {
                return Err(refused("its files add up to more than 2 GiB"));
            }
        }
        self.items.push(Item { path, node });
        Ok(())
    }
}

/// A relative path made of ordinary `/`-separated names.
fn check_path(path: &str) -> Result<(), RpcError> {
    let ok = !path.is_empty()
        && !path.contains('\0')
        && path
            .split('/')
            .all(|c| !c.is_empty() && c != "." && c != "..");
    if !ok {
        return Err(refused(format!("{path:?} isn't a plain relative path")));
    }
    if path == MANIFEST {
        return Err(refused(format!(
            "it contains a file named {MANIFEST}, which VELTRIX writes itself"
        )));
    }
    Ok(())
}

/// Whether a link at `path` to `target` stays inside the archive (relative, never above the
/// top). A link to a missing entry inside is allowed.
pub(crate) fn link_stays_inside(path: &str, target: &str) -> bool {
    if target.is_empty() || target.starts_with('/') || target.contains('\0') {
        return false;
    }
    let mut at: Vec<&str> = path.split('/').collect();
    at.pop();
    for c in target.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                if at.pop().is_none() {
                    return false;
                }
            }
            name => at.push(name),
        }
    }
    true
}

#[cfg(unix)]
fn executable(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn executable(_: &std::fs::Metadata) -> bool {
    false
}

fn io_failed(e: io::Error) -> RpcError {
    failed(e)
}

/// Lists `root` without following links.
fn walk(root: &Path, out: &mut Collected, token: &CancelToken) -> Result<(), RpcError> {
    match std::fs::symlink_metadata(root) {
        Ok(m) if m.is_dir() => {}
        _ => {
            return Err(refused(format!(
                "the output folder {} is missing or isn't a folder",
                root.display()
            )));
        }
    }
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = stack.pop() {
        token.checkpoint()?;
        for entry in std::fs::read_dir(&dir).map_err(io_failed)? {
            let entry = entry.map_err(io_failed)?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                return Err(refused(format!("a name in {prefix:?} isn't valid UTF-8")));
            };
            let rel = if prefix.is_empty() {
                name.to_owned()
            } else {
                format!("{prefix}/{name}")
            };
            let meta = std::fs::symlink_metadata(entry.path()).map_err(io_failed)?;
            let kind = meta.file_type();
            if kind.is_symlink() {
                let target = std::fs::read_link(entry.path()).map_err(io_failed)?;
                let Some(target) = target.to_str() else {
                    return Err(refused(format!("the link {rel} isn't valid UTF-8")));
                };
                out.push(rel, Node::Link(target.to_owned()))?;
            } else if kind.is_dir() {
                out.push(rel.clone(), Node::Dir)?;
                stack.push((entry.path(), rel));
            } else if kind.is_file() {
                out.push(
                    rel,
                    Node::File {
                        size: meta.len(),
                        exec: executable(&meta),
                        data: Data::Disk(entry.path()),
                    },
                )?;
            } else {
                return Err(refused(format!(
                    "{rel} is a special file (a device, socket or pipe)"
                )));
            }
        }
    }
    Ok(())
}

/// Lists a `tar` copied out of a container, whose entries all sit under `base/`.
fn read_spool(spool: &Path, base: &str, out: &mut Collected) -> Result<(), RpcError> {
    let strip = |raw: &[u8]| -> Result<Option<String>, RpcError> {
        let Ok(p) = std::str::from_utf8(raw) else {
            return Err(refused(
                "a name in the image's app directory isn't valid UTF-8",
            ));
        };
        let p = p.trim_start_matches("./").trim_end_matches('/');
        match p.strip_prefix(base) {
            Some("") => Ok(None),
            Some(rest) if rest.starts_with('/') => Ok(Some(rest[1..].to_owned())),
            _ => Err(refused(format!(
                "the runtime returned an unexpected entry {p:?}"
            ))),
        }
    };
    let file = File::open(spool).map_err(io_failed)?;
    let mut archive = tar::Archive::new(file);
    // Hard links point at an earlier file: its size, mode and data.
    let mut files: HashMap<String, (u64, bool, u64)> = HashMap::new();
    for entry in archive.entries().map_err(io_failed)? {
        let entry = entry.map_err(io_failed)?;
        let Some(path) = strip(&entry.path_bytes())? else {
            continue;
        };
        use tar::EntryType as T;
        match entry.header().entry_type() {
            T::Regular | T::Continuous => {
                let size = entry.size();
                let exec = entry.header().mode().map_err(io_failed)? & 0o111 != 0;
                let at = entry.raw_file_position();
                files.insert(path.clone(), (size, exec, at));
                out.push(
                    path,
                    Node::File {
                        size,
                        exec,
                        data: Data::Spool(at),
                    },
                )?;
            }
            T::Directory => out.push(path, Node::Dir)?,
            T::Symlink => {
                let target = entry.link_name_bytes().unwrap_or_default();
                let Ok(target) = std::str::from_utf8(&target) else {
                    return Err(refused(format!("the link {path} isn't valid UTF-8")));
                };
                out.push(path, Node::Link(target.to_owned()))?;
            }
            T::Link => {
                let target = entry.link_name_bytes().unwrap_or_default();
                let target = strip(&target)?.unwrap_or_default();
                let Some(&(size, exec, at)) = files.get(&target) else {
                    return Err(refused(format!(
                        "{path} is a hard link to {target:?}, which isn't a file before it"
                    )));
                };
                files.insert(path.clone(), (size, exec, at));
                out.push(
                    path,
                    Node::File {
                        size,
                        exec,
                        data: Data::Spool(at),
                    },
                )?;
            }
            T::XGlobalHeader | T::XHeader => {}
            _ => {
                return Err(refused(format!(
                    "{path} is a special file (a device, socket or pipe)"
                )));
            }
        }
    }
    Ok(())
}

/// Checks every path and link, adds missing parent folders and sorts.
fn settle(mut items: Vec<Item>) -> Result<Vec<Item>, RpcError> {
    let mut dirs = BTreeSet::new();
    for item in &items {
        check_path(&item.path)?;
        if let Node::Link(target) = &item.node
            && !link_stays_inside(&item.path, target)
        {
            return Err(refused(format!(
                "the link {} points outside the output ({target})",
                item.path
            )));
        }
        if matches!(item.node, Node::Dir) {
            dirs.insert(item.path.clone());
        }
    }
    let mut missing = BTreeSet::new();
    for item in &items {
        let mut parent = item.path.as_str();
        while let Some((up, _)) = parent.rsplit_once('/') {
            if !dirs.contains(up) {
                missing.insert(up.to_owned());
            }
            parent = up;
        }
    }
    for path in missing {
        items.push(Item {
            path,
            node: Node::Dir,
        });
    }
    items.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
    if let Some(w) = items.windows(2).find(|w| w[0].path == w[1].path) {
        return Err(refused(format!("{} appears twice", w[0].path)));
    }
    Ok(items)
}

/// Reads exactly `size` bytes, hashing them; short reads are an error.
struct Exact<R> {
    inner: R,
    left: u64,
    hash: Sha256,
}

impl<R: Read> Read for Exact<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            return Ok(0);
        }
        let want = buf
            .len()
            .min(usize::try_from(self.left).unwrap_or(usize::MAX));
        let n = self.inner.read(&mut buf[..want])?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "a file got shorter while it was archived",
            ));
        }
        self.hash.update(&buf[..n]);
        self.left -= n as u64;
        Ok(n)
    }
}

fn open_data(data: &Data, spool: Option<&Path>, size: u64) -> io::Result<Exact<File>> {
    let file = match data {
        Data::Disk(path) => open_no_follow(path)?,
        Data::Spool(at) => {
            let mut f = File::open(spool.ok_or_else(|| io::Error::other("no spool"))?)?;
            f.seek(SeekFrom::Start(*at))?;
            f
        }
    };
    Ok(Exact {
        inner: file,
        left: size,
        hash: Sha256::new(),
    })
}

#[cfg(unix)]
fn open_no_follow(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
}

#[cfg(not(unix))]
fn open_no_follow(path: &Path) -> io::Result<File> {
    if std::fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(io::Error::other(
            "a file became a link while it was archived",
        ));
    }
    File::open(path)
}

fn hash_all(
    items: &[Item],
    spool: Option<&Path>,
    token: &CancelToken,
) -> Result<Vec<Entry>, RpcError> {
    let mut entries = Vec::with_capacity(items.len());
    for item in items {
        let path = item.path.clone();
        entries.push(match &item.node {
            Node::Dir => Entry::Directory { path },
            Node::Link(target) => Entry::Symlink {
                path,
                target: target.clone(),
            },
            Node::File { size, exec, data } => {
                token.checkpoint()?;
                let mut r = open_data(data, spool, *size).map_err(io_failed)?;
                io::copy(&mut r, &mut io::sink()).map_err(|e| changed_or_failed(&path, e))?;
                Entry::File {
                    sha256: hex(&r.hash.finalize()),
                    size: *size,
                    mode: if *exec { "0755" } else { "0644" }.to_owned(),
                    path,
                }
            }
        });
    }
    Ok(entries)
}

fn changed_or_failed(path: &str, e: io::Error) -> RpcError {
    if e.kind() == io::ErrorKind::UnexpectedEof {
        refused(format!("{path} changed while it was archived"))
    } else {
        failed(e)
    }
}

/// Bytes counted and hashed on their way to `inner`.
struct Hashing<W> {
    inner: W,
    hash: Sha256,
    written: u64,
}

impl<W: Write> Write for Hashing<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hash.update(&buf[..n]);
        self.written += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn header(kind: tar::EntryType, mode: u32, size: u64) -> tar::Header {
    let mut h = tar::Header::new_gnu();
    h.set_entry_type(kind);
    h.set_mode(mode);
    h.set_size(size);
    h.set_mtime(0);
    h.set_uid(0);
    h.set_gid(0);
    h
}

/// Writes the archive to a private `.part` file, then renames it to its digest.
fn write(
    store: &Store,
    items: &[Item],
    manifest: &Manifest,
    spool: Option<&Path>,
    token: &CancelToken,
) -> Result<(String, u64, PathBuf), RpcError> {
    let part = store.part().map_err(io_failed)?;
    let result = (|| {
        let file = crate::secure_fs::open_private_file(&part).map_err(io_failed)?;
        file.set_len(0).map_err(io_failed)?;
        let hashing = Hashing {
            inner: BufWriter::new(file),
            hash: Sha256::new(),
            written: 0,
        };
        let gz = GzBuilder::new()
            .mtime(0)
            .operating_system(OS_UNKNOWN)
            .write(hashing, Compression::new(LEVEL));
        let mut tar = tar::Builder::new(gz);

        let mut json = serde_json::to_vec(manifest).map_err(failed)?;
        json.push(b'\n');
        let mut h = header(tar::EntryType::Regular, 0o644, json.len() as u64);
        tar.append_data(&mut h, MANIFEST, json.as_slice())
            .map_err(io_failed)?;

        for (item, entry) in items.iter().zip(&manifest.entries) {
            match (&item.node, entry) {
                (Node::Dir, _) => {
                    let mut h = header(tar::EntryType::Directory, 0o755, 0);
                    tar.append_data(&mut h, format!("{}/", item.path), io::empty())
                        .map_err(io_failed)?;
                }
                (Node::Link(target), _) => {
                    let mut h = header(tar::EntryType::Symlink, 0o777, 0);
                    tar.append_link(&mut h, &item.path, target)
                        .map_err(io_failed)?;
                }
                (Node::File { size, exec, data }, Entry::File { sha256, .. }) => {
                    token.checkpoint()?;
                    let mode = if *exec { 0o755 } else { 0o644 };
                    let mut h = header(tar::EntryType::Regular, mode, *size);
                    let mut r = open_data(data, spool, *size).map_err(io_failed)?;
                    tar.append_data(&mut h, &item.path, &mut r)
                        .map_err(|e| changed_or_failed(&item.path, e))?;
                    if hex(&r.hash.finalize()) != *sha256 {
                        return Err(refused(format!(
                            "{} changed while it was archived",
                            item.path
                        )));
                    }
                }
                _ => return Err(failed("the manifest and the entries disagree")),
            }
        }
        let gz = tar.into_inner().map_err(io_failed)?;
        let mut hashing = gz.finish().map_err(io_failed)?;
        hashing.flush().map_err(io_failed)?;
        let digest = format!("sha256:{}", hex(&hashing.hash.finalize()));
        let size = hashing.written;
        let file = hashing.inner.into_inner().map_err(|e| failed(e.error()))?;
        file.sync_all().map_err(io_failed)?;
        Ok((digest, size))
    })();
    let (digest, size) = match result {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
    };
    let Some(path) = store.path(&digest) else {
        let _ = std::fs::remove_file(&part);
        return Err(failed("the digest is malformed"));
    };
    if path.exists() {
        let _ = std::fs::remove_file(&part);
    } else if let Err(e) = std::fs::rename(&part, &path) {
        let _ = std::fs::remove_file(&part);
        return Err(failed(e));
    }
    Ok((digest, size, path))
}

fn finish(
    store: &Store,
    collected: Collected,
    kind: Kind,
    source_image: Option<String>,
    spool: Option<&Path>,
    token: &CancelToken,
) -> Result<Archive, RpcError> {
    let bytes = collected.bytes;
    let items = settle(collected.items)?;
    let entries = hash_all(&items, spool, token)?;
    let files = entries
        .iter()
        .filter(|e| matches!(e, Entry::File { .. }))
        .count() as u64;
    let manifest = Manifest {
        version: 1,
        kind,
        source_image,
        entries,
    };
    let (digest, size, path) = write(store, &items, &manifest, spool, token)?;
    Ok(Archive {
        digest,
        size,
        path,
        files,
        bytes,
        manifest,
    })
}

/// Archives a static build's output folder. Blocking: call it on a blocking thread.
pub fn from_dir(store: &Store, dir: &Path, token: &CancelToken) -> Result<Archive, RpcError> {
    let mut collected = Collected::default();
    walk(dir, &mut collected, token)?;
    finish(store, collected, Kind::Static, None, None, token)
}

/// The last name of an absolute container path such as `/app` or `/var/www/html`.
fn app_dir_name(app: &str) -> Result<&str, RpcError> {
    let rest = app.strip_prefix('/').unwrap_or_default();
    let ok = !rest.is_empty()
        && rest
            .split('/')
            .all(|c| !c.is_empty() && c != "." && c != ".." && !c.contains('\0'));
    match rest.rsplit('/').next() {
        Some(name) if ok => Ok(name),
        _ => Err(refused(format!(
            "{app:?} isn't an absolute app directory such as /app"
        ))),
    }
}

/// The copy of the app directory may hold up to this much besides file contents: tar headers
/// and padding, at most about 1.5 KiB an entry.
fn spool_limit() -> u64 {
    MAX_BYTES + MAX_ENTRIES as u64 * 1536 + (1 << 20)
}

async fn remove(docker: &Docker, name: &str) {
    let _ = docker
        .remove_container(
            name,
            Some(RemoveContainerOptions {
                force: true,
                v: true,
                ..Default::default()
            }),
        )
        .await;
}

/// Archives `app` (such as `/app`) of `image` as a release directory: a container is created
/// from the image with no network and never started, the directory is copied out, and the
/// container is removed. The manifest records `image` as the source.
pub async fn from_image(
    docker: &Docker,
    store: &Store,
    image: &str,
    app: &str,
    labels: &Labels,
    token: &CancelToken,
) -> Result<Archive, RpcError> {
    let base = app_dir_name(app)?.to_owned();
    token.checkpoint()?;
    let name = format!("veltrix-export-{}", uuid_string(&labels.job));
    remove(docker, &name).await;
    docker
        .create_container(
            Some(CreateContainerOptions {
                name: Some(name.clone()),
                ..Default::default()
            }),
            ContainerCreateBody {
                image: Some(image.to_owned()),
                // Never started; a command keeps images without one creatable.
                cmd: Some(vec!["/veltrix-never-started".to_owned()]),
                labels: Some(labels.map()),
                network_disabled: Some(true),
                host_config: Some(HostConfig {
                    network_mode: Some("none".to_owned()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .await
        .map_err(runtime_error)?;
    let spool = store.part().map_err(io_failed)?;
    let copied = tokio::select! {
        r = copy_out(docker, &name, app, &spool) => r,
        reason = token.cancelled() => Err(Cancelled { reason }.into()),
    };
    remove(docker, &name).await;
    if let Err(e) = copied {
        let _ = std::fs::remove_file(&spool);
        return Err(e);
    }
    let (store2, spool2, token2, image2) = (
        store.clone(),
        spool.clone(),
        token.clone(),
        image.to_owned(),
    );
    let built = tokio::task::spawn_blocking(move || {
        let mut collected = Collected::default();
        read_spool(&spool2, &base, &mut collected)?;
        finish(
            &store2,
            collected,
            Kind::ReleaseDirectory,
            Some(image2),
            Some(&spool2),
            &token2,
        )
    })
    .await
    .map_err(failed);
    let _ = std::fs::remove_file(&spool);
    built?
}

async fn copy_out(docker: &Docker, name: &str, app: &str, spool: &Path) -> Result<(), RpcError> {
    let mut out = BufWriter::new(crate::secure_fs::open_private_file(spool).map_err(io_failed)?);
    let mut stream = docker.download_from_container(
        name,
        Some(DownloadFromContainerOptionsBuilder::new().path(app).build()),
    );
    let limit = spool_limit();
    let mut copied = 0u64;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| match e {
            bollard::errors::Error::DockerResponseServerError {
                status_code: 404, ..
            } => refused(format!("the image has no {app} directory")),
            e => runtime_error(e),
        })?;
        copied += chunk.len() as u64;
        if copied > limit {
            return Err(refused("its files add up to more than 2 GiB"));
        }
        out.write_all(&chunk).map_err(io_failed)?;
    }
    out.flush().map_err(io_failed)?;
    Ok(())
}

/// Records a stored archive in the `artifacts` table (kind `static_archive` or
/// `release_archive`) for the release. Returns its ID.
pub async fn record(database: &Database, archive: &Archive) -> Result<[u8; 16], RpcError> {
    artefacts::record(
        database,
        archive.manifest.kind.artefact(),
        &archive.digest,
        archive.size,
        &archive.path,
    )
    .await
    .map_err(failed)
}

#[cfg(test)]
mod tests;
