//! Images pulled by digest (Catalogue Spec §5.1; threat model T-JOB-8; E08-04).
//!
//! A [`Pinned`] image names a repository, the digest of its multi-platform **index**, and the
//! digest of each platform's **manifest** in that index. [`ensure`] makes the image usable on
//! the runtime's platform:
//!
//! 1. **Cache first** (owner decision 2026-12-02): if the runtime already holds the image and
//!    it verifies, nothing is pulled, so builds keep working offline.
//! 2. Otherwise it pulls `<repo>@<index digest>` for the platform. The runtime checks that
//!    what it downloaded hashes to that digest.
//! 3. It then **verifies the platform digest**, that the image the runtime will use for the
//!    platform is the manifest the catalogue names:
//!    - runtimes that list an image's manifests (Docker's containerd image store, API ≥ 1.48)
//!      must list the expected digest, for this platform, as available;
//!    - other runtimes (Docker's classic store, Podman; owner decision 2026-12-02) also pull
//!      `<repo>@<platform digest>`, whose layers are already present, so the runtime checks
//!      the manifest's hash, and both references must resolve to the same image ID.
//!
//! A mismatch is `RUNTIME_IMAGE_DIGEST_MISMATCH`; a failed pull `RUNTIME_IMAGE_PULL_FAILED`.

use std::collections::BTreeMap;

use bollard::Docker;
use bollard::models::{ImageManifestSummary, ImageManifestSummaryKindEnum};
use bollard::query_parameters::{CreateImageOptions, InspectImageOptions};
use futures_util::StreamExt;
use serde_json::json;

use crate::cancel::{CancelToken, Cancelled};
use crate::ipc::jsonrpc::RpcError;

/// A catalogue image pinned by digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pinned {
    /// `docker.io/library/php`: no tag, no digest.
    pub repo: String,
    /// `sha256:…` of the multi-platform index.
    pub index_digest: String,
    /// `linux/amd64` → `sha256:…` of that platform's manifest.
    pub platforms: BTreeMap<String, String>,
}

/// A digest as the catalogue writes it: `sha256:` and 64 lower-case hex digits.
pub fn is_digest(d: &str) -> bool {
    d.strip_prefix("sha256:")
        .is_some_and(|h| h.len() == 64 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

/// `reference` without its tag or digest: `docker.io/library/php:8.4-cli` → `docker.io/library/php`.
pub fn repository(reference: &str) -> &str {
    let r = reference.split_once('@').map_or(reference, |(r, _)| r);
    match r.rfind(':') {
        Some(i) if !r[i..].contains('/') => &r[..i],
        _ => r,
    }
}

impl Pinned {
    /// From a catalogue entry (`ref`, `index_digest`, `platforms`), checking every digest.
    pub fn from_entry(entry: &serde_json::Value) -> Option<Self> {
        let repo = repository(entry["ref"].as_str()?);
        let index_digest = entry["index_digest"].as_str()?;
        let platforms: BTreeMap<String, String> = entry["platforms"]
            .as_object()?
            .iter()
            .map(|(p, d)| Some((p.clone(), d.as_str()?.to_owned())))
            .collect::<Option<_>>()?;
        let pinned = Self {
            repo: repo.to_owned(),
            index_digest: index_digest.to_owned(),
            platforms,
        };
        pinned.valid().then_some(pinned)
    }

    fn valid(&self) -> bool {
        !self.repo.is_empty()
            && is_digest(&self.index_digest)
            && !self.platforms.is_empty()
            && self.platforms.values().all(|d| is_digest(d))
    }

    /// `<repo>@<index digest>`: what containers and builds name.
    pub fn reference(&self) -> String {
        format!("{}@{}", self.repo, self.index_digest)
    }

    fn platform_reference(&self, digest: &str) -> String {
        format!("{}@{}", self.repo, digest)
    }
}

/// The runtime's platform, `linux/arm64` or `linux/amd64`, from `/version`'s `Os` and `Arch`
/// (or `/info`'s `aarch64` / `x86_64`).
pub fn platform(os: &str, arch: &str) -> String {
    let arch = match arch {
        "aarch64" => "arm64",
        "x86_64" => "amd64",
        a => a,
    };
    format!("{os}/{arch}")
}

/// What [`ensure`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ensured {
    /// `<repo>@<index digest>`.
    pub reference: String,
    /// The image ID the runtime uses for the platform.
    pub image_id: String,
    /// Whether it had to be pulled (false: already present and verified).
    pub pulled: bool,
}

/// The outcome of checking what the runtime holds.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Verdict {
    Verified(String),
    /// Not (all) there: pull it.
    Absent,
    /// There, but not what the catalogue names: what was found instead.
    Mismatch(String),
}

/// Makes `image` usable for `platform` (cache first, then pull and verify). `log` gets
/// progress lines; a cancel of `token` stops the pull.
pub async fn ensure(
    docker: &Docker,
    image: &Pinned,
    platform: &str,
    token: &CancelToken,
    log: &(dyn Fn(&str) + Send + Sync),
) -> Result<Ensured, RpcError> {
    let reference = image.reference();
    let Some(expected) = image.platforms.get(platform) else {
        return Err(mismatch(
            image,
            platform,
            None,
            "the catalogue has no image for it",
        ));
    };
    if let Verdict::Verified(image_id) = verify(docker, image, platform, expected).await? {
        log(&format!("{reference}: already present, digests verified"));
        return Ok(Ensured {
            reference,
            image_id,
            pulled: false,
        });
    }
    pull(docker, &reference, Some(platform), token, log).await?;
    if !lists_manifests(docker, &reference).await? {
        // Classic store or Podman: let the runtime check the platform manifest's hash too. A
        // single manifest has one platform, so none is asked for: a manifest for another
        // platform is pulled as it is and then fails the image-ID comparison.
        pull(
            docker,
            &image.platform_reference(expected),
            None,
            token,
            log,
        )
        .await?;
    }
    match verify(docker, image, platform, expected).await? {
        Verdict::Verified(image_id) => {
            log(&format!("{reference}: pulled, {platform} digest verified"));
            Ok(Ensured {
                reference,
                image_id,
                pulled: true,
            })
        }
        Verdict::Absent => Err(pull_failed(
            &reference,
            &format!("the runtime has no {platform} image after the pull"),
        )),
        Verdict::Mismatch(found) => Err(mismatch(image, platform, Some(expected), &found)),
    }
}

/// Inspects `reference`, with its manifests where the runtime lists them; `None` if absent.
async fn inspect(
    docker: &Docker,
    reference: &str,
) -> Result<Option<bollard::models::ImageInspect>, RpcError> {
    match docker
        .inspect_image(
            reference,
            Some(InspectImageOptions {
                manifests: true,
                platform: None,
            }),
        )
        .await
    {
        Ok(i) => Ok(Some(i)),
        Err(bollard::errors::Error::DockerResponseServerError {
            status_code: 404, ..
        }) => Ok(None),
        Err(e) => Err(pull_failed(reference, &e.to_string())),
    }
}

async fn lists_manifests(docker: &Docker, reference: &str) -> Result<bool, RpcError> {
    Ok(inspect(docker, reference)
        .await?
        .and_then(|i| i.manifests)
        .is_some_and(|m| !m.is_empty()))
}

async fn verify(
    docker: &Docker,
    image: &Pinned,
    platform: &str,
    expected: &str,
) -> Result<Verdict, RpcError> {
    let Some(index) = inspect(docker, &image.reference()).await? else {
        return Ok(Verdict::Absent);
    };
    let id = index.id.clone().unwrap_or_default();
    if let Some(manifests) = index.manifests.as_deref().filter(|m| !m.is_empty()) {
        return Ok(match listed(manifests, platform, expected) {
            Verdict::Verified(_) => Verdict::Verified(id),
            v => v,
        });
    }
    // No manifest list: the platform reference must be the same image.
    Ok(
        match inspect(docker, &image.platform_reference(expected)).await? {
            None => Verdict::Absent,
            Some(p) if p.id.as_deref() == Some(id.as_str()) && !id.is_empty() => {
                Verdict::Verified(id)
            }
            Some(p) => Verdict::Mismatch(format!(
                "{} is image {}, but {expected} is image {}",
                image.index_digest,
                id,
                p.id.unwrap_or_default()
            )),
        },
    )
}

/// Whether `os/arch` (`linux/arm64`) names this manifest's platform; the variant (`v8`) isn't
/// compared.
fn is_platform(m: &ImageManifestSummary, platform: &str) -> bool {
    let Some(p) = m.image_data.as_ref().map(|d| &d.platform) else {
        return false;
    };
    let (os, arch) = platform.split_once('/').unwrap_or((platform, ""));
    p.os.as_deref() == Some(os) && p.architecture.as_deref() == Some(arch)
}

/// The verdict from a runtime's manifest list.
fn listed(manifests: &[ImageManifestSummary], platform: &str, expected: &str) -> Verdict {
    let images = || {
        manifests
            .iter()
            .filter(|m| m.kind == Some(ImageManifestSummaryKindEnum::IMAGE))
    };
    match images().find(|m| m.id == expected) {
        Some(m) if !is_platform(m, platform) => {
            Verdict::Mismatch(format!("{expected} is for another platform in this index"))
        }
        Some(m) if m.available => Verdict::Verified(expected.to_owned()),
        Some(_) => Verdict::Absent,
        None => Verdict::Mismatch(images().find(|m| is_platform(m, platform)).map_or_else(
            || format!("the index has no {platform} image"),
            |m| format!("the index's {platform} image is {}", m.id),
        )),
    }
}

async fn pull(
    docker: &Docker,
    reference: &str,
    platform: Option<&str>,
    token: &CancelToken,
    log: &(dyn Fn(&str) + Send + Sync),
) -> Result<(), RpcError> {
    token.checkpoint()?;
    log(&format!("pulling {reference}"));
    let mut stream = docker.create_image(
        Some(CreateImageOptions {
            from_image: Some(reference.to_owned()),
            platform: platform.unwrap_or_default().to_owned(),
            ..Default::default()
        }),
        None,
        None,
    );
    let drained = async {
        while let Some(item) = stream.next().await {
            let info = item.map_err(|e| pull_failed(reference, &e.to_string()))?;
            // Per-layer status changes; byte-count updates are left out.
            let counting = info
                .progress_detail
                .as_ref()
                .is_some_and(|p| p.current.is_some());
            if !counting && let Some(status) = info.status {
                match info.id {
                    Some(id) => log(&format!("{id}: {status}")),
                    None => log(&status),
                }
            }
        }
        Ok(())
    };
    tokio::select! {
        r = drained => r,
        reason = token.cancelled() => Err(Cancelled { reason }.into()),
    }
}

fn pull_failed(reference: &str, why: &str) -> RpcError {
    RpcError::veltrix(
        "RUNTIME_IMAGE_PULL_FAILED",
        format!("{reference} couldn't be pulled: {why}"),
        json!({ "image": reference }),
    )
}

fn mismatch(image: &Pinned, platform: &str, expected: Option<&str>, found: &str) -> RpcError {
    RpcError::veltrix(
        "RUNTIME_IMAGE_DIGEST_MISMATCH",
        format!(
            "{} for {platform} isn't the image the catalogue names: {found}",
            image.reference()
        ),
        json!({
            "image": image.reference(),
            "platform": platform,
            "expected": expected,
            "found": found,
        }),
    )
}

#[cfg(test)]
mod tests;
