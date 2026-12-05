use std::sync::Mutex;

use super::*;
use crate::cancel::CancelToken;
use crate::runtime::check::{
    DNS_ATTEMPTS, PROBE_IMAGE, nslookup_answered, nslookup_replied, probe_image,
};
use crate::runtime::container::{
    Exit, Host, Labels, Network, Spec, create_run_networks, remove_labelled, run,
};
use crate::runtime::image::{ensure, platform};
use crate::test_support::{TempDir, test_runtime};

fn report(isolation: &str, containment: Option<&str>) -> Value {
    let mut caps = vec![json!({ "id": "dns_isolation", "status": isolation })];
    if let Some(c) = containment {
        caps.push(json!({ "id": "dns_containment", "status": c }));
    }
    json!({ "capabilities": caps })
}

#[test]
fn verdicts_come_from_the_cached_report() {
    assert_eq!(verdict(&report("passed", Some("info"))), Verdict::Isolated);
    assert_eq!(
        verdict(&report("failed", Some("passed"))),
        Verdict::Containable
    );
    assert_eq!(verdict(&report("failed", Some("failed"))), Verdict::Blocked);
    assert_eq!(
        verdict(&report("failed", Some("not_run"))),
        Verdict::Blocked
    );
    assert_eq!(
        verdict(&report("failed", None)),
        Verdict::Blocked,
        "a report from before E08-09"
    );
    assert_eq!(verdict(&report("not_run", None)), Verdict::Blocked);
    assert_eq!(verdict(&json!({})), Verdict::Blocked);
}

#[test]
fn the_resolver_is_pinned_and_configured_to_refuse() {
    let image = coredns_image();
    assert_eq!(image.reference(), COREDNS_IMAGE);
    assert_eq!(image.platforms.len(), 2);
    assert!(COREFILE.contains("rcode REFUSED"));
    let tar = corefile_tar().unwrap();
    let mut a = tar::Archive::new(&tar[..]);
    let mut e = a.entries().unwrap().next().unwrap().unwrap();
    assert_eq!(e.path().unwrap().to_string_lossy(), "Corefile");
    let mut s = String::new();
    std::io::Read::read_to_string(&mut e, &mut s).unwrap();
    assert_eq!(s, COREFILE);
}

#[cfg(unix)]
#[tokio::test]
async fn unknown_or_failed_containment_blocks_test_steps() {
    // Never contacted: these verdicts don't need the runtime.
    let dir = TempDir::short("dns-verdict");
    let socket = dir.path().join("d.sock");
    crate::test_support::stale_socket(&socket);
    let docker =
        Docker::connect_with_unix(&socket.to_string_lossy(), 5, bollard::API_DEFAULT_VERSION)
            .unwrap();
    let e = contain(&docker, None, "n", HashMap::new())
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "RUNTIME_DNS_LEAK");
    let blocked = report("failed", Some("failed"));
    let e = contain(&docker, Some(&blocked), "n", HashMap::new())
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "RUNTIME_DNS_LEAK");
    let fine = report("passed", Some("info"));
    assert_eq!(
        contain(&docker, Some(&fine), "n", HashMap::new())
            .await
            .unwrap(),
        None
    );
}

/// Runs `cmd` in busybox on `network` (with `dns`); exit code and output.
async fn probe(
    docker: &Docker,
    host: &Host,
    worktrees: &std::path::Path,
    l: &Labels,
    network: &str,
    dns: Option<String>,
    cmd: &[&str],
) -> (i64, String) {
    let spec = Spec {
        image: PROBE_IMAGE.into(),
        cmd: cmd.iter().map(|c| (*c).to_owned()).collect(),
        env: vec![],
        workdir: None,
        mounts: vec![],
        network: Network::Internal(network.to_owned()),
        extra_caps: vec![],
        memory: None,
        nano_cpus: None,
        labels: l.clone(),
        dns,
    };
    let out = Mutex::new(String::new());
    let collect = |_: bool, line: &str| {
        let mut o = out.lock().unwrap();
        o.push_str(line);
        o.push('\n');
    };
    let name = format!(
        "veltrix-test-dns-{}",
        crate::ipc::secret::uuid_v7().unwrap()
    );
    let exit = run(
        docker,
        &spec,
        host,
        worktrees,
        &name,
        &CancelToken::new(),
        &collect,
    )
    .await
    .unwrap();
    let Exit::Code(code) = exit else {
        panic!("{exit:?}")
    };
    (code, out.into_inner().unwrap())
}

/// Against a real runtime (CI also runs it on Podman 4.9, which leaks): the refusing resolver
/// answers REFUSED for outside names; with it as `--dns`, an internal network's containers
/// resolve no outside names but still find each other by name; whether the runtime leaks
/// without it is printed (and asserted under `VELTRIX_TEST_EXPECT_LEAK=1`).
#[tokio::test(flavor = "multi_thread")]
async fn a_real_refusing_resolver_contains_dns() {
    let detected = test_runtime().await;
    let Some((i, docker)) = detected.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return;
    };
    let info = detected.reports[i].info.clone().unwrap();
    if info.os != "linux" {
        eprintln!("{} runs {} containers: skipped", info.product, info.os);
        return;
    }
    eprintln!("runtime: {} {}", info.product, info.version);
    let host = Host::of(&docker, &info.product).await.unwrap();
    let platform = platform(&info.os, &info.arch);
    let token = CancelToken::new();
    ensure(&docker, &probe_image(), &platform, &token, &|_| {})
        .await
        .unwrap();
    ensure(&docker, &coredns_image(), &platform, &token, &|_| {})
        .await
        .unwrap();
    let dir = TempDir::new("dns-real");
    let worktrees = dir.path().join("worktrees");
    std::fs::create_dir_all(&worktrees).unwrap();
    let id = crate::ipc::secret::uuid_v7_bytes().unwrap();
    let l = Labels {
        install: "test-install".into(),
        job: id,
        run: Some(id),
        project: None,
    };
    let nets = create_run_networks(&docker, &l).await.unwrap();
    let net = nets.internal.clone();

    // Asked again while no DNS server replies, as the capability check does: Podman starts a
    // network's aardvark-dns with its first container, and an early lookup is refused
    // (`write to '10.89.1.1': Connection refused`) before it listens.
    let mut attempt = 1;
    let (code, out) = loop {
        let (code, out) = probe(
            &docker,
            &host,
            &worktrees,
            &l,
            &net,
            None,
            &["nslookup", "example.com"],
        )
        .await;
        if nslookup_replied(code, &out) || attempt >= DNS_ATTEMPTS {
            break (code, out);
        }
        eprintln!("no DNS server replied yet (attempt {attempt}):\n{out}");
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        attempt += 1;
    };
    let leaks = nslookup_answered(code, &out);
    eprintln!("without the resolver: leaks = {leaks}\n{out}");
    if std::env::var("VELTRIX_TEST_EXPECT_LEAK").as_deref() == Ok("1") {
        assert!(leaks, "this runtime was expected to leak:\n{out}");
    }

    let resolver = start_resolver(&docker, &net, &format!("{net}-dns"), l.map())
        .await
        .unwrap();
    // Asked directly, it refuses.
    let (code, out) = probe(
        &docker,
        &host,
        &worktrees,
        &l,
        &net,
        None,
        &["nslookup", "example.com", &resolver.ip],
    )
    .await;
    assert!(!nslookup_answered(code, &out), "{out}");
    assert!(out.contains("REFUSED"), "{out}");
    // As the containers' resolver: no outside names, container names still work.
    let (code, out) = probe(
        &docker,
        &host,
        &worktrees,
        &l,
        &net,
        Some(resolver.ip.clone()),
        &["nslookup", "example.com"],
    )
    .await;
    assert!(!nslookup_answered(code, &out), "contained:\n{out}");
    let (code, out) = probe(
        &docker,
        &host,
        &worktrees,
        &l,
        &net,
        Some(resolver.ip.clone()),
        // Through the C resolver (as services connect), not busybox `nslookup`, which tries a
        // search domain first and stops at the SERVFAIL Docker makes of REFUSED (Ubuntu CI).
        &[
            "sh",
            "-c",
            &format!(
                "wget -T 2 -q -O /dev/null http://{}:8080/ 2>&1; true",
                resolver.container
            ),
        ],
    )
    .await;
    eprintln!("service name through the resolver: exit {code}\n{out}");
    assert!(
        out.contains(&resolver.ip),
        "container names still resolve:\n{out}"
    );

    // `contain` from a report that says it leaks and the fallback works.
    let containable = report("failed", Some("passed"));
    let other = contain(&docker, Some(&containable), &nets.egress, l.map())
        .await
        .unwrap()
        .unwrap();
    assert!(!other.ip.is_empty());

    stop_resolver(&docker, &resolver).await;
    stop_resolver(&docker, &other).await;
    remove_labelled(&docker, "test-install", id).await;
}
