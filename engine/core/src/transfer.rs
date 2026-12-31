//! Sending a release's image to a server (Deployment Spec §7.1; E28-02, owner decisions
//! 2026-12-30).
//!
//! A `release.transfer` job logs in as the server's **deploy user** with the deploy key (over
//! the pinned host key) and runs only typed remote actions (§24), under the authority of the
//! transfer itself ([`crate::remote::Authority::Transfer`]): it adds files under
//! `<app_root>/transfer`, loads and tags an image, and never touches the running app, so it
//! needs no approval and can run before a deployment takes its lock (§8.1 pre-staging).
//!
//! 1. **Tarball.** The release's image tarball from the artefact store (`docker save`, zstd 19
//!    with long matching, §6.4), made from the local image the first time and kept
//!    (`release_artifacts` role `image`).
//! 2. **Skip check.** `docker image inspect <digest>` on the server: if it's there, only the
//!    tag is added.
//! 3. **Disk check.** Free space on the Docker data root ≥ 2.5 × the uncompressed image + 1 GiB,
//!    and in `<app_root>/transfer` ≥ what's left to send; otherwise `TRANSFER_DISK_SPACE` with
//!    the numbers.
//! 4. **Compression.** zstd when the server has it; otherwise a gzip copy, made once from the
//!    zstd tarball and kept.
//! 5. **Spool with resume.** The file is appended to `<app_root>/transfer/<hex>.tar.zst.part`
//!    from the size the server already has. A dropped connection reconnects after 5, 15, 30,
//!    60 and 120 seconds and carries on from the remote size; after 5 retries, or 3 in a row
//!    without progress, `TRANSFER_STALLED` (retryable).
//! 6. **Checksum.** `sha256sum` must equal the stored file's SHA-256, or the spool file is
//!    removed and the job fails with `TRANSFER_CHECKSUM_MISMATCH`; then it's renamed into place.
//! 7. **Load and verify.** `docker load`; the image ID must equal `release.digest`
//!    (`TRANSFER_IMAGE_MISMATCH` otherwise); it's tagged `veltrix.local/<slug>:<rid>` (§6.2)
//!    and the spool file is removed.
//!
//! Every transfer is audited (`release.transfer`).

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value, json};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::audit::{self, AuditEvent};
use crate::db::Database;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::{hex, parse_uuid, uuid_string};
use crate::joblogs::Stream;
use crate::jobs::{JobContext, JobFuture, JobRunner, Resource, Submission};
use crate::remote::{self, Authority, Context};
use crate::ssh::Connection;

pub const KIND: &str = "release.transfer";

/// Retry timing and test hooks.
#[derive(Debug, Clone)]
pub struct Options {
    /// Waits before each reconnect (§7.1: 5 attempts).
    pub backoff: Vec<Duration>,
    /// Retries in a row without progress before giving up.
    pub stall_limit: usize,
    /// Tests: drop the connection once after sending this many bytes.
    pub cut_after: Option<u64>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            backoff: [5, 15, 30, 60, 120]
                .into_iter()
                .map(Duration::from_secs)
                .collect(),
            stall_limit: 3,
            cut_after: None,
        }
    }
}

/// What a transfer sends where (fixed when the job is submitted).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub release: [u8; 16],
    pub server: [u8; 16],
    pub environment: String,
    /// `<app_root>`: absolute, normalised.
    pub app_root: String,
}

impl Target {
    pub fn input(&self) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("release_id".into(), json!(uuid_string(&self.release)));
        m.insert("server_id".into(), json!(uuid_string(&self.server)));
        m.insert("environment".into(), json!(self.environment));
        m.insert("app_root".into(), json!(self.app_root));
        m
    }

    fn from_input(input: &Map<String, Value>) -> Option<Self> {
        let uuid = |k: &str| input.get(k).and_then(Value::as_str).and_then(parse_uuid);
        Some(Self {
            release: uuid("release_id")?,
            server: uuid("server_id")?,
            environment: input.get("environment")?.as_str()?.to_owned(),
            app_root: input.get("app_root")?.as_str()?.to_owned(),
        })
    }
}

/// The release fields a transfer needs.
#[derive(Debug, Clone)]
struct Release {
    project: [u8; 16],
    slug: String,
    rid: String,
    digest: String,
    platform: String,
}

fn internal(e: impl std::fmt::Display) -> RpcError {
    RpcError::veltrix("ENGINE_INTERNAL", e.to_string(), json!({}))
}

async fn release(db: &Database, id: [u8; 16]) -> Result<Release, RpcError> {
    let row = db
        .read(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row(
                "SELECT r.project_id, p.slug, r.rid, r.digest, r.digest_kind, r.platform
                 FROM releases r JOIN projects p ON p.id = r.project_id WHERE r.id = ?1",
                [id.as_slice()],
                |r| {
                    Ok((
                        r.get::<_, Vec<u8>>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                    ))
                },
            )
            .optional()
        })
        .await
        .map_err(internal)?;
    let Some((project, slug, rid, digest, kind, platform)) = row else {
        return Err(RpcError::veltrix(
            "RELEASE_NOT_FOUND",
            "there's no such release",
            json!({ "release_id": uuid_string(&id) }),
        ));
    };
    if kind != "image_id" {
        return Err(unsupported());
    }
    Ok(Release {
        project: project
            .try_into()
            .map_err(|_| internal("a malformed project ID"))?,
        slug,
        rid,
        digest,
        platform,
    })
}

fn unsupported() -> RpcError {
    RpcError::veltrix(
        "TRANSFER_UNSUPPORTED",
        "only image releases can be sent to a server yet; static and release-directory archives come later",
        json!({}),
    )
}

/// Checks before a transfer job is submitted: the release is an image, the server's known
/// architecture matches the release's platform, and the deploy key exists. `server_arch` is
/// the server's recorded architecture (`x86_64`, `arm64`), when known.
pub async fn check(db: &Database, target: &Target) -> Result<(), RpcError> {
    let r = release(db, target.release).await?;
    remote::path_allowed(&target.app_root, std::slice::from_ref(&target.app_root))
        .map_err(|why| RpcError::veltrix("VALIDATION_CONFIG_INVALID", why, json!({})))?;
    let server = target.server;
    let arch: Option<String> = db
        .read(move |c| {
            c.query_row(
                "SELECT arch FROM servers WHERE id = ?1",
                [server.as_slice()],
                |r| r.get(0),
            )
        })
        .await
        .map_err(internal)?;
    let wanted = match r.platform.as_str() {
        "linux/amd64" => "x86_64",
        _ => "arm64",
    };
    if let Some(a) = arch
        && a != wanted
    {
        return Err(RpcError::veltrix(
            "TRANSFER_PLATFORM_MISMATCH",
            format!(
                "release {} was built for {}, but this server is {a}",
                r.rid, r.platform
            ),
            json!({ "platform": r.platform, "server_arch": a }),
        ));
    }
    if crate::serverkeys::current_for(db, target.server, crate::serverkeys::Role::Deploy)
        .await?
        .is_none()
    {
        return Err(RpcError::veltrix(
            "SERVER_KEY_MISSING",
            "this server has no deploy key yet: prepare it (bootstrap) first",
            json!({}),
        ));
    }
    Ok(())
}

/// The local tarball for `release`: the stored one, or a new one saved from the local image.
async fn tarball(
    db: &Database,
    data: &std::path::Path,
    runtime: &crate::runtime::RuntimeState,
    id: [u8; 16],
    r: &Release,
    log: &(dyn Fn(Stream, &str) + Sync),
    token: &crate::cancel::CancelToken,
) -> Result<crate::artefacts::Artifact, RpcError> {
    let store = crate::artefacts::Store::open(data).map_err(internal)?;
    let stored = db
        .read(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row(
                "SELECT a.id, a.digest, a.size FROM release_artifacts ra
                 JOIN artifacts a ON a.id = ra.artifact_id
                 WHERE ra.release_id = ?1 AND ra.role = 'image' AND a.kind = 'image_tarball'",
                [id.as_slice()],
                |r| {
                    Ok((
                        r.get::<_, Vec<u8>>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                },
            )
            .optional()
        })
        .await
        .map_err(internal)?;
    if let Some((aid, digest, size)) = stored
        && let Some(path) = store.path(&digest)
        && path.is_file()
    {
        return Ok(crate::artefacts::Artifact {
            id: aid
                .try_into()
                .map_err(|_| internal("a malformed artefact ID"))?,
            digest,
            size: u64::try_from(size).unwrap_or(0),
            path,
        });
    }
    let docker = runtime.docker().ok_or_else(|| {
        RpcError::veltrix(
            "RUNTIME_NOT_FOUND",
            "the image tarball isn't made yet, and the container runtime isn't available to make it",
            json!({}),
        )
    })?;
    log(
        Stream::System,
        &format!(
            "Saving the image for {} (zstd level 19; this takes a few minutes once per release)",
            r.rid
        ),
    );
    let a = crate::artefacts::save_image(
        &docker,
        db,
        &store,
        &r.digest,
        Some(&r.platform),
        token,
        &|_| {},
    )
    .await?;
    let aid = a.id;
    db.write(move |tx| {
        tx.execute(
            "INSERT OR IGNORE INTO release_artifacts (release_id, artifact_id, role) VALUES (?1, ?2, 'image')",
            rusqlite::params![id.as_slice(), aid.as_slice()],
        )
        .map(drop)
    })
    .await
    .map_err(internal)?;
    Ok(a)
}

/// A gzip copy of the zstd tarball at `zstd`, for servers without zstd; made once and kept.
async fn gzip_copy(
    db: &Database,
    data: &std::path::Path,
    zstd: &crate::artefacts::Artifact,
) -> Result<crate::artefacts::Artifact, RpcError> {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    let store = crate::artefacts::Store::open(data).map_err(internal)?;
    let marker = data
        .join("artefacts")
        .join("gzip-of")
        .join(zstd.digest.trim_start_matches("sha256:"));
    if let Ok(d) = std::fs::read_to_string(&marker)
        && let Some(path) = store.path(d.trim())
        && path.is_file()
    {
        let size = std::fs::metadata(&path).map_err(internal)?.len();
        return Ok(crate::artefacts::Artifact {
            id: [0; 16],
            digest: d.trim().to_owned(),
            size,
            path,
        });
    }
    let (src, part) = (zstd.path.clone(), store.part().map_err(internal)?);
    let written = part.clone();
    let (digest, size) = tokio::task::spawn_blocking(move || -> std::io::Result<(String, u64)> {
        struct Hashing<W> {
            inner: W,
            hash: Sha256,
            n: u64,
        }
        impl<W: Write> Write for Hashing<W> {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                let n = self.inner.write(b)?;
                self.hash.update(&b[..n]);
                self.n += n as u64;
                Ok(n)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                self.inner.flush()
            }
        }
        let mut dec = zstd::stream::read::Decoder::new(std::fs::File::open(&src)?)?;
        let out = crate::secure_fs::open_private_file(&part)?;
        out.set_len(0)?;
        let mut enc = flate2::write::GzEncoder::new(
            Hashing {
                inner: out,
                hash: Sha256::new(),
                n: 0,
            },
            flate2::Compression::default(),
        );
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = dec.read(&mut buf)?;
            if n == 0 {
                break;
            }
            enc.write_all(&buf[..n])?;
        }
        let h = enc.finish()?;
        h.inner.sync_all()?;
        Ok((format!("sha256:{}", hex(&h.hash.finalize())), h.n))
    })
    .await
    .map_err(internal)?
    .map_err(internal)?;
    let path = store
        .path(&digest)
        .ok_or_else(|| internal("a digest the store can't name"))?;
    std::fs::rename(&written, &path).map_err(internal)?;
    let id = crate::artefacts::record(
        db,
        crate::artefacts::Kind::ImageTarball,
        &digest,
        size,
        &path,
    )
    .await
    .map_err(internal)?;
    crate::secure_fs::ensure_private_dir(marker.parent().unwrap_or(data)).map_err(internal)?;
    std::fs::write(&marker, &digest).map_err(internal)?;
    Ok(crate::artefacts::Artifact {
        id,
        digest,
        size,
        path,
    })
}

/// The available space in bytes from `df -Pk` output.
pub fn df_available(out: &str) -> Option<u64> {
    let line = out.lines().nth(1)?;
    let kb: u64 = line.split_whitespace().nth(3)?.parse().ok()?;
    Some(kb.saturating_mul(1024))
}

/// Whether the disk has room (§7.1 step 2): `None` when it does, else why.
pub fn disk_shortfall(
    docker_free: u64,
    uncompressed: u64,
    spool_free: u64,
    to_send: u64,
) -> Option<String> {
    const GIB: u64 = 1 << 30;
    let need = uncompressed.saturating_mul(5) / 2 + GIB;
    let mb = |b: u64| b / (1 << 20);
    if docker_free < need {
        return Some(format!(
            "the Docker data folder has {} MB free; loading this image needs {} MB (2.5 × its {} MB, plus 1 GB). Remove unused images (docker image prune) or old releases, or add disk",
            mb(docker_free),
            mb(need),
            mb(uncompressed)
        ));
    }
    if spool_free < to_send {
        return Some(format!(
            "the transfer folder has {} MB free; {} MB still has to be sent. Free some space on that disk",
            mb(spool_free),
            mb(to_send)
        ));
    }
    None
}

struct Session<'a> {
    db: &'a Database,
    key: Arc<russh::keys::PrivateKey>,
    server: crate::hostkeys::Server,
    log: &'a (dyn Fn(Stream, &str) + Sync),
}

impl Session<'_> {
    async fn connect(&self) -> Result<Connection, RpcError> {
        let pinned = crate::hostkeys::pinned(self.db, self.server.id).await?;
        Ok(crate::ssh::connect(&self.server.target(), &pinned, Arc::clone(&self.key)).await?)
    }
}

fn param(pairs: &[(&str, &str)]) -> Map<String, Value> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), json!(v)))
        .collect()
}

fn text(o: &remote::Outcome) -> String {
    String::from_utf8_lossy(&o.stdout).trim().to_owned()
}

fn lost(e: &RpcError) -> bool {
    e.data["code"] == "SSH_UNREACHABLE"
}

/// Sends release `target.release` to `target.server` (the job's work; see the module docs).
#[allow(clippy::too_many_arguments)]
pub async fn send(
    db: &Database,
    vault: &crate::vault::VaultState,
    runtime: &crate::runtime::RuntimeState,
    data: &std::path::Path,
    target: &Target,
    job: [u8; 16],
    opts: &Options,
    log: &(dyn Fn(Stream, &str) + Sync),
    progress: &(dyn Fn(Value) + Sync),
    token: &crate::cancel::CancelToken,
) -> Result<Value, RpcError> {
    let r = release(db, target.release).await?;
    let crate::vault::VaultState::Ready(v) = vault else {
        return Err(RpcError::veltrix(
            "VAULT_NOT_OPENED",
            "the vault isn't available, and the deploy key lives there",
            json!({}),
        ));
    };
    let server = crate::hostkeys::server(db, target.server).await?;
    let key = crate::serverkeys::load_for(
        db,
        v,
        target.server,
        "send a release to the server",
        crate::serverkeys::Role::Deploy,
    )
    .await?;
    let s = Session {
        db,
        key,
        server,
        log,
    };
    let root = target.app_root.clone();
    let spool_dir = format!("{root}/transfer");
    let mut ctx = Context::new(vec![root.clone()]);
    ctx.authority = Some(Authority::Transfer(job));
    let mut conn = s.connect().await?;
    (s.log)(
        Stream::System,
        &format!(
            "Connected to {} as {}",
            s.server.label, s.server.deploy_user
        ),
    );

    // 2. Skip check, by the release's digest.
    if let Some(id) = server_has(&conn, &mut ctx, std::slice::from_ref(&r.digest)).await? {
        return skipped(db, conn, &mut ctx, &r, target, &id, s.log).await;
    }

    // 1. The tarball, and the IDs a server may give its image (see `tarball_ids`).
    progress(json!({ "phase": "preparing" }));
    let zstd = tarball(db, data, runtime, target.release, &r, log, token).await?;
    let mut ids = vec![r.digest.clone()];
    for id in tarball_ids(&zstd.path).await? {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.len() > 1
        && let Some(id) = server_has(&conn, &mut ctx, &ids[1..]).await?
    {
        return skipped(db, conn, &mut ctx, &r, target, &id, s.log).await;
    }
    let has_zstd =
        text(&remote::run(&conn, &mut ctx, "tool.zstd", &Map::new(), false, None).await?) == "yes";
    let (file, compression, ext) = if has_zstd {
        (zstd, "zstd", "tar.zst")
    } else {
        (s.log)(
            Stream::System,
            "The server has no zstd: sending a gzip copy instead",
        );
        (gzip_copy(db, data, &zstd).await?, "gzip", "tar.gz")
    };
    let hexd = file.digest.trim_start_matches("sha256:").to_owned();
    let final_path = format!("{spool_dir}/{hexd}.{ext}");
    let part = format!("{final_path}.part");

    // 3. Folders, then the disk check.
    for (path, mode) in [(root.as_str(), "750"), (spool_dir.as_str(), "700")] {
        remote::run(
            &conn,
            &mut ctx,
            "fs.mkdir",
            &param(&[("path", path), ("mode", mode)]),
            false,
            None,
        )
        .await?;
    }
    let size_of = |o: &remote::Outcome| text(o).parse::<u64>().unwrap_or(0);
    let mut have_part = size_of(
        &remote::run(
            &conn,
            &mut ctx,
            "fs.file_size",
            &param(&[("path", &part)]),
            false,
            None,
        )
        .await?,
    );
    if have_part > file.size {
        have_part = 0;
    }
    let docker_root =
        text(&remote::run(&conn, &mut ctx, "docker.root_dir", &Map::new(), false, None).await?);
    let mut read_ctx = Context::new(vec![root.clone(), docker_root.clone()]);
    let docker_free = df_available(&text(
        &remote::run(
            &conn,
            &mut read_ctx,
            "fs.free_space",
            &param(&[("path", &docker_root)]),
            false,
            None,
        )
        .await?,
    ))
    .unwrap_or(0);
    let spool_free = df_available(&text(
        &remote::run(
            &conn,
            &mut ctx,
            "fs.free_space",
            &param(&[("path", &spool_dir)]),
            false,
            None,
        )
        .await?,
    ))
    .unwrap_or(0);
    let uncompressed = match runtime.docker() {
        Some(d) => d
            .inspect_image(
                &r.digest,
                None::<bollard::query_parameters::InspectImageOptions>,
            )
            .await
            .ok()
            .and_then(|i| i.size)
            .and_then(|n| u64::try_from(n).ok()),
        None => None,
    }
    .unwrap_or(file.size.saturating_mul(4));
    if let Some(why) = disk_shortfall(docker_free, uncompressed, spool_free, file.size - have_part)
    {
        conn.close().await;
        return Err(RpcError::veltrix(
            "TRANSFER_DISK_SPACE",
            why,
            json!({ "docker_free": docker_free, "uncompressed": uncompressed, "spool_free": spool_free, "to_send": file.size - have_part }),
        ));
    }

    // 5. Spool with resume.
    let mut drops = 0usize;
    let mut stalls = 0usize;
    let mut resumed = u64::from(have_part > 0);
    let mut cut = opts.cut_after;
    let mut sent_total = 0u64;
    if have_part > 0 {
        (s.log)(
            Stream::System,
            &format!(
                "Resuming: the server already has {have_part} of {} bytes",
                file.size
            ),
        );
    }
    while have_part < file.size {
        token.checkpoint()?;
        let before = have_part;
        let total = file.size;
        let mut f = tokio::fs::File::open(&file.path).await.map_err(internal)?;
        f.seek(std::io::SeekFrom::Start(before))
            .await
            .map_err(internal)?;
        let mut on_sent = |n: u64| {
            progress(json!({ "phase": "sending", "sent": before + n, "total": total }));
        };
        let p = param(&[("path", &part)]);
        let result = match cut.take() {
            Some(limit) => {
                // Tests: send up to `limit` bytes, then drop the connection.
                let mut limited = f.take(limit.saturating_sub(before));
                let r = remote::run_streaming(
                    &conn,
                    &mut ctx,
                    "transfer.append",
                    &p,
                    &mut limited,
                    &mut on_sent,
                    token,
                )
                .await;
                conn.cut().await;
                r.and_then(|_| {
                    Err(crate::ssh::SshError::Unreachable("cut by the test".into()).into())
                })
            }
            None => {
                remote::run_streaming(
                    &conn,
                    &mut ctx,
                    "transfer.append",
                    &p,
                    &mut f,
                    &mut on_sent,
                    token,
                )
                .await
            }
        };
        match result {
            Ok(_) => {}
            Err(e) if lost(&e) => {
                // Reconnect after the next wait; give up after the last.
                loop {
                    drops += 1;
                    let Some(wait) = opts.backoff.get(drops - 1).copied() else {
                        return Err(stalled(drops - 1, have_part, file.size));
                    };
                    (s.log)(
                        Stream::System,
                        &format!(
                            "The connection dropped ({}); reconnecting in {} s",
                            e.message,
                            wait.as_secs()
                        ),
                    );
                    tokio::select! {
                        () = tokio::time::sleep(wait) => {}
                        reason = token.cancelled() => {
                            return Err(crate::cancel::Cancelled { reason }.into());
                        }
                    }
                    match s.connect().await {
                        Ok(c) => {
                            conn = c;
                            break;
                        }
                        Err(e) if lost(&e) => continue,
                        Err(e) => return Err(e),
                    }
                }
            }
            Err(e) => return Err(e),
        }
        let now = size_of(&remote::run(&conn, &mut ctx, "fs.file_size", &p, false, None).await?);
        if now > file.size {
            return Err(mismatch(
                &conn,
                &mut ctx,
                &part,
                "the spool file is larger than the image",
            )
            .await);
        }
        sent_total += now.saturating_sub(before);
        if now == before {
            stalls += 1;
            if stalls >= opts.stall_limit {
                return Err(stalled(drops, now, file.size));
            }
        } else {
            stalls = 0;
        }
        if now < file.size {
            resumed += 1;
            (s.log)(
                Stream::System,
                &format!("Resuming from byte {now} of {}", file.size),
            );
        }
        have_part = now;
    }

    // 6. Checksum, then into place.
    progress(json!({ "phase": "verifying" }));
    let sum = text(
        &remote::run(
            &conn,
            &mut ctx,
            "fs.sha256",
            &param(&[("path", &part)]),
            false,
            None,
        )
        .await?,
    );
    if sum.split_whitespace().next() != Some(hexd.as_str()) {
        return Err(mismatch(
            &conn,
            &mut ctx,
            &part,
            "its SHA-256 differs from the release's tarball",
        )
        .await);
    }
    remote::run(
        &conn,
        &mut ctx,
        "fs.rename",
        &param(&[("from", &part), ("to", &final_path)]),
        false,
        None,
    )
    .await?;

    // 7. Load, verify, tag, clean up.
    progress(json!({ "phase": "loading" }));
    (s.log)(Stream::System, "Loading the image (docker load)");
    remote::run(
        &conn,
        &mut ctx,
        "docker.load",
        &param(&[("path", &final_path), ("compression", compression)]),
        false,
        None,
    )
    .await?;
    let Some(loaded) = server_has(&conn, &mut ctx, &ids).await? else {
        return Err(RpcError::veltrix(
            "TRANSFER_IMAGE_MISMATCH",
            format!(
                "after loading, the server has no image with ID {} (the release's digest)",
                ids.join(" or ")
            ),
            json!({ "expected": ids }),
        ));
    };
    remote::run(
        &conn,
        &mut ctx,
        "docker.tag_release",
        &tag_params(&r, &loaded),
        false,
        None,
    )
    .await?;
    remote::run(
        &conn,
        &mut ctx,
        "fs.remove",
        &param(&[("path", &final_path)]),
        false,
        None,
    )
    .await?;
    conn.close().await;
    let result = json!({
        "skipped": false, "bytes_sent": sent_total, "size": file.size, "resumed": resumed,
        "compression": compression, "tag": format!("veltrix.local/{}:{}", r.slug, r.rid),
        "server_image_id": loaded,
    });
    audit_transfer(db, &r, target, &result).await?;
    Ok(result)
}

fn tag_params(r: &Release, id: &str) -> Map<String, Value> {
    param(&[("digest", id), ("slug", &r.slug), ("rid", &r.rid)])
}

/// The first of `ids` the server has an image with, if any (a release's image is the one whose
/// ID is its digest, or one the tarball names; see [`tarball_ids`]).
async fn server_has(
    conn: &Connection,
    ctx: &mut Context,
    ids: &[String],
) -> Result<Option<String>, RpcError> {
    for id in ids {
        let o = remote::run(
            conn,
            ctx,
            "docker.image_id",
            &param(&[("digest", id)]),
            false,
            None,
        )
        .await?;
        if text(&o) == *id {
            return Ok(Some(id.clone()));
        }
    }
    Ok(None)
}

#[allow(clippy::too_many_arguments)]
async fn skipped(
    db: &Database,
    conn: Connection,
    ctx: &mut Context,
    r: &Release,
    target: &Target,
    id: &str,
    log: &(dyn Fn(Stream, &str) + Sync),
) -> Result<Value, RpcError> {
    log(
        Stream::System,
        "The server already has this image: only tagging it",
    );
    remote::run(
        &conn,
        ctx,
        "docker.tag_release",
        &tag_params(r, id),
        false,
        None,
    )
    .await?;
    conn.close().await;
    let result = json!({
        "skipped": true, "bytes_sent": 0, "resumed": 0,
        "tag": format!("veltrix.local/{}:{}", r.slug, r.rid), "server_image_id": id,
    });
    audit_transfer(db, r, target, &result).await?;
    Ok(result)
}

/// The IDs a server may give the image in an image tarball after `docker load`
/// (`sha256:<hex>` each): the digest its `index.json` names (Docker's containerd image store)
/// and the config digest its `manifest.json` names (the classic store). They differ from the
/// desktop's own image ID when the desktop's store is containerd and the export is for one
/// platform (owner decision 2026-12-30). Decompresses the tarball (about a second per 500 MB).
pub async fn tarball_ids(path: &std::path::Path) -> Result<Vec<String>, RpcError> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || -> std::io::Result<Vec<String>> {
        let dec = zstd::stream::read::Decoder::new(std::fs::File::open(&path)?)?;
        let mut archive = tar::Archive::new(dec);
        let (mut index, mut config) = (None, None);
        for entry in archive.entries()? {
            let mut entry = entry?;
            let name = entry.path()?.to_string_lossy().into_owned();
            if name != "index.json" && name != "manifest.json" {
                continue;
            }
            let mut body = Vec::new();
            std::io::Read::read_to_end(&mut std::io::Read::take(&mut entry, 1 << 20), &mut body)?;
            let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            if name == "index.json" {
                index = v["manifests"][0]["digest"].as_str().map(str::to_owned);
            } else {
                let c = v[0]["Config"].as_str().unwrap_or_default();
                // `blobs/sha256/<hex>` (OCI layout) or `<hex>.json` (the older layout).
                let hexd = c
                    .strip_prefix("blobs/sha256/")
                    .or_else(|| c.strip_suffix(".json"))
                    .unwrap_or_default();
                config = Some(format!("sha256:{hexd}"));
            }
            if index.is_some() && config.is_some() {
                break;
            }
        }
        let mut ids: Vec<String> = Vec::new();
        for id in [index, config].into_iter().flatten() {
            if remote::digest_ok(&id) && !ids.contains(&id) {
                ids.push(id);
            }
        }
        Ok(ids)
    })
    .await
    .map_err(internal)?
    .map_err(internal)
}

/// The IDs release `id`'s image may have on a server: its `digest`, and those its stored
/// tarball names.
pub async fn image_ids(
    db: &Database,
    data: &std::path::Path,
    id: [u8; 16],
    digest: &str,
) -> Result<Vec<String>, RpcError> {
    let mut ids = vec![digest.to_owned()];
    let stored: Option<String> = db
        .read(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row(
                "SELECT a.digest FROM release_artifacts ra JOIN artifacts a ON a.id = ra.artifact_id
                 WHERE ra.release_id = ?1 AND ra.role = 'image' AND a.kind = 'image_tarball'",
                [id.as_slice()],
                |r| r.get(0),
            )
            .optional()
        })
        .await
        .map_err(internal)?;
    let store = crate::artefacts::Store::open(data).map_err(internal)?;
    if let Some(path) = stored.and_then(|d| store.path(&d)).filter(|p| p.is_file()) {
        ids.extend(tarball_ids(&path).await?);
    }
    Ok(ids)
}

fn stalled(attempts: usize, at: u64, of: u64) -> RpcError {
    RpcError::veltrix(
        "TRANSFER_STALLED",
        format!(
            "the transfer stopped making progress at byte {at} of {of} after {attempts} reconnects; start it again to resume"
        ),
        json!({ "attempts": attempts, "at": at, "of": of }),
    )
}

async fn mismatch(conn: &Connection, ctx: &mut Context, part: &str, why: &str) -> RpcError {
    let _ = remote::run(
        conn,
        ctx,
        "fs.remove",
        &param(&[("path", part)]),
        false,
        None,
    )
    .await;
    RpcError::veltrix(
        "TRANSFER_CHECKSUM_MISMATCH",
        format!("the file on the server was removed: {why}; start the transfer again"),
        json!({}),
    )
}

async fn audit_transfer(
    db: &Database,
    r: &Release,
    target: &Target,
    result: &Value,
) -> Result<(), RpcError> {
    let mut data = result.clone();
    data["rid"] = json!(r.rid);
    data["environment"] = json!(target.environment);
    data["server_id"] = json!(uuid_string(&target.server));
    let (project, release) = (r.project, target.release);
    db.write(move |tx| {
        let mut event = AuditEvent::new("release.transfer", data);
        event.project_id = Some(project);
        event.subject_type = Some("release".into());
        event.subject_id = Some(release);
        audit::record(tx, &event).map(drop)
    })
    .await
    .map_err(internal)
}

/// Runs `release.transfer` jobs.
pub struct TransferRunner {
    pub database: Arc<Database>,
    pub vault: Arc<crate::vault::VaultState>,
    pub runtime: Arc<crate::runtime::RuntimeState>,
    pub data: std::path::PathBuf,
}

impl std::fmt::Debug for TransferRunner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TransferRunner")
    }
}

/// A `release.transfer` job for `target`.
pub fn submission(target: &Target, id: [u8; 16]) -> Submission {
    Submission::new(id, KIND, target.input())
}

impl JobRunner for TransferRunner {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn resources(&self, job: &Submission) -> Vec<Resource> {
        Target::from_input(&job.input)
            .map(|t| Resource::SshConnections(t.server))
            .into_iter()
            .collect()
    }

    fn timeout(&self) -> Duration {
        Duration::from_secs(4 * 60 * 60)
    }

    fn run(&self, ctx: JobContext) -> JobFuture {
        let (db, vault, runtime, data) = (
            Arc::clone(&self.database),
            Arc::clone(&self.vault),
            Arc::clone(&self.runtime),
            self.data.clone(),
        );
        Box::pin(async move {
            let target = Target::from_input(&ctx.input)
                .ok_or_else(|| internal("a transfer needs its release, server and folder"))?;
            let log = |stream: Stream, line: &str| ctx.log(stream, None, line);
            let progress = |v: Value| ctx.progress(v);
            send(
                &db,
                &vault,
                &runtime,
                &data,
                &target,
                ctx.id,
                &Options::default(),
                &log,
                &progress,
                &ctx.token,
            )
            .await
        })
    }
}

#[cfg(test)]
mod tests;
