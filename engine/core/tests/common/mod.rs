//! Helpers shared by the engine's integration tests.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub const ENGINE: &str = env!("CARGO_BIN_EXE_veltrix-engine");

/// How long tests wait for an engine to start, stop or write something. Generous: GitHub's
/// Windows runners, starting several freshly built engines at once (each scanned before it
/// runs), have taken more than 10 s (#88, #92, #98). A healthy engine answers in well under a
/// second, so the wait only matters when something is slow.
#[allow(dead_code)]
pub const PATIENCE: Duration = Duration::from_secs(60);

pub struct Home(pub PathBuf);

impl Home {
    pub fn new(label: &str) -> Self {
        // On Unix, /tmp keeps the socket path under macOS's 103-byte limit; the per-user temp
        // directory (/var/folders/…) plus "Library/Application Support/…" would exceed it.
        let base = if cfg!(unix) {
            PathBuf::from("/tmp")
        } else {
            std::env::temp_dir()
        };
        let p = base.join(format!("vx-it-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }

    /// `<data>` and `<run>` for this fake home, matching Engine Spec §3.2.
    pub fn data(&self) -> PathBuf {
        if cfg!(target_os = "macos") {
            self.0.join("Library/Application Support/dev.veltrix")
        } else if cfg!(windows) {
            self.0.join("Veltrix")
        } else {
            self.0.join("data/veltrix")
        }
    }

    /// The engine log directory for this fake home (§3.2).
    pub fn logs(&self) -> PathBuf {
        if cfg!(target_os = "macos") {
            self.0.join("Library/Logs/Veltrix")
        } else if cfg!(windows) {
            self.data().join("logs")
        } else {
            self.0.join("state/veltrix/logs")
        }
    }

    pub fn run(&self) -> PathBuf {
        self.data().join("run")
    }

    /// The whole environment an engine in this home runs with.
    pub fn env(&self) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
        let mut env: Vec<(std::ffi::OsString, std::ffi::OsString)> = Vec::new();
        // Keep the vault key in a file in the test home, not the user's keychain (E05-04).
        env.push(("VELTRIX_TEST_KEYSTORE".into(), "file".into()));
        // No automatic runtime check (E08-02): it would pull images and run containers in the
        // background of every test that starts an engine.
        env.push(("VELTRIX_TEST_NO_RUNTIME_CHECK".into(), "1".into()));
        // Windows CI runs elevated; debug engines accept this there (E03-06).
        if let Some(v) = std::env::var_os("VELTRIX_ALLOW_ELEVATED") {
            env.push(("VELTRIX_ALLOW_ELEVATED".into(), v));
        }
        if cfg!(windows) {
            // Windows needs these to start a process at all.
            for k in ["SystemRoot", "SYSTEMROOT", "windir", "PATH"] {
                if let Some(v) = std::env::var_os(k) {
                    env.push((k.into(), v));
                }
            }
            env.push(("LOCALAPPDATA".into(), self.0.clone().into()));
        } else {
            env.push(("HOME".into(), self.0.clone().into()));
            env.push(("XDG_DATA_HOME".into(), self.0.join("data").into()));
            env.push(("XDG_STATE_HOME".into(), self.0.join("state").into()));
            // No XDG_RUNTIME_DIR: <run> falls back to <data>/run.
        }
        env
    }

    pub fn command(&self) -> Command {
        let mut c = Command::new(ENGINE);
        c.arg("serve")
            .env_clear()
            .envs(self.env())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        c
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct Engine(pub Child);

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn wait_for_info(path: &Path, pid: u32) -> String {
    let started = Instant::now();
    let deadline = started + PATIENCE;
    loop {
        if let Ok(text) = std::fs::read_to_string(path)
            && text.contains(&format!("\"pid\": {pid},"))
        {
            return text;
        }
        assert!(
            Instant::now() < deadline,
            "engine.json for PID {pid} did not appear within {:?}",
            started.elapsed()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub fn wait_exit(mut child: Child) -> (i32, String) {
    let deadline = Instant::now() + PATIENCE;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            let mut err = String::new();
            use std::io::Read;
            child
                .stderr
                .take()
                .unwrap()
                .read_to_string(&mut err)
                .unwrap();
            return (status.code().unwrap_or(-1), err);
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("second engine did not exit");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub fn endpoint_of(info: &str) -> String {
    let v: serde_json::Value = serde_json::from_str(info).unwrap();
    v["endpoint"]
        .as_str()
        .expect("endpoint in engine.json")
        .to_owned()
}

#[cfg(unix)]
pub async fn connect(endpoint: &str) -> tokio::net::UnixStream {
    tokio::net::UnixStream::connect(endpoint).await.unwrap()
}

#[cfg(windows)]
pub async fn connect(endpoint: &str) -> tokio::net::windows::named_pipe::NamedPipeClient {
    // The engine creates the next pipe instance right after each connection; retry briefly.
    for _ in 0..100 {
        match tokio::net::windows::named_pipe::ClientOptions::new().open(endpoint) {
            Ok(c) => return c,
            Err(_) => tokio::time::sleep(Duration::from_millis(20)).await,
        }
    }
    panic!("could not connect to {endpoint}");
}

/// True if the engine closed the connection within `wait`, false if it is still open.
pub async fn closed_within<S: tokio::io::AsyncRead + Unpin>(s: &mut S, wait: Duration) -> bool {
    use tokio::io::AsyncReadExt;
    let mut buf = [0u8; 1];
    match tokio::time::timeout(wait, s.read(&mut buf)).await {
        Err(_) => false,    // timed out: still open
        Ok(Ok(0)) => true,  // EOF
        Ok(Ok(_)) => false, // the placeholder handler never writes
        Ok(Err(_)) => true, // reset or broken pipe
    }
}

/// Starts an engine in `home` and returns it with its endpoint.
pub fn start_engine(home: &Home) -> (Engine, String) {
    let engine = Engine(home.command().spawn().unwrap());
    let info = wait_for_info(&home.run().join("engine.json"), engine.0.id());
    (engine, endpoint_of(&info))
}

/// The session token from `engine.json`.
pub fn token_of(home: &Home) -> String {
    let info = std::fs::read_to_string(home.run().join("engine.json")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&info).unwrap();
    v["token"]
        .as_str()
        .expect("token in engine.json")
        .to_owned()
}

/// One length-prefixed frame.
pub fn frame(payload: &[u8]) -> Vec<u8> {
    let mut v = (payload.len() as u32).to_be_bytes().to_vec();
    v.extend_from_slice(payload);
    v
}

/// Reads one reply frame as JSON.
pub async fn read_reply<S: tokio::io::AsyncRead + Unpin>(s: &mut S) -> serde_json::Value {
    use tokio::io::AsyncReadExt;
    let mut header = [0u8; 4];
    s.read_exact(&mut header).await.unwrap();
    let mut body = vec![0u8; u32::from_be_bytes(header) as usize];
    s.read_exact(&mut body).await.unwrap();
    serde_json::from_slice(&body).unwrap()
}

/// Sends `engine.hello` and returns the reply.
pub async fn hello<S>(s: &mut S, token: &str, client: &str) -> serde_json::Value
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    use tokio::io::AsyncWriteExt;
    let msg = serde_json::json!({"jsonrpc":"2.0","id":0,"method":"engine.hello","params":{
        "token": token, "client": client, "client_version": "test",
        "protocol": {"min": "1.0", "max": "1.0"}}});
    s.write_all(&frame(msg.to_string().as_bytes()))
        .await
        .unwrap();
    read_reply(s).await
}

/// Sends one operation in the `{meta, input}` envelope (a fresh `operation_id` each time)
/// and returns the reply.
pub async fn call<S>(
    s: &mut S,
    id: u64,
    method: &str,
    input: serde_json::Value,
) -> serde_json::Value
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let operation_id = veltrix_core::ipc::secret::uuid_v7().unwrap();
    let params = serde_json::json!({"meta": {"operation_id": operation_id}, "input": input});
    call_raw(s, id, method, params).await
}

/// Sends one request with exactly these `params` and returns the reply.
pub async fn call_raw<S>(
    s: &mut S,
    id: u64,
    method: &str,
    params: serde_json::Value,
) -> serde_json::Value
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    use tokio::io::AsyncWriteExt;
    let msg = serde_json::json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
    s.write_all(&frame(msg.to_string().as_bytes()))
        .await
        .unwrap();
    read_reply(s).await
}

/// Waits up to `secs` for the engine to exit; returns its exit code.
pub fn wait_engine_exit(engine: &mut Engine, secs: u64) -> Option<i32> {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        if let Some(status) = engine.0.try_wait().unwrap() {
            return status.code();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}
