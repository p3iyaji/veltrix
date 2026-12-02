//! Test helpers.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// A uniquely named directory under the system temp directory, removed on drop.
#[derive(Debug)]
pub struct TempDir(PathBuf);

impl TempDir {
    /// Creates `<tmp>/veltrix-test-<pid>-<n>-<label>`.
    pub fn new(label: &str) -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p =
            std::env::temp_dir().join(format!("veltrix-test-{}-{n}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap_or_else(|e| panic!("create {}: {e}", p.display()));
        Self(p)
    }

    /// Like [`TempDir::new`], under `/tmp` with a short name: Unix socket paths must fit in
    /// about 100 bytes, and macOS's own temp folder is long.
    #[cfg(unix)]
    pub fn short(label: &str) -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p = PathBuf::from(format!("/tmp/vx{}-{n}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap_or_else(|e| panic!("create {}: {e}", p.display()));
        Self(p)
    }

    /// The directory.
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A fake Docker Engine API on a Unix socket: answers `/_ping` and `/version` (as `product`)
/// until dropped (E08-01).
#[cfg(unix)]
pub struct FakeDocker {
    task: tokio::task::JoinHandle<()>,
}

#[cfg(unix)]
impl FakeDocker {
    pub fn start(socket: &Path, product: &'static str) -> Self {
        Self::start_with_api(socket, product, "1.47")
    }

    /// Like [`FakeDocker::start`], reporting API version `api`.
    pub fn start_with_api(socket: &Path, product: &'static str, api: &'static str) -> Self {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        if let Some(dir) = socket.parent() {
            std::fs::create_dir_all(dir).unwrap();
        }
        let listener = tokio::net::UnixListener::bind(socket)
            .unwrap_or_else(|e| panic!("bind {}: {e}", socket.display()));
        let task = tokio::spawn(async move {
            while let Ok((mut conn, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 4096];
                    loop {
                        // One request: headers only (GETs have no body).
                        let end = loop {
                            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                break i + 4;
                            }
                            match conn.read(&mut chunk).await {
                                Ok(0) | Err(_) => return,
                                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                            }
                        };
                        let head = String::from_utf8_lossy(&buf[..end]).into_owned();
                        buf.drain(..end);
                        let path = head.split_whitespace().nth(1).unwrap_or_default();
                        let (ctype, body) = if path.ends_with("/_ping") {
                            ("text/plain", "OK".to_owned())
                        } else if path.ends_with("/version") {
                            (
                                "application/json",
                                format!(
                                    r#"{{"Platform":{{"Name":"{product}"}},"Version":"27.0.0","ApiVersion":"{api}","MinAPIVersion":"1.24","Os":"linux","Arch":"arm64","Components":[{{"Name":"Engine","Version":"27.0.0"}}]}}"#
                                ),
                            )
                        } else {
                            ("application/json", r#"{"message":"not here"}"#.to_owned())
                        };
                        let status = if body.contains("not here") {
                            "404 Not Found"
                        } else {
                            "200 OK"
                        };
                        let reply = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nApi-Version: {api}\r\n\r\n{body}",
                            body.len()
                        );
                        if conn.write_all(reply.as_bytes()).await.is_err() {
                            return;
                        }
                    }
                });
            }
        });
        Self { task }
    }
}

#[cfg(unix)]
impl Drop for FakeDocker {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// A socket file nothing listens on, as a stopped runtime leaves behind.
#[cfg(unix)]
pub fn stale_socket(socket: &Path) {
    if let Some(dir) = socket.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    drop(std::os::unix::net::UnixListener::bind(socket).unwrap());
}

/// The container runtime for real-runtime tests: the one in `VELTRIX_TEST_RUNTIME` (an
/// endpoint such as `unix:///run/user/1001/podman/podman.sock`; CI's Podman step), else what
/// detection finds.
pub async fn test_runtime() -> crate::runtime::Detected {
    let chosen = std::env::var("VELTRIX_TEST_RUNTIME")
        .ok()
        .filter(|v| !v.is_empty());
    crate::runtime::detect(&crate::runtime::Search::system(), chosen.as_deref()).await
}
