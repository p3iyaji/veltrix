//! The local artefact store (Engine Spec §9.4; Deployment Spec §6.4; E08-06).
//!
//! Content-addressed files under `<data>/artefacts/sha256/<hex>`, indexed in the `artifacts`
//! table (`digest`, `kind`, `size`, `local_path`). The digest is the SHA-256 of the stored file,
//! which is what a transfer verifies on the server (Deployment Spec §7.1).
//!
//! [`save_image`] exports an image from the runtime (`docker save`, for one platform where
//! the runtime keeps several) and compresses it with **zstd level 19, long-distance matching
//! and a 2^27 window** (owner decision 2026-12-02): a server's plain `zstd -dc` decodes that
//! without `--long`, since 2^27 is the default decoding limit. The gzip copy for servers
//! without zstd is made by the transfer, when one needs it (owner decision 2026-12-02).
//!
//! Compression runs on a blocking thread fed by the export stream, writing to a `.part` file
//! in `<data>/artefacts/tmp` while hashing; the finished file is flushed and renamed into
//! place. A cancel, an export error or a crash leaves only the `.part` file, which
//! [`Store::open`] removes. Saving the same bytes twice keeps one file and one row.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use bollard::Docker;
use bollard::query_parameters::ExportImageOptions;
use bytes::Bytes;
use futures_util::StreamExt;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::cancel::{CancelToken, Cancelled};
use crate::db::Database;
use crate::idempotency::now_millis;
use crate::instance::rfc3339_utc_millis;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::{hex, uuid_v7, uuid_v7_bytes};
use crate::secure_fs::ensure_private_dir;

/// zstd level for image tarballs (Deployment Spec §6.4).
pub const LEVEL: i32 = 19;
/// Window size, as a power of two: the most a default decoder accepts.
pub const WINDOW_LOG: u32 = 27;
/// Export chunks queued for the compressor before the export waits.
const QUEUE: usize = 16;

/// An artefact kind (`artifacts.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    ImageTarball,
    StaticArchive,
    ReleaseArchive,
    Sbom,
    TestReport,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ImageTarball => "image_tarball",
            Self::StaticArchive => "static_archive",
            Self::ReleaseArchive => "release_archive",
            Self::Sbom => "sbom",
            Self::TestReport => "test_report",
        }
    }
}

/// A stored artefact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    pub id: [u8; 16],
    /// `sha256:<hex>` of the stored file.
    pub digest: String,
    pub size: u64,
    pub path: PathBuf,
}

/// `<data>/artefacts`.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    /// Opens the store under `data`, creating its private folders and removing `.part` files
    /// left by an interrupted save.
    pub fn open(data: &Path) -> io::Result<Self> {
        let root = data.join("artefacts");
        ensure_private_dir(&root.join("sha256"))?;
        ensure_private_dir(&root.join("tmp"))?;
        for entry in std::fs::read_dir(root.join("tmp"))?.flatten() {
            let _ = std::fs::remove_file(entry.path());
        }
        Ok(Self { root })
    }

    /// Where the file with this `sha256:<hex>` digest lives; `None` for anything else.
    pub fn path(&self, digest: &str) -> Option<PathBuf> {
        let hex = digest.strip_prefix("sha256:")?;
        let ok = hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        ok.then(|| self.root.join("sha256").join(hex))
    }

    /// Stores `bytes` as they are (an SBOM, a report): a private temporary file, then renamed to
    /// its digest. Storing the same bytes again changes nothing. Returns the digest, the size
    /// and the path.
    pub fn put(&self, bytes: &[u8]) -> io::Result<(String, u64, PathBuf)> {
        let digest = format!("sha256:{}", hex(&Sha256::digest(bytes)));
        let path = self
            .path(&digest)
            .ok_or_else(|| io::Error::other("a digest the store can't name"))?;
        if !path.exists() {
            let part = self.part()?;
            let mut f = crate::secure_fs::open_private_file(&part)?;
            f.set_len(0)?;
            f.write_all(bytes)?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&part, &path)?;
        }
        Ok((digest, bytes.len() as u64, path))
    }

    pub(crate) fn part(&self) -> io::Result<PathBuf> {
        Ok(self.root.join("tmp").join(format!("{}.part", uuid_v7()?)))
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

/// Compresses what arrives on `chunks` into `part`; returns the digest and size of the
/// compressed file, and the bytes read. Stops with an error if the sender goes away early.
fn compress(
    part: &Path,
    mut chunks: tokio::sync::mpsc::Receiver<Option<Bytes>>,
) -> io::Result<(String, u64, u64)> {
    let file = crate::secure_fs::open_private_file(part)?;
    file.set_len(0)?;
    let out = Hashing {
        inner: io::BufWriter::new(file),
        hash: Sha256::new(),
        written: 0,
    };
    let mut z = zstd::stream::write::Encoder::new(out, LEVEL)?;
    z.long_distance_matching(true)?;
    z.window_log(WINDOW_LOG)?;
    z.include_checksum(true)?;
    let mut read = 0u64;
    loop {
        match chunks.blocking_recv() {
            Some(Some(b)) => {
                read += b.len() as u64;
                z.write_all(&b)?;
            }
            Some(None) => break,
            None => {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "the export stopped",
                ));
            }
        }
    }
    let mut out = z.finish()?;
    out.flush()?;
    let file = out
        .inner
        .into_inner()
        .map_err(io::IntoInnerError::into_error)?;
    file.sync_all()?;
    Ok((
        format!("sha256:{}", hex(&out.hash.finalize())),
        out.written,
        read,
    ))
}

/// `linux/arm64` as the Engine API's export filter wants it: an OCI platform in JSON.
pub fn oci_platform(platform: &str) -> String {
    let (os, arch) = platform.split_once('/').unwrap_or((platform, ""));
    json!({ "os": os, "architecture": arch }).to_string()
}

fn failed(image: &str, why: &str) -> RpcError {
    RpcError::veltrix(
        "RUNTIME_IMAGE_SAVE_FAILED",
        format!("{image} couldn't be saved to the artefact store: {why}"),
        json!({ "image": image }),
    )
}

/// Saves `image` (an ID or reference) as a zstd tarball in `store` and records it.
/// `platform` (`linux/amd64`) limits the export to one platform where the runtime keeps
/// several. `progress` gets the bytes exported so far.
pub async fn save_image(
    docker: &Docker,
    database: &Database,
    store: &Store,
    image: &str,
    platform: Option<&str>,
    token: &CancelToken,
    progress: &(dyn Fn(u64) + Send + Sync),
) -> Result<Artifact, RpcError> {
    token.checkpoint()?;
    let part = store.part().map_err(|e| failed(image, &e.to_string()))?;
    let (tx, rx) = tokio::sync::mpsc::channel::<Option<Bytes>>(QUEUE);
    let worker = {
        let part = part.clone();
        tokio::task::spawn_blocking(move || compress(&part, rx))
    };
    let export = async {
        let mut stream = docker.export_image(
            image,
            Some(ExportImageOptions {
                platform: platform.map(|p| vec![oci_platform(p)]),
            }),
        );
        let mut sent = 0u64;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| failed(image, &e.to_string()))?;
            sent += chunk.len() as u64;
            // The compressor is slower than the export: this waits for room.
            if tx.send(Some(chunk)).await.is_err() {
                return Err(failed(image, "the compressor stopped"));
            }
            progress(sent);
        }
        Ok(sent)
    };
    let exported = tokio::select! {
        r = export => r,
        reason = token.cancelled() => Err(Cancelled { reason }.into()),
    };
    let result = match exported {
        Ok(_) => {
            // End of input; then wait for the compressor.
            let ended = tx.send(None).await.is_ok();
            drop(tx);
            match worker.await {
                Ok(Ok((digest, size, read))) if ended && read > 0 => Ok((digest, size)),
                Ok(Ok(_)) => Err(failed(image, "the runtime exported nothing")),
                Ok(Err(e)) => Err(failed(image, &e.to_string())),
                Err(e) => Err(failed(image, &e.to_string())),
            }
        }
        Err(e) => {
            drop(tx);
            let _ = worker.await;
            Err(e)
        }
    };
    let (digest, size) = match result {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
    };
    let Some(path) = store.path(&digest) else {
        let _ = std::fs::remove_file(&part);
        return Err(failed(image, "the digest is malformed"));
    };
    if path.exists() {
        // Same bytes as a stored file.
        let _ = std::fs::remove_file(&part);
    } else if let Err(e) = std::fs::rename(&part, &path) {
        let _ = std::fs::remove_file(&part);
        return Err(failed(image, &e.to_string()));
    }
    let id = record(database, Kind::ImageTarball, &digest, size, &path)
        .await
        .map_err(|e| failed(image, &e.to_string()))?;
    Ok(Artifact {
        id,
        digest,
        size,
        path,
    })
}

/// Records a stored file: a new row, or the existing row for the same digest with its path
/// restored and `last_used_at` updated. Returns the row's ID.
pub async fn record(
    database: &Database,
    kind: Kind,
    digest: &str,
    size: u64,
    path: &Path,
) -> Result<[u8; 16], crate::db::DbError> {
    let fresh = uuid_v7_bytes().map_err(|e| {
        crate::db::DbError::Sqlite(rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
    })?;
    let now = rfc3339_utc_millis(now_millis());
    let digest = digest.to_owned();
    let path = path.to_string_lossy().into_owned();
    let size = i64::try_from(size).unwrap_or(i64::MAX);
    database
        .write(move |tx| {
            tx.execute(
                "INSERT INTO artifacts (id, digest, kind, size, local_path, created_at, last_used_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
                 ON CONFLICT (digest) DO UPDATE SET local_path = excluded.local_path,
                     last_used_at = excluded.last_used_at",
                rusqlite::params![fresh.as_slice(), digest, kind.as_str(), size, path, now],
            )?;
            let id: Vec<u8> = tx.query_row(
                "SELECT id FROM artifacts WHERE digest = ?1",
                [&digest],
                |r| r.get(0),
            )?;
            Ok(id.try_into().unwrap_or(fresh))
        })
        .await
}

#[cfg(test)]
mod tests;
