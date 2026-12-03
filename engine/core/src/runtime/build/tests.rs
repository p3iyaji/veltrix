use std::sync::Mutex;
use std::time::Duration;

use super::*;
use crate::runtime::check::PROBE_IMAGE;
use crate::runtime::image::platform;
use crate::test_support::TempDir;

const VALUE: &str = "canary-9f2c41d7e8";

#[derive(Default)]
struct Captured {
    lines: Mutex<Vec<(Stream, String)>>,
    protected: Mutex<Vec<String>>,
    steps: Mutex<Vec<(usize, usize)>>,
}

impl Output for Captured {
    fn line(&self, stream: Stream, line: &str) {
        self.lines.lock().unwrap().push((stream, line.to_owned()));
    }
    fn steps(&self, done: usize, total: usize) {
        self.steps.lock().unwrap().push((done, total));
    }
    fn protect(&self, name: &str, _value: &SecretString) -> bool {
        self.protected.lock().unwrap().push(name.to_owned());
        true
    }
}

impl Captured {
    fn text(&self) -> String {
        let lines = self.lines.lock().unwrap();
        lines
            .iter()
            .map(|(_, l)| l.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn secret(name: &str, version: &str) -> BuildSecret {
    BuildSecret {
        name: name.into(),
        version: version.into(),
        value: SecretString::from(VALUE),
    }
}

fn labels() -> Labels {
    Labels {
        install: "test-install".into(),
        job: [7; 16],
        run: None,
        project: None,
    }
}

#[test]
fn base64_decodes_buildkit_log_data() {
    assert_eq!(
        base64_decode("MTEKaGVsbG8tZnJvbS1zdGVwCg==").unwrap(),
        b"11\nhello-from-step\n"
    );
    assert_eq!(base64_decode("").unwrap(), b"");
    assert_eq!(base64_decode("YQ==").unwrap(), b"a");
    assert_eq!(base64_decode("YWI=").unwrap(), b"ab");
    assert_eq!(base64_decode("YWJj").unwrap(), b"abc");
    assert_eq!(base64_decode("YWJ"), None, "unpadded");
    assert_eq!(base64_decode("Y!=="), None);
}

#[test]
fn rawjson_becomes_log_lines_and_step_counts() {
    let mut p = Progress::default();
    let started =
        r#"{"vertexes":[{"digest":"sha256:1","name":"[1/2] FROM busybox","started":"t"}]}"#;
    assert_eq!(p.decode(started), ["[1/2] FROM busybox"]);
    assert!(p.decode(started).is_empty(), "a step is named once");
    let cached = r#"{"vertexes":[{"digest":"sha256:1","name":"[1/2] FROM busybox","started":"t","completed":"t","cached":true}]}"#;
    assert_eq!(p.decode(cached), ["CACHED [1/2] FROM busybox"]);
    // Output split across messages is joined at newlines (aGVs = "hel", bG8KYnll = "lo\nbye").
    let a = r#"{"logs":[{"vertex":"sha256:2","stream":1,"data":"aGVs"}]}"#;
    let b = r#"{"logs":[{"vertex":"sha256:2","stream":1,"data":"bG8KYnll"}]}"#;
    assert!(p.decode(a).is_empty());
    assert_eq!(p.decode(b), ["hello"]);
    let failed = r#"{"vertexes":[{"digest":"sha256:2","name":"[2/2] RUN exit 3","started":"t","completed":"t","error":"process did not complete successfully: exit code: 3"}]}"#;
    let lines = p.decode(failed);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("ERROR [2/2] RUN exit 3")),
        "{lines:?}"
    );
    assert!(p.error.as_deref().unwrap().contains("exit code: 3"));
    assert_eq!((p.done.len(), p.seen.len()), (2, 2));
    assert_eq!(p.decode("not json"), ["not json"]);
    // The lint about our own versions ARG is dropped; about any other ARG it's kept.
    let own = r#"{"warnings":[{"short":"U2VjcmV0c1VzZWRJbkFyZ09yRW52OiBEbyBub3QgdXNlIEFSRyBvciBFTlYgaW5zdHJ1Y3Rpb25zIGZvciBzZW5zaXRpdmUgZGF0YSAoQVJHICJWRUxUUklYX1NFQ1JFVF9WRVJTSU9OUyIpIChsaW5lIDIp"}]}"#;
    assert!(p.decode(own).is_empty());
    let other = r#"{"warnings":[{"short":"U2VjcmV0c1VzZWRJbkFyZ09yRW52OiBEbyBub3QgdXNlIEFSRyBvciBFTlYgaW5zdHJ1Y3Rpb25zIGZvciBzZW5zaXRpdmUgZGF0YSAoQVJHICJEQl9QQVNTV09SRCIpIChsaW5lIDIp"}]}"#;
    assert_eq!(p.decode(other).len(), 1);
}

#[test]
fn a_failure_quotes_the_error_not_the_warning_summary() {
    let tail = |lines: &[&str]| {
        let mut t = Tail::default();
        for l in lines {
            t.push(l);
        }
        t
    };
    // `docker build` (plain progress): the warning summary comes after the step's error.
    let t = tail(&[
        "#5 [2/2] RUN false",
        "#5 ERROR: process \"/bin/sh -c false\" did not complete successfully: exit code: 1",
        "------",
        " \u{1b}[33m1 warning found (use docker --debug to expand):\u{1b}[0m",
        " - SecretsUsedInArgOrEnv: Do not use ARG or ENV instructions for sensitive data (line 2)",
        "ERROR: failed to build: failed to solve: process \"/bin/sh -c false\" did not complete successfully: exit code: 1",
    ]);
    assert_eq!(
        t.error.as_deref(),
        Some(
            "ERROR: failed to build: failed to solve: process \"/bin/sh -c false\" did not complete successfully: exit code: 1"
        )
    );
    // A step's error, when the CLI's own line is missing.
    let t = tail(&[
        "#5 ERROR: exit code: 3",
        " 1 warning found (use docker --debug to expand):",
    ]);
    assert_eq!(t.error.as_deref(), Some("#5 ERROR: exit code: 3"));
    // Podman.
    let t = tail(&[
        "STEP 2/2: RUN false",
        "Error: building at STEP \"RUN false\": exit status 1",
    ]);
    assert_eq!(
        t.error.as_deref(),
        Some("Error: building at STEP \"RUN false\": exit status 1")
    );
    // No error line: the last line that isn't a warning, without colour codes.
    let t = tail(&[
        "\u{1b}[31mno space left on device\u{1b}[0m",
        " 2 warnings found:",
        "warning: x",
    ]);
    assert_eq!(
        (t.error, t.last.as_deref()),
        (None, Some("no space left on device"))
    );
    assert_eq!(strip_ansi("\u{1b}[1;33mhi\u{1b}[0m \u{1b}7ok"), "hi ok");
}

#[test]
fn secret_versions_arg_is_checked_per_stage() {
    assert_eq!(
        secret_versions_arg("FROM a\nRUN true\n"),
        SecretArg::NoSecrets
    );
    assert_eq!(
        secret_versions_arg(
            "FROM a\nARG VELTRIX_SECRET_VERSIONS\nRUN --mount=type=secret,id=t \\\n  cat /run/secrets/t\n"
        ),
        SecretArg::Declared
    );
    assert_eq!(
        secret_versions_arg(
            "FROM a\nRUN --mount=type=secret,id=t true\nARG VELTRIX_SECRET_VERSIONS\n"
        ),
        SecretArg::Missing,
        "declared after the mount"
    );
    assert_eq!(
        secret_versions_arg(
            "ARG VELTRIX_SECRET_VERSIONS\nFROM a\nRUN --mount=type=secret,id=t true\n"
        ),
        SecretArg::Missing,
        "a global ARG isn't in the stage's scope"
    );
    assert_eq!(
        secret_versions_arg(
            "FROM a AS one\nARG VELTRIX_SECRET_VERSIONS=\nRUN --mount=type=secret,id=t true\nFROM b\nRUN --mount=type=secret,id=t true\n"
        ),
        SecretArg::Missing,
        "each stage needs it"
    );
    assert_eq!(
        secret_versions_arg("# RUN --mount=type=secret,id=t\nFROM a\n"),
        SecretArg::NoSecrets
    );
}

#[test]
fn requests_are_validated() {
    let dir = TempDir::new("build-validate");
    let worktrees = dir.path().join("worktrees");
    let ctx = worktrees.join("run1");
    std::fs::create_dir_all(&ctx).unwrap();
    let outside = dir.path().join("elsewhere");
    std::fs::create_dir_all(&outside).unwrap();
    let l = labels();
    let ok = [secret("token", "v2")];
    let base = || Request {
        context: &ctx,
        dockerfile: None,
        platform: "linux/arm64",
        tag: None,
        secrets: &ok,
        no_cache: false,
        labels: &l,
    };
    validate(&base(), &worktrees).unwrap();
    let code = |r: Request<'_>| validate(&r, &worktrees).unwrap_err().data["code"].clone();
    assert_eq!(
        code(Request {
            context: &outside,
            ..base()
        }),
        "RUNTIME_PROFILE_REFUSED"
    );
    assert_eq!(
        code(Request {
            context: &ctx.join("missing"),
            ..base()
        }),
        "RUNTIME_PROFILE_REFUSED"
    );
    for f in ["../Dockerfile", "/etc/passwd", "a/../../b"] {
        assert_eq!(
            code(Request {
                dockerfile: Some(f),
                ..base()
            }),
            "RUNTIME_PROFILE_REFUSED",
            "{f}"
        );
    }
    assert_eq!(
        code(Request {
            platform: "linux/s390x",
            ..base()
        }),
        "RUNTIME_PROFILE_REFUSED"
    );
    assert_eq!(
        code(Request {
            tag: Some("--push"),
            ..base()
        }),
        "RUNTIME_PROFILE_REFUSED"
    );
    // A comma would add options to `--secret id=…,env=…`.
    for bad in [
        secret("a,src=/etc/passwd", "1"),
        secret("a", "1,x"),
        secret("", "1"),
    ] {
        let s = [bad];
        assert_eq!(
            code(Request {
                secrets: &s,
                ..base()
            }),
            "RUNTIME_PROFILE_REFUSED"
        );
    }
    let twice = [secret("a", "1"), secret("a", "2")];
    assert_eq!(
        code(Request {
            secrets: &twice,
            ..base()
        }),
        "RUNTIME_PROFILE_REFUSED"
    );
}

#[test]
fn arguments_name_secrets_but_never_carry_values() {
    let ctx = Path::new("/data/worktrees/run1");
    let l = labels();
    let s = [secret("token", "v2"), secret("npm", "7")];
    let r = Request {
        context: ctx,
        dockerfile: Some("docker/Dockerfile"),
        platform: "linux/amd64",
        tag: Some("veltrix.local/app:1"),
        secrets: &s,
        no_cache: true,
        labels: &l,
    };
    let iid = Path::new("/tmp/iid");
    let a = args(&Tool::Buildx("docker".into()), &r, iid);
    let joined = a.join(" ");
    assert!(
        joined.starts_with("buildx build --load --progress=rawjson --iidfile /tmp/iid"),
        "{joined}"
    );
    assert!(joined.contains("--build-arg VELTRIX_SECRET_VERSIONS=token:v2,npm:7"));
    assert!(joined.contains("--secret id=token,env=VELTRIX_BUILD_SECRET_0"));
    assert!(joined.contains("--secret id=npm,env=VELTRIX_BUILD_SECRET_1"));
    assert!(joined.contains("--platform linux/amd64"));
    assert!(joined.contains("--no-cache"));
    assert!(joined.contains("--label dev.veltrix.install=test-install"));
    assert!(!joined.contains(VALUE), "no secret values in argv");
    assert!(
        !a.iter().any(|x| x.starts_with("--allow")),
        "no entitlements"
    );
    assert_eq!(
        a.last().unwrap(),
        "/data/worktrees/run1",
        "the context comes last"
    );
    let d = args(&Tool::DockerBuild("docker".into()), &r, iid);
    assert_eq!(&d[..2], ["build", "--progress=plain"]);
    let p = args(&Tool::Podman("podman".into()), &r, iid);
    assert_eq!(&p[..2], ["--remote", "build"]);
}

/// A runtime running Linux containers with its build CLI installed, when there is one.
async fn real() -> Option<(Tool, String, String)> {
    let detected = crate::test_support::test_runtime().await;
    let Some((i, _)) = detected.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return None;
    };
    let report = &detected.reports[i];
    let info = report.info.clone()?;
    if info.os != "linux" {
        eprintln!("{} runs {} containers: skipped", info.product, info.os);
        return None;
    }
    let Some(tool) = Tool::find(&info.product, &report.candidate.url).await else {
        eprintln!("no build CLI: skipped");
        return None;
    };
    Some((
        tool,
        report.candidate.url.clone(),
        platform(&info.os, &info.arch),
    ))
}

fn context(dir: &TempDir, dockerfile: &str) -> (PathBuf, PathBuf) {
    let worktrees = dir.path().join("worktrees");
    let ctx = worktrees.join("run");
    std::fs::create_dir_all(&ctx).unwrap();
    std::fs::write(ctx.join("Dockerfile"), dockerfile).unwrap();
    (worktrees, ctx)
}

/// Builds with a secret mount: the step reads the secret, its value appears nowhere in the
/// output or the image's history, the image ID comes back, and progress is reported.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_build_mounts_secrets_without_leaking_them() {
    let Some((found, endpoint, platform)) = real().await else {
        return;
    };
    // Where buildx is present, the `docker build` fallback is tried too.
    let mut tools = vec![found.clone()];
    if let Tool::Buildx(p) = &found {
        tools.push(Tool::DockerBuild(p.clone()));
    }
    for tool in tools {
        secret_build(&tool, &endpoint, &platform).await;
    }
}

async fn secret_build(tool: &Tool, endpoint: &str, platform: &str) {
    eprintln!("{tool:?}");
    let dir = TempDir::new("build-real");
    let (worktrees, ctx) = context(
        &dir,
        &format!(
            "FROM {PROBE_IMAGE}\nARG {SECRET_VERSIONS_ARG}\nRUN --mount=type=secret,id=token wc -c < /run/secrets/token && echo step-output-ok\n"
        ),
    );
    let l = labels();
    let s = [secret("token", "v1")];
    let tag = "veltrix.local/test/build-secret:1";
    let request = Request {
        context: &ctx,
        dockerfile: None,
        platform,
        tag: Some(tag),
        secrets: &s,
        no_cache: true,
        labels: &l,
    };
    let out = Captured::default();
    let built = build(
        tool,
        endpoint,
        &worktrees,
        &request,
        &CancelToken::new(),
        &out,
    )
    .await
    .unwrap_or_else(|e| panic!("{e:?}\n{}", out.text()));
    let text = out.text();
    eprintln!("{text}");
    assert!(built.image_id.starts_with("sha256:"), "{built:?}");
    assert_eq!(
        *out.protected.lock().unwrap(),
        ["token"],
        "protected before release"
    );
    assert!(
        text.contains("step-output-ok"),
        "the step's output is logged"
    );
    assert!(
        text.contains(&VALUE.len().to_string()),
        "the secret was readable in the step"
    );
    assert!(!text.contains(VALUE));
    assert!(
        !text.contains("SecretsUsedInArgOrEnv"),
        "our own ARG isn't flagged"
    );
    if matches!(tool, Tool::Buildx(_)) {
        assert!(
            !out.steps.lock().unwrap().is_empty(),
            "rawjson progress counted"
        );
    }

    let docker = crate::test_support::test_runtime()
        .await
        .selected
        .unwrap()
        .1;
    let history = docker.image_history(&built.image_id).await.unwrap();
    let created: String = history.iter().map(|h| h.created_by.as_str()).collect();
    assert!(!created.contains(VALUE), "not in the image's history");
    let inspect = docker
        .inspect_image(
            &built.image_id,
            None::<bollard::query_parameters::InspectImageOptions>,
        )
        .await
        .unwrap();
    let image_labels = inspect.config.and_then(|c| c.labels).unwrap_or_default();
    assert_eq!(
        image_labels.get("dev.veltrix.install").map(String::as_str),
        Some("test-install")
    );
    let _ = docker
        .remove_image(
            tag,
            Some(bollard::query_parameters::RemoveImageOptions {
                force: true,
                ..Default::default()
            }),
            None,
        )
        .await;
}

/// A failing step is `RUNTIME_BUILD_FAILED` with its output logged; a cancel kills the build.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_build_fails_and_cancels_cleanly() {
    let Some((tool, endpoint, platform)) = real().await else {
        return;
    };
    let dir = TempDir::new("build-fail");
    let (worktrees, ctx) = context(
        &dir,
        &format!("FROM {PROBE_IMAGE}\nRUN echo boom-output && exit 3\n"),
    );
    let l = labels();
    let request = Request {
        context: &ctx,
        dockerfile: None,
        platform: &platform,
        tag: None,
        secrets: &[],
        no_cache: true,
        labels: &l,
    };
    let out = Captured::default();
    let e = build(
        &tool,
        &endpoint,
        &worktrees,
        &request,
        &CancelToken::new(),
        &out,
    )
    .await
    .unwrap_err();
    assert_eq!(e.data["code"], "RUNTIME_BUILD_FAILED", "{e:?}");
    let message = e.data["message"].as_str().unwrap_or_default();
    assert!(
        message.contains('3') && !message.contains("warning") && !message.contains('\u{1b}'),
        "the message quotes the failing step's exit: {message}"
    );
    assert!(out.text().contains("boom-output"), "{}", out.text());

    std::fs::write(
        ctx.join("Dockerfile"),
        format!("FROM {PROBE_IMAGE}\nRUN sleep 120\n"),
    )
    .unwrap();
    let token = CancelToken::new();
    let canceller = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(3)).await;
        canceller.cancel(crate::cancel::CancelReason::User);
    });
    let started = std::time::Instant::now();
    let e = build(
        &tool,
        &endpoint,
        &worktrees,
        &request,
        &token,
        &Captured::default(),
    )
    .await
    .unwrap_err();
    assert_eq!(e.data["code"], "JOB_CANCELLED", "{e:?}");
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
}
