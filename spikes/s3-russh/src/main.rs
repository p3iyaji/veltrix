//! Spike S3: russh interoperability with server OpenSSH versions (throwaway code).
//!
//! Usage:
//!   spike-s3-russh probe <name> <host:port> <keydir> <bigfile> <bigfile-sha256>
//!   spike-s3-russh jump  <name> <bastion host:port> <target-host> <target-port> <keydir>
//!
//! Prints one `RESULT <server> <test> <PASS|FAIL|INFO> <detail>` line per check.

use std::borrow::Cow;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use russh::keys::{Algorithm, EcdsaCurve, HashAlg, PrivateKey, PrivateKeyWithHashAlg};
use russh::keys::{PublicKeyOrCertificate, decode_secret_key};
use russh::{ChannelMsg, Preferred, client};

/// Host-key and user-key algorithms VELTRIX accepts (Engine Spec §10.3):
/// Ed25519, ECDSA P-256, RSA with SHA-2. No `ssh-rsa` (SHA-1), no DSA.
fn veltrix_algorithms() -> Vec<Algorithm> {
    vec![
        Algorithm::Ed25519,
        Algorithm::Ecdsa { curve: EcdsaCurve::NistP256 },
        Algorithm::Rsa { hash: Some(HashAlg::Sha512) },
        Algorithm::Rsa { hash: Some(HashAlg::Sha256) },
    ]
}

#[derive(Default)]
struct Seen {
    host_key: Option<(String, String)>, // (algorithm, SHA256 fingerprint)
    names: Option<String>,
}

struct Probe {
    seen: Arc<Mutex<Seen>>,
}

impl client::Handler for Probe {
    type Error = russh::Error;

    // The real engine compares against the pinned key here (SSH_HOSTKEY_UNKNOWN / _CHANGED).
    // The spike records it; fingerprints are compared against ssh-keygen by the runner script.
    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        if let PublicKeyOrCertificate::PublicKey { key, .. } = key {
            self.seen.lock().unwrap().host_key =
                Some((key.algorithm().to_string(), key.fingerprint(HashAlg::Sha256).to_string()));
            Ok(true)
        } else {
            Ok(false) // certificates are out of MVP scope
        }
    }

    async fn kex_done(
        &mut self,
        _shared_secret: Option<&[u8]>,
        names: &russh::Names,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        self.seen.lock().unwrap().names = Some(format!(
            "kex={:?} hostkey={} cipher={:?} mac={:?} strict_kex={}",
            names.kex,
            names.key,
            names.cipher,
            names.client_mac,
            names.strict_kex()
        ));
        Ok(())
    }
}

fn config(keys: Vec<Algorithm>, window: Option<u32>) -> Arc<client::Config> {
    let mut c = client::Config {
        inactivity_timeout: Some(Duration::from_secs(120)),
        keepalive_interval: Some(Duration::from_secs(30)),
        preferred: Preferred { key: Cow::Owned(keys), ..Preferred::DEFAULT },
        ..Default::default()
    };
    if let Some(w) = window {
        c.window_size = w;
    }
    Arc::new(c)
}

/// Keys are decoded from memory, as the engine will do with keys from the vault.
fn load_key(keydir: &str, name: &str) -> Result<PrivateKey> {
    let pem = std::fs::read_to_string(format!("{keydir}/{name}"))?;
    Ok(decode_secret_key(&pem, None)?)
}

async fn connect(
    addr: &str,
    keys: Vec<Algorithm>,
    window: Option<u32>,
) -> Result<(client::Handle<Probe>, Arc<Mutex<Seen>>)> {
    let seen = Arc::new(Mutex::new(Seen::default()));
    let h = client::connect(config(keys, window), addr, Probe { seen: seen.clone() }).await?;
    Ok((h, seen))
}

async fn auth(h: &mut client::Handle<Probe>, key: PrivateKey) -> Result<bool> {
    let hash = h.best_supported_rsa_hash().await?.flatten();
    let res = h
        .authenticate_publickey("deploy", PrivateKeyWithHashAlg::new(Arc::new(key), hash))
        .await?;
    Ok(res.success())
}

/// POSIX single-quote escaping: each argv element becomes one shell word (Engine Spec §10.3).
fn quote(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', "'\\''"))
}

fn argv(args: &[&str]) -> String {
    args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ")
}

struct Output {
    code: Option<u32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// Runs a command; streams `stdin` from an async reader, then sends EOF.
async fn exec<R>(h: &client::Handle<Probe>, cmd: &str, stdin: Option<R>) -> Result<Output>
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    let ch = h.channel_open_session().await?;
    ch.exec(true, cmd).await?;
    let (mut rd, wr) = ch.split();
    let reader = tokio::spawn(async move {
        let mut out = Output { code: None, stdout: vec![], stderr: vec![] };
        while let Some(msg) = rd.wait().await {
            match msg {
                ChannelMsg::Data { data } => out.stdout.extend_from_slice(&data),
                ChannelMsg::ExtendedData { data, ext: 1 } => out.stderr.extend_from_slice(&data),
                ChannelMsg::ExitStatus { exit_status } => out.code = Some(exit_status),
                _ => {}
            }
        }
        out
    });
    if let Some(input) = stdin {
        wr.data(input).await?;
    }
    wr.eof().await?;
    Ok(reader.await?)
}

async fn run(h: &client::Handle<Probe>, cmd: &str) -> Result<Output> {
    exec::<&[u8]>(h, cmd, None).await
}

fn s(b: &[u8]) -> String {
    String::from_utf8_lossy(b).trim().replace('\n', "\\n")
}

fn report(server: &str, test: &str, ok: Option<bool>, detail: impl AsRef<str>) {
    let st = match ok {
        Some(true) => "PASS",
        Some(false) => "FAIL",
        None => "INFO",
    };
    println!("RESULT {server} {test} {st} {}", detail.as_ref());
}

async fn probe(server: &str, addr: &str, keydir: &str, big: &str, big_sha: &str) -> Result<()> {
    // 1. Each host-key algorithm on its own, plus legacy ssh-rsa (expected refused on new servers).
    let host_algs = [
        ("hostkey-ed25519", Algorithm::Ed25519),
        ("hostkey-ecdsa-p256", Algorithm::Ecdsa { curve: EcdsaCurve::NistP256 }),
        ("hostkey-rsa-sha2-512", Algorithm::Rsa { hash: Some(HashAlg::Sha512) }),
        ("hostkey-rsa-sha2-256", Algorithm::Rsa { hash: Some(HashAlg::Sha256) }),
        ("hostkey-ssh-rsa-sha1(info)", Algorithm::Rsa { hash: None }),
    ];
    for (test, alg) in host_algs {
        match connect(addr, vec![alg], None).await {
            Ok((h, seen)) => {
                let (a, fp) = seen.lock().unwrap().host_key.clone().unwrap_or_default();
                let ok = if test.ends_with("(info)") { None } else { Some(true) };
                report(server, test, ok, format!("accepted alg={a} {fp}"));
                let _ = h.disconnect(russh::Disconnect::ByApplication, "", "en").await;
            }
            Err(e) => {
                let ok = if test.ends_with("(info)") { None } else { Some(false) };
                report(server, test, ok, format!("refused: {e}"));
            }
        }
    }

    // 2. Negotiation with the VELTRIX algorithm list.
    let (mut h, seen) = connect(addr, veltrix_algorithms(), None).await?;
    report(server, "negotiated", None, seen.lock().unwrap().names.clone().unwrap_or_default());

    // 3. User-key authentication, one fresh connection per key.
    for (test, file) in [
        ("userkey-ed25519", "id_ed25519"),
        ("userkey-ecdsa-p256", "id_ecdsa256"),
        ("userkey-rsa-3072", "id_rsa3072"),
        ("userkey-rsa-2048(info)", "id_rsa2048"),
    ] {
        let (mut c, _) = connect(addr, veltrix_algorithms(), None).await?;
        let ok = auth(&mut c, load_key(keydir, file)?).await;
        let info = test.ends_with("(info)");
        match ok {
            Ok(true) => report(server, test, if info { None } else { Some(true) }, "authenticated"),
            Ok(false) => report(server, test, if info { None } else { Some(false) }, "rejected by server"),
            Err(e) => report(server, test, if info { None } else { Some(false) }, format!("error: {e}")),
        }
        let _ = c.disconnect(russh::Disconnect::ByApplication, "", "en").await;
    }

    // 4. Exec basics on one authenticated connection.
    if !auth(&mut h, load_key(keydir, "id_ed25519")?).await? {
        bail!("ed25519 auth failed");
    }
    let o = run(&h, &argv(&["id", "-un"])).await?;
    report(server, "exec-stdout", Some(s(&o.stdout) == "deploy" && o.code == Some(0)), s(&o.stdout));
    let o = run(&h, &argv(&["sh", "-c", "echo oops >&2; exit 7"])).await?;
    report(
        server,
        "exec-exit-and-stderr",
        Some(o.code == Some(7) && s(&o.stderr) == "oops"),
        format!("code={:?} stderr={}", o.code, s(&o.stderr)),
    );
    let tricky = "it's a \"test\" $(id) `uname` ; rm -rf / && echo *";
    let o = run(&h, &argv(&["printf", "%s", tricky])).await?;
    report(server, "argv-quoting", Some(o.stdout == tricky.as_bytes()), "hostile argument round-tripped unchanged");

    // 5. sudo: -n without NOPASSWD fails; -n with NOPASSWD works; -S with password works.
    let o = run(&h, &argv(&["sudo", "-n", "true"])).await?;
    report(
        server,
        "sudo-n-needs-password",
        Some(o.code != Some(0)),
        format!("code={:?} stderr={}", o.code, s(&o.stderr)),
    );
    let o = run(&h, &argv(&["sudo", "-n", "/usr/bin/id", "-u"])).await?;
    report(server, "sudo-n-nopasswd", Some(o.code == Some(0) && s(&o.stdout) == "0"), s(&o.stdout));
    let pw: &[u8] = b"spike-sudo-pass\n";
    let o = exec(&h, &argv(&["sudo", "-S", "-p", "", "/usr/bin/whoami"]), Some(pw)).await?;
    report(
        server,
        "sudo-S-password",
        Some(o.code == Some(0) && s(&o.stdout) == "root"),
        format!("stdout={} stderr={}", s(&o.stdout), s(&o.stderr)),
    );

    // 6. Stream the big file into `sha256sum` and compare, default and enlarged windows.
    for (test, window) in [("stream-2GB-default-window", None), ("stream-2GB-16MiB-window", Some(16 << 20))] {
        let (mut c, _) = connect(addr, veltrix_algorithms(), window).await?;
        auth(&mut c, load_key(keydir, "id_ed25519")?).await?;
        let file = tokio::fs::File::open(big).await?;
        let len = file.metadata().await?.len();
        let reader = tokio::io::BufReader::with_capacity(1 << 20, file);
        let t = Instant::now();
        let o = exec(&c, &argv(&["sha256sum"]), Some(reader)).await?;
        let secs = t.elapsed().as_secs_f64();
        let got = s(&o.stdout).split_whitespace().next().unwrap_or("").to_string();
        report(
            server,
            test,
            Some(got == big_sha && o.code == Some(0)),
            format!("{:.0} MB/s ({:.1} s, {} bytes) hash_match={}", len as f64 / secs / 1e6, secs, len, got == big_sha),
        );
        let _ = c.disconnect(russh::Disconnect::ByApplication, "", "en").await;
    }

    let _ = h.disconnect(russh::Disconnect::ByApplication, "", "en").await;
    Ok(())
}

/// One-hop ProxyJump through a `direct-tcpip` channel (Engine Spec §10.3).
async fn jump(server: &str, bastion: &str, target: &str, port: u32, keydir: &str) -> Result<()> {
    let (mut b, _) = connect(bastion, veltrix_algorithms(), None).await?;
    if !auth(&mut b, load_key(keydir, "id_ed25519")?).await? {
        bail!("bastion auth failed");
    }
    let ch = b.channel_open_direct_tcpip(target, port, "127.0.0.1", 0).await?;
    let seen = Arc::new(Mutex::new(Seen::default()));
    let mut h =
        client::connect_stream(config(veltrix_algorithms(), None), ch.into_stream(), Probe { seen: seen.clone() })
            .await?;
    let fp = seen.lock().unwrap().host_key.clone().unwrap_or_default();
    if !auth(&mut h, load_key(keydir, "id_ed25519")?).await? {
        bail!("target auth through bastion failed");
    }
    let o = run(&h, &argv(&["cat", "/etc/hostname"])).await?;
    report(
        server,
        "proxyjump-direct-tcpip",
        Some(o.code == Some(0)),
        format!("target hostname={} hostkey={} {}", s(&o.stdout), fp.0, fp.1),
    );
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let r = match a.get(1).map(String::as_str) {
        Some("probe") if a.len() == 7 => probe(&a[2], &a[3], &a[4], &a[5], &a[6]).await,
        Some("jump") if a.len() == 7 => {
            let port = a[5].parse().context("target port")?;
            jump(&a[2], &a[3], &a[4], port, &a[6]).await
        }
        _ => Err(anyhow!("usage: see the comment at the top of main.rs")),
    };
    if let Err(e) = &r {
        println!("RESULT {} harness FAIL {e:#}", a.get(2).map(String::as_str).unwrap_or("?"));
    }
    r
}
