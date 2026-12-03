use super::*;
use crate::test_support::TempDir;

fn search(os: &'static str, vars: &[(&str, String)]) -> Search {
    let vars: Vec<(String, OsString)> = vars
        .iter()
        .map(|(k, v)| ((*k).to_owned(), OsString::from(v)))
        .collect();
    Search {
        env: Box::new(move |k| vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())),
        os,
        podman_sockets: Some(vec![PathBuf::from(
            "/tmp/podman/podman-machine-default-api.sock",
        )]),
    }
}

fn urls(list: &[Candidate]) -> Vec<(String, String)> {
    list.iter()
        .map(|c| (c.source.clone(), c.url.clone()))
        .collect()
}

// ---- Endpoints -----------------------------------------------------------------------------

#[test]
fn only_local_endpoints_parse() {
    assert_eq!(
        Endpoint::parse("unix:///var/run/docker.sock"),
        Ok(Endpoint::Unix("/var/run/docker.sock".into()))
    );
    for pipe in [
        "npipe:////./pipe/docker_engine",
        "npipe://./pipe/docker_engine",
        r"npipe://\\.\pipe\docker_engine",
    ] {
        assert_eq!(
            Endpoint::parse(pipe),
            Ok(Endpoint::Pipe("docker_engine".into())),
            "{pipe}"
        );
    }
    assert_eq!(
        Endpoint::Pipe("docker_engine".into()).url(),
        "npipe:////./pipe/docker_engine"
    );
    #[cfg(unix)]
    assert_eq!(
        Endpoint::parse("unix:///a/b.sock").unwrap().url(),
        "unix:///a/b.sock"
    );
    for (bad, why) in [
        ("tcp://127.0.0.1:2375", "network endpoints"),
        ("https://docker.example.com", "network endpoints"),
        ("ssh://me@host", "SSH"),
        ("unix://relative.sock", "absolute"),
        ("unix://", "absolute"),
        ("npipe:////./pipe/", "local pipe"),
        ("npipe:////server/pipe/x", "local pipe"),
        ("/var/run/docker.sock", "unix://"),
        ("", "unix://"),
    ] {
        let e = Endpoint::parse(bad).unwrap_err();
        assert!(e.contains(why), "{bad}: {e}");
    }
}

#[test]
fn the_api_version_is_the_lower_of_the_two() {
    let v = |s: &str| {
        let c = agreed(s);
        (c.major_version, c.minor_version)
    };
    let newest = bollard::API_DEFAULT_VERSION;
    assert_eq!(v("1.56"), (1, 56));
    assert_eq!(v("1.41"), (1, 41));
    assert_eq!(v("1.99"), (newest.major_version, newest.minor_version));
    assert_eq!(v("2.0"), (newest.major_version, newest.minor_version));
    for junk in ["", "x", "1", "1.x"] {
        assert_eq!(v(junk), (1, 41), "{junk}");
    }
}

// ---- Candidates ----------------------------------------------------------------------------

#[tokio::test]
async fn macos_candidates_follow_the_spec_order() {
    let home = TempDir::new("rt-mac");
    let h = home.path().display().to_string();
    // The Docker CLI's current context is Colima's.
    let docker = home.path().join(".docker");
    let meta = docker
        .join("contexts/meta")
        .join(hex(&Sha256::digest(b"colima")));
    std::fs::create_dir_all(&meta).unwrap();
    std::fs::write(docker.join("config.json"), r#"{"currentContext":"colima"}"#).unwrap();
    let colima = format!("unix://{h}/.colima/default/docker.sock");
    // Built as JSON, not pasted: Windows paths carry backslashes.
    let meta_json = json!({"Name": "colima", "Endpoints": {"docker": {"Host": colima}}});
    std::fs::write(meta.join("meta.json"), meta_json.to_string()).unwrap();

    let s = search(
        "macos",
        &[
            ("HOME", h.clone()),
            ("DOCKER_HOST", "tcp://127.0.0.1:2375".into()),
        ],
    );
    assert_eq!(
        urls(&s.candidates().await),
        [
            ("DOCKER_HOST".into(), "tcp://127.0.0.1:2375".into()),
            ("context:colima".into(), colima.clone()),
            (
                "Docker Desktop".into(),
                format!("unix://{h}/.docker/run/docker.sock")
            ),
            (
                "OrbStack".into(),
                format!("unix://{h}/.orbstack/run/docker.sock")
            ),
            // Colima's known socket is the context's, listed once.
            (
                "Rancher Desktop".into(),
                format!("unix://{h}/.rd/docker.sock")
            ),
            (
                "Podman".into(),
                "unix:///tmp/podman/podman-machine-default-api.sock".into()
            ),
            ("Docker".into(), "unix:///var/run/docker.sock".into()),
        ]
        .map(|(a, b): (String, String)| (a, b))
    );

    // DOCKER_CONTEXT wins over config.json; `default` means no context.
    let s = search(
        "macos",
        &[("HOME", h.clone()), ("DOCKER_CONTEXT", "default".into())],
    );
    assert!(
        !s.candidates()
            .await
            .iter()
            .any(|c| c.source.starts_with("context:"))
    );
    // A context that doesn't exist is skipped.
    let s = search(
        "macos",
        &[("HOME", h.clone()), ("DOCKER_CONTEXT", "nope".into())],
    );
    assert!(
        !s.candidates()
            .await
            .iter()
            .any(|c| c.source.starts_with("context:"))
    );
    // DOCKER_CONFIG moves the CLI's folder.
    let s = search(
        "macos",
        &[
            ("HOME", "/elsewhere".into()),
            ("DOCKER_CONFIG", docker.display().to_string()),
        ],
    );
    assert_eq!(s.candidates().await[0].source, "context:colima");
}

#[tokio::test]
async fn linux_and_windows_candidates() {
    let s = search(
        "linux",
        &[
            ("HOME", "/home/a".into()),
            ("XDG_RUNTIME_DIR", "/run/user/1000".into()),
        ],
    );
    assert_eq!(
        urls(&s.candidates().await),
        [
            (
                "Docker Desktop",
                "unix:///home/a/.docker/desktop/docker.sock"
            ),
            ("Docker (rootless)", "unix:///run/user/1000/docker.sock"),
            ("Podman", "unix:///run/user/1000/podman/podman.sock"),
            ("Docker", "unix:///var/run/docker.sock"),
            ("Podman", "unix:///run/podman/podman.sock"),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
    );
    let s = search(
        "windows",
        &[
            ("USERPROFILE", r"C:\Users\a".into()),
            ("HOME", "/ignored".into()),
        ],
    );
    assert_eq!(
        urls(&s.candidates().await),
        [
            ("Docker", "npipe:////./pipe/docker_engine"),
            ("Podman", "npipe:////./pipe/podman-machine-default"),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
    );
    // The same pipe twice, spelled differently, is listed once.
    let s = search(
        "windows",
        &[("DOCKER_HOST", "npipe://./pipe/Docker_Engine".into())],
    );
    assert_eq!(s.candidates().await.len(), 2);
}

// ---- Detection (Unix: fake runtimes on sockets) --------------------------------------------

#[cfg(unix)]
mod detection {
    use super::*;
    use crate::test_support::{FakeDocker, stale_socket};

    /// A Linux-style machine in a temp dir: Docker Desktop's socket is stale, Podman's answers.
    fn machine(dir: &TempDir) -> (Search, PathBuf, PathBuf) {
        let home = dir.path().join("h");
        let run = dir.path().join("r");
        let desktop = home.join(".docker/desktop/docker.sock");
        let podman = run.join("podman/podman.sock");
        stale_socket(&desktop);
        let s = search(
            "linux",
            &[
                ("HOME", home.display().to_string()),
                ("XDG_RUNTIME_DIR", run.display().to_string()),
                ("DOCKER_HOST", "tcp://127.0.0.1:2375".into()),
            ],
        );
        (s, desktop, podman)
    }

    fn report<'a>(d: &'a Detected, url: &str) -> &'a Report {
        d.reports
            .iter()
            .find(|r| r.candidate.url == url)
            .unwrap_or_else(|| panic!("{url} not listed"))
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_first_runtime_that_answers_is_used() {
        let dir = TempDir::short("rt");
        let (s, desktop, podman) = machine(&dir);
        let _fake = FakeDocker::start(&podman, "Podman Engine");
        let d = detect(&s, None).await;

        let podman_url = Endpoint::Unix(podman.clone()).url();
        assert_eq!(report(&d, "tcp://127.0.0.1:2375").status, "unsupported");
        let stale = report(&d, &Endpoint::Unix(desktop).url());
        assert_eq!(stale.status, "unreachable", "{stale:?}");
        let rootless = Endpoint::Unix(dir.path().join("r/docker.sock")).url();
        assert_eq!(report(&d, &rootless).status, "missing");
        let found = report(&d, &podman_url);
        assert_eq!(found.status, "available");
        assert_eq!(found.info.as_ref().unwrap().product, "Podman Engine");

        let status = d.status_json();
        assert_eq!(
            status,
            json!({"state":"ready","source":"detected","product":"Podman Engine",
                   "version":"27.0.0","api_version":"1.47","os":"linux","arch":"arm64"})
        );
        let out = d.detect_json();
        assert_eq!(out["endpoint"], podman_url.as_str());
        assert_eq!(out["selected_endpoint"], Value::Null);
        // A client that works.
        let (_, docker) = d.selected.as_ref().unwrap();
        assert_eq!(docker.ping().await.unwrap(), "OK");
        // The kept client allows long requests (a log stream follows a whole job).
        assert_eq!(docker.timeout(), CLIENT_TIMEOUT);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn apis_older_than_1_41_are_refused() {
        let dir = TempDir::short("rt-old");
        let (s, _desktop, podman) = machine(&dir);
        let _old = FakeDocker::start_with_api(&podman, "Old Engine", "1.40");
        let d = detect(&s, None).await;
        let old = report(&d, &Endpoint::Unix(podman.clone()).url());
        assert_eq!(old.status, "too_old");
        assert!(old.message.as_ref().unwrap().contains("1.40"), "{old:?}");
        if d.selected.is_none() {
            let st = d.status_json();
            assert_eq!(st["code"], "RUNTIME_API_TOO_OLD", "{st}");
            assert!(st["message"].as_str().unwrap().contains("Old Engine"));
        }
        assert!(api_supported("1.41") && api_supported("1.56") && api_supported("2.0"));
        assert!(!api_supported("1.40") && !api_supported("") && !api_supported("x"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_chosen_runtime_is_used_alone() {
        let dir = TempDir::short("rt-ch");
        let (s, desktop, podman) = machine(&dir);
        let _fake = FakeDocker::start(&podman, "Podman Engine");
        let stale = Endpoint::Unix(desktop).url();

        // Chosen but not answering: no fallback to Podman, which is still listed.
        let d = detect(&s, Some(&stale)).await;
        assert!(d.selected.is_none());
        assert_eq!(d.reports[0].candidate.url, stale);
        assert_eq!(d.reports[0].candidate.source, "selected");
        assert_eq!(
            report(&d, &Endpoint::Unix(podman.clone()).url()).status,
            "available"
        );
        assert_eq!(d.status_json()["state"], "unavailable");
        assert!(
            d.status_json()["message"]
                .as_str()
                .unwrap()
                .contains("chosen in Settings")
        );

        let other = dir.path().join("o.sock");
        let _other = FakeDocker::start(&other, "Other Engine");
        let d = detect(&s, Some(&Endpoint::Unix(other).url())).await;
        assert_eq!(d.status_json()["product"], "Other Engine");
        assert_eq!(d.status_json()["source"], "selected");
    }
}

/// Podman 6 on a Podman machine (macOS, 2026-12-03) names its OS, not itself, as the platform.
#[test]
fn the_product_is_named_by_platform_or_podman_component() {
    let podman6 = ["Podman Engine", "Conmon", "OCI Runtime (crun)"];
    assert_eq!(
        product_name(Some("linux/arm64/fedora-45"), &podman6),
        "Podman Engine"
    );
    assert_eq!(product_name(Some(""), &podman6), "Podman Engine");
    assert_eq!(
        product_name(
            Some("Docker Desktop 4.93.0 (240920)"),
            &["Engine", "containerd"]
        ),
        "Docker Desktop 4.93.0 (240920)"
    );
    assert_eq!(product_name(None, &["Engine"]), "Engine");
    assert_eq!(product_name(None, &[]), "Docker-compatible runtime");
    // What the build CLI and setup guide go by.
    assert_eq!(
        check::CliKind::for_product(&product_name(Some("linux/arm64/fedora-45"), &podman6)),
        check::CliKind::Podman
    );
}

#[test]
fn nothing_answering_is_runtime_not_found() {
    let none = Detected {
        reports: vec![],
        selected: None,
        chosen: None,
    };
    assert_eq!(
        none.status_json(),
        json!({"state":"unavailable","code":"RUNTIME_NOT_FOUND",
               "message":"no container runtime is running"})
    );
    let state = RuntimeState::with_search(Search::system);
    assert_eq!(state.json(), json!({"state": "checking"}));
    assert!(state.docker().is_none());
    state.set(none);
    assert_eq!(state.json()["code"], "RUNTIME_NOT_FOUND");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_choice_is_stored_as_a_global_setting() {
    let dir = TempDir::new("rt-set");
    let db = Database::open(dir.path()).unwrap();
    assert_eq!(chosen(&db).await.unwrap(), None);
    set_chosen(&db, Some("unix:///a.sock".into()))
        .await
        .unwrap();
    set_chosen(&db, Some("unix:///b.sock".into()))
        .await
        .unwrap();
    assert_eq!(
        chosen(&db).await.unwrap().as_deref(),
        Some("unix:///b.sock")
    );
    set_chosen(&db, None).await.unwrap();
    assert_eq!(chosen(&db).await.unwrap(), None);
}

/// Detection on this machine, printed: `cargo test -p veltrix-core real_machine -- --ignored
/// --nocapture` (a manual check against installed runtimes).
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn real_machine() {
    let d = detect(&Search::system(), None).await;
    println!("{:#}", d.detect_json());
    if let Some((_, docker)) = &d.selected {
        // A versioned request at the agreed API version.
        let v = docker.version().await.unwrap();
        println!(
            "versioned /version ok: API {}",
            v.api_version.unwrap_or_default()
        );
    }
}
