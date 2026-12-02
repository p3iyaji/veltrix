use super::*;
use crate::runtime::check::{PROBE_IMAGE, probe_image};
use crate::runtime::{Search, detect};
use bollard::models::{ImageManifestSummaryImageData, OciPlatform};

const A: &str = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const C: &str = "sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

#[test]
fn digests_and_references() {
    assert!(is_digest(A));
    assert!(!is_digest("sha256:AAAA"));
    assert!(!is_digest(&A.replace("sha256", "sha512")));
    assert!(!is_digest(&A.to_uppercase()));
    assert_eq!(
        repository("docker.io/library/php:8.4.15-cli-bookworm"),
        "docker.io/library/php"
    );
    assert_eq!(repository(&format!("php@{A}")), "php");
    assert_eq!(
        repository("registry:5000/team/app"),
        "registry:5000/team/app"
    );
    assert_eq!(
        repository("registry:5000/team/app:1"),
        "registry:5000/team/app"
    );
    assert_eq!(platform("linux", "aarch64"), "linux/arm64");
    assert_eq!(platform("linux", "x86_64"), "linux/amd64");
    assert_eq!(platform("linux", "arm64"), "linux/arm64");
}

#[test]
fn catalogue_entries_are_checked() {
    let entry = json!({
        "ref": "docker.io/library/php:8.4.15-cli-bookworm",
        "index_digest": A,
        "platforms": { "linux/amd64": B, "linux/arm64": C },
        "source": "docker-official-image",
    });
    let p = Pinned::from_entry(&entry).unwrap();
    assert_eq!(p.reference(), format!("docker.io/library/php@{A}"));
    assert_eq!(p.platforms["linux/arm64"], C);
    for bad in [
        json!({ "ref": "php:8", "index_digest": "sha256:short", "platforms": { "linux/amd64": B } }),
        json!({ "ref": "php:8", "index_digest": A, "platforms": { "linux/amd64": "latest" } }),
        json!({ "ref": "php:8", "index_digest": A, "platforms": {} }),
        json!({ "ref": "php:8", "index_digest": A }),
    ] {
        assert_eq!(Pinned::from_entry(&bad), None, "{bad}");
    }
    let probe = probe_image();
    assert_eq!(probe.reference(), PROBE_IMAGE);
    assert!(probe.valid());
}

fn manifest(id: &str, arch: &str, available: bool) -> ImageManifestSummary {
    ImageManifestSummary {
        id: id.to_owned(),
        available,
        kind: Some(ImageManifestSummaryKindEnum::IMAGE),
        image_data: Some(ImageManifestSummaryImageData {
            platform: OciPlatform {
                os: Some("linux".into()),
                architecture: Some(arch.into()),
                ..Default::default()
            },
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn manifest_lists_decide_the_platform_digest() {
    let list = [manifest(B, "amd64", false), manifest(C, "arm64", true)];
    assert_eq!(
        listed(&list, "linux/arm64", C),
        Verdict::Verified(C.to_owned())
    );
    // Listed but not downloaded: pull it.
    assert_eq!(listed(&list, "linux/amd64", B), Verdict::Absent);
    // The catalogue's digest is another platform's.
    assert!(matches!(
        listed(&list, "linux/arm64", B),
        Verdict::Mismatch(_)
    ));
    // Not in the index at all.
    let Verdict::Mismatch(found) = listed(&list, "linux/arm64", A) else {
        panic!()
    };
    assert!(found.contains(C), "{found}");
    // Attestations don't count as images.
    let mut att = manifest(A, "arm64", true);
    att.kind = Some(ImageManifestSummaryKindEnum::ATTESTATION);
    assert!(matches!(
        listed(&[att], "linux/arm64", A),
        Verdict::Mismatch(_)
    ));
}

/// Against a real runtime running Linux containers, when there is one (CI's Ubuntu runner uses
/// Docker's classic store, Docker Desktop the containerd store): the probe image is pulled
/// and verified, found again without a pull, and a wrong platform digest is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_runtime_pulls_and_verifies() {
    let detected = detect(&Search::system(), None).await;
    let Some((i, docker)) = detected.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return;
    };
    let info = detected.reports[i].info.clone().unwrap();
    if info.os != "linux" {
        eprintln!("{} runs {} containers: skipped", info.product, info.os);
        return;
    }
    let platform = platform(&info.os, &info.arch);
    let token = CancelToken::new();
    let lines = std::sync::Mutex::new(Vec::<String>::new());
    let log = |l: &str| lines.lock().unwrap().push(l.to_owned());
    let image = probe_image();
    let first = ensure(&docker, &image, &platform, &token, &log)
        .await
        .unwrap();
    assert_eq!(first.reference, PROBE_IMAGE);
    assert!(first.image_id.starts_with("sha256:"), "{first:?}");
    let again = ensure(&docker, &image, &platform, &token, &log)
        .await
        .unwrap();
    assert!(!again.pulled, "already present and verified");
    assert_eq!(again.image_id, first.image_id);
    eprintln!("{}", lines.lock().unwrap().join("\n"));

    // The other platform's manifest named for this one.
    let other = if platform == "linux/arm64" {
        "linux/amd64"
    } else {
        "linux/arm64"
    };
    let mut wrong = image.clone();
    let swapped = wrong.platforms[other].clone();
    wrong.platforms.insert(platform.clone(), swapped);
    let e = ensure(&docker, &wrong, &platform, &token, &log)
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "RUNTIME_IMAGE_DIGEST_MISMATCH", "{e:?}");
    assert_eq!(e.data["details"]["platform"], platform.as_str(), "{e:?}");

    // A platform the catalogue doesn't have.
    let e = ensure(&docker, &image, "linux/s390x", &token, &log)
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "RUNTIME_IMAGE_DIGEST_MISMATCH");

    // A cancelled job doesn't start a pull.
    let missing = Pinned {
        index_digest: A.into(),
        platforms: [(platform.clone(), B.into())].into(),
        ..image
    };
    token.cancel(crate::cancel::CancelReason::User);
    let e = ensure(&docker, &missing, &platform, &token, &log)
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "JOB_CANCELLED");
}
