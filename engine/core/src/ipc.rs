//! Local IPC transport (Engine Spec §4.1, §4.2; backlog E04-01).
//!
//! - **Unix:** a stream socket at `<run>/engine.sock`, mode `0600`, inside the `0700` `<run>`.
//! - **Windows:** a byte-mode named pipe `\\.\pipe\veltrix-engine-<hash>`, every instance created
//!   with `PIPE_REJECT_REMOTE_CLIENTS` and a protected DACL for the current user and SYSTEM only;
//!   the first with `FILE_FLAG_FIRST_PIPE_INSTANCE`, so nobody can hold the name before us
//!   without start-up failing loudly.
//!
//! Every accepted connection's peer must run as the engine's own user (UID or SID); anything
//! else is closed before a byte is read. At most [`MAX_CONNECTIONS`] are open at once.
//!
//! Framing and JSON-RPC (E04-02) are in [`frame`], [`jsonrpc`] and [`connection`]; the
//! handshake and token are E04-03.

use std::fmt;
use std::io;
use std::sync::Arc;

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::paths::EnginePaths;

pub mod catalogue;
pub mod connection;
pub mod frame;
pub mod handshake;
pub mod jsonrpc;
/// The operation registry, generated from `schemas/ipc/v1` (Engine Spec §4.12). Don't edit.
#[rustfmt::skip]
pub mod operations;
pub mod secret;
/// Message types generated from `schemas/ipc/v1` by cargo-typify (Engine Spec §4.10). Don't edit:
/// run `pnpm generate:ipc`; CI fails when this file is out of date.
#[rustfmt::skip]
#[allow(
    missing_docs,
    missing_debug_implementations,
    clippy::all,
    clippy::pedantic,
    clippy::unwrap_used,
    clippy::expect_used
)]
pub mod types;

/// Maximum concurrent client connections (§4.1).
pub const MAX_CONNECTIONS: usize = 16;

/// The stream type for one client connection.
#[cfg(unix)]
pub type IpcStream = tokio::net::UnixStream;
/// The stream type for one client connection.
#[cfg(windows)]
pub type IpcStream = tokio::net::windows::named_pipe::NamedPipeServer;

/// Who is on the other end of an accepted connection. The user has already been checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Peer {
    /// Client process ID, when the OS reports it.
    pub pid: Option<u32>,
}

/// An accepted connection. Dropping it closes the connection and frees its slot.
#[derive(Debug)]
pub struct Connection {
    /// The byte stream.
    pub stream: IpcStream,
    /// The verified peer.
    pub peer: Peer,
    _slot: OwnedSemaphorePermit,
}

/// Why an incoming connection was closed without being served.
#[derive(Debug)]
pub enum Rejected {
    /// The peer runs as a different user (UID or SID).
    OtherUser {
        /// Peer process ID, if known.
        pid: Option<u32>,
    },
    /// The peer's identity couldn't be read.
    PeerUnknown(io::Error),
    /// [`MAX_CONNECTIONS`] are already open.
    TooManyConnections,
}

impl fmt::Display for Rejected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OtherUser { pid: Some(pid) } => {
                write!(
                    f,
                    "connection from another user's process (PID {pid}) refused"
                )
            }
            Self::OtherUser { pid: None } => f.write_str("connection from another user refused"),
            Self::PeerUnknown(e) => write!(f, "connection refused: peer identity unknown ({e})"),
            Self::TooManyConnections => write!(
                f,
                "connection refused: {MAX_CONNECTIONS} connections already open"
            ),
        }
    }
}

/// The result of one [`IpcListener::accept`].
#[derive(Debug)]
pub enum Incoming {
    /// A connection from the engine's own user, within the limit.
    Accepted(Connection),
    /// A connection that was closed immediately.
    Rejected(Rejected),
}

/// The engine's listening endpoint.
#[derive(Debug)]
pub struct IpcListener {
    inner: imp::Listener,
    slots: Arc<Semaphore>,
}

impl IpcListener {
    /// Creates the endpoint for `paths` (§4.1). Must be called by the holder of `engine.lock`.
    pub fn bind(paths: &EnginePaths) -> io::Result<Self> {
        Ok(Self {
            inner: imp::Listener::bind(paths)?,
            slots: Arc::new(Semaphore::new(MAX_CONNECTIONS)),
        })
    }

    /// The endpoint as written to `engine.json`: a socket path or a pipe name.
    pub fn endpoint(&self) -> &str {
        self.inner.endpoint()
    }

    /// Waits for the next connection and applies the user check and the connection limit.
    pub async fn accept(&mut self) -> io::Result<Incoming> {
        let (stream, check) = self.inner.accept().await?;
        let peer = match check {
            imp::PeerCheck::SameUser(peer) => peer,
            imp::PeerCheck::OtherUser { pid } => {
                return Ok(Incoming::Rejected(Rejected::OtherUser { pid }));
            }
            imp::PeerCheck::Unknown(e) => return Ok(Incoming::Rejected(Rejected::PeerUnknown(e))),
        };
        match Arc::clone(&self.slots).try_acquire_owned() {
            Ok(slot) => Ok(Incoming::Accepted(Connection {
                stream,
                peer,
                _slot: slot,
            })),
            Err(_) => Ok(Incoming::Rejected(Rejected::TooManyConnections)),
        }
    }
}

/// 64-bit FNV-1a: a small, stable, non-cryptographic hash.
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[cfg(unix)]
mod imp {
    use std::fs;
    use std::io;
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    use std::path::{Path, PathBuf};

    use tokio::net::{UnixListener, UnixStream};

    use super::Peer;
    use crate::paths::EnginePaths;

    /// Socket file name inside `<run>`.
    pub const SOCKET_FILE: &str = "engine.sock";

    /// `sockaddr_un.sun_path` capacity minus the terminating NUL.
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
    const MAX_SOCKET_PATH: usize = 103;
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "freebsd")))]
    const MAX_SOCKET_PATH: usize = 107;

    pub enum PeerCheck {
        SameUser(Peer),
        OtherUser { pid: Option<u32> },
        Unknown(io::Error),
    }

    #[derive(Debug)]
    pub struct Listener {
        listener: UnixListener,
        endpoint: String,
        path: PathBuf,
    }

    impl Listener {
        pub fn bind(paths: &EnginePaths) -> io::Result<Self> {
            let path = paths.run.join(SOCKET_FILE);
            let endpoint = path.to_str().map(str::to_owned).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("socket path {} is not valid UTF-8", path.display()),
                )
            })?;
            if endpoint.len() > MAX_SOCKET_PATH {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "socket path {endpoint} is {} bytes; this system allows at most {MAX_SOCKET_PATH}",
                        endpoint.len()
                    ),
                ));
            }
            remove_stale(&path)?;
            let listener = UnixListener::bind(&path)?;
            // <run> is already 0700, so nobody else could connect in between.
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
            Ok(Self {
                listener,
                endpoint,
                path,
            })
        }

        pub fn endpoint(&self) -> &str {
            &self.endpoint
        }

        pub async fn accept(&mut self) -> io::Result<(UnixStream, PeerCheck)> {
            let (stream, _) = self.listener.accept().await?;
            let check = match stream.peer_cred() {
                Ok(cred) => {
                    let pid = cred.pid().and_then(|p| u32::try_from(p).ok());
                    if cred.uid() == crate::secure_fs::euid() {
                        PeerCheck::SameUser(Peer { pid })
                    } else {
                        PeerCheck::OtherUser { pid }
                    }
                }
                Err(e) => PeerCheck::Unknown(e),
            };
            Ok((stream, check))
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }

    /// The caller holds `engine.lock`, so a socket left in `<run>` belongs to an engine that
    /// ended without cleaning up. Anything else at that name is refused rather than deleted.
    fn remove_stale(path: &Path) -> io::Result<()> {
        match fs::symlink_metadata(path) {
            Ok(m) if m.file_type().is_socket() => fs::remove_file(path),
            Ok(_) => Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{} exists and is not a socket", path.display()),
            )),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::io;
    use std::os::windows::io::AsRawHandle;

    use tokio::net::windows::named_pipe::{NamedPipeServer, PipeMode, ServerOptions};
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::System::Pipes::GetNamedPipeClientProcessId;

    use super::Peer;
    use crate::paths::EnginePaths;
    use crate::win_security::{
        SecurityDescriptor, current_user_sid, pipe_security_descriptor, process_user_sid,
    };

    pub enum PeerCheck {
        SameUser(Peer),
        OtherUser { pid: Option<u32> },
        Unknown(io::Error),
    }

    #[derive(Debug)]
    pub struct Listener {
        name: String,
        sid: String,
        sd: SecurityDescriptor,
        /// The instance waiting for the next client.
        next: NamedPipeServer,
    }

    /// `\\.\pipe\veltrix-engine-<hash>`: the hash is [`super::fnv1a_64`] over the user SID, a
    /// NUL, and `<data>`, as 16 hex digits. One user's engines with different data directories
    /// (tests, portable installs) never share a name. The hash isn't a security control: the
    /// first-instance flag and the DACL are.
    pub fn pipe_name(sid: &str, paths: &EnginePaths) -> String {
        let mut input = sid.as_bytes().to_vec();
        input.push(0);
        input.extend_from_slice(paths.data.as_os_str().as_encoded_bytes());
        format!(r"\\.\pipe\veltrix-engine-{:016x}", super::fnv1a_64(&input))
    }

    impl Listener {
        pub fn bind(paths: &EnginePaths) -> io::Result<Self> {
            let sid = current_user_sid()?;
            let name = pipe_name(&sid, paths);
            let sd = pipe_security_descriptor()?;
            let next = create_instance(&name, &sd, true).map_err(|e| {
                if e.raw_os_error() == Some(5) {
                    io::Error::new(
                        io::ErrorKind::AddrInUse,
                        format!("the pipe {name} already exists: another process holds the engine's name"),
                    )
                } else {
                    e
                }
            })?;
            Ok(Self {
                name,
                sid,
                sd,
                next,
            })
        }

        pub fn endpoint(&self) -> &str {
            &self.name
        }

        pub async fn accept(&mut self) -> io::Result<(NamedPipeServer, PeerCheck)> {
            self.next.connect().await?;
            // Create the next instance before handing this one out, so the name is never free.
            let fresh = create_instance(&self.name, &self.sd, false)?;
            let stream = std::mem::replace(&mut self.next, fresh);
            let check = check_peer(&stream, &self.sid);
            Ok((stream, check))
        }
    }

    fn create_instance(
        name: &str,
        sd: &SecurityDescriptor,
        first: bool,
    ) -> io::Result<NamedPipeServer> {
        let mut sa = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.as_ptr(),
            bInheritHandle: 0,
        };
        #[allow(unsafe_code)]
        // SAFETY: `sa` and the descriptor it points to outlive the call, which only reads them.
        unsafe {
            ServerOptions::new()
                .first_pipe_instance(first)
                .reject_remote_clients(true)
                .pipe_mode(PipeMode::Byte)
                .create_with_security_attributes_raw(
                    name,
                    (&mut sa as *mut SECURITY_ATTRIBUTES).cast::<c_void>(),
                )
        }
    }

    fn check_peer(stream: &NamedPipeServer, own_sid: &str) -> PeerCheck {
        let mut pid = 0u32;
        #[allow(unsafe_code)]
        // SAFETY: the handle is a connected pipe server owned by `stream`, alive for the call.
        let ok = unsafe { GetNamedPipeClientProcessId(stream.as_raw_handle(), &mut pid) };
        if ok == 0 {
            return PeerCheck::Unknown(io::Error::last_os_error());
        }
        match process_user_sid(pid) {
            Ok(sid) if sid == own_sid => PeerCheck::SameUser(Peer { pid: Some(pid) }),
            Ok(_) => PeerCheck::OtherUser { pid: Some(pid) },
            Err(e) => PeerCheck::Unknown(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secure_fs;
    use crate::test_support::TempDir;

    fn paths_in(t: &TempDir) -> EnginePaths {
        let run = t.path().join("run");
        secure_fs::ensure_private_dir(&run).unwrap();
        EnginePaths {
            data: t.path().to_path_buf(),
            run,
            logs: t.path().join("logs"),
            run_in_xdg_runtime_dir: false,
        }
    }

    #[cfg(unix)]
    async fn connect(endpoint: &str) -> io::Result<IpcStream> {
        tokio::net::UnixStream::connect(endpoint).await
    }

    #[cfg(windows)]
    async fn connect(
        endpoint: &str,
    ) -> io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
        tokio::net::windows::named_pipe::ClientOptions::new().open(endpoint)
    }

    #[test]
    fn fnv1a_reference_values() {
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[tokio::test]
    async fn accepts_own_user_and_limits_connections() {
        let t = TempDir::new("ipc");
        let paths = paths_in(&t);
        let mut listener = IpcListener::bind(&paths).unwrap();
        let endpoint = listener.endpoint().to_owned();

        let mut clients = Vec::new();
        let mut held = Vec::new();
        for _ in 0..MAX_CONNECTIONS {
            clients.push(connect(&endpoint).await.unwrap());
            match listener.accept().await.unwrap() {
                Incoming::Accepted(c) => {
                    assert_eq!(c.peer.pid.unwrap_or(std::process::id()), std::process::id());
                    held.push(c);
                }
                Incoming::Rejected(r) => panic!("own connection rejected: {r}"),
            }
        }
        clients.push(connect(&endpoint).await.unwrap());
        assert!(matches!(
            listener.accept().await.unwrap(),
            Incoming::Rejected(Rejected::TooManyConnections)
        ));

        // Closing one frees its slot.
        held.pop();
        clients.push(connect(&endpoint).await.unwrap());
        assert!(matches!(
            listener.accept().await.unwrap(),
            Incoming::Accepted(_)
        ));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn unix_socket_is_owner_only_and_stale_socket_replaced() {
        use std::os::unix::fs::PermissionsExt;
        let t = TempDir::new("sock");
        let paths = paths_in(&t);
        let first = IpcListener::bind(&paths).unwrap();
        let sock = paths.run.join("engine.sock");
        let mode = std::fs::metadata(&sock).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        // Simulate a crash: the socket file stays behind.
        std::mem::forget(first);
        assert!(sock.exists());
        let second = IpcListener::bind(&paths).unwrap();
        drop(second);
        assert!(
            !sock.exists(),
            "socket removed when the listener is dropped"
        );

        // A non-socket at the name is not deleted.
        std::fs::write(&sock, b"x").unwrap();
        assert!(IpcListener::bind(&paths).is_err());
        assert_eq!(std::fs::read(&sock).unwrap(), b"x");
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn windows_pipe_name_is_held_exclusively() {
        let t = TempDir::new("pipe");
        let paths = paths_in(&t);
        let listener = IpcListener::bind(&paths).unwrap();
        assert!(listener.endpoint().starts_with(r"\\.\pipe\veltrix-engine-"));
        assert_eq!(
            listener.endpoint().len(),
            r"\\.\pipe\veltrix-engine-".len() + 16
        );
        // A second "first instance" of the same name is refused.
        let err = IpcListener::bind(&paths).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AddrInUse, "{err}");
        // Another user connecting or adding an instance (squatting) is tested in CI with a
        // second local account: tools/ci/ipc-other-user.ps1.
    }
}
