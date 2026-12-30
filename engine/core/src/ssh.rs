//! The SSH client (Engine Spec §10.3; E25-01, owner decisions 2026-12-23).
//!
//! - **Library.** `russh` 0.67 with the `ring` backend, built with only the algorithms §10.3
//!   allows (no SHA-1 HMAC, AES-CBC, 3DES, finite-field DH, NIST ECDH, NIST ML-KEM or ML-DSA).
//! - **Algorithms.** The host-key list is set explicitly to Ed25519, ECDSA P-256,
//!   `rsa-sha2-512` and `rsa-sha2-256` ([`preferred`]): russh's default list still has `ssh-rsa`
//!   (SHA-1), which OpenSSH 8.2 accepts (spike S3). Key exchange keeps russh's order: hybrid
//!   post-quantum `mlkem768x25519-sha256` first, then `curve25519-sha256`; strict KEX is on.
//! - **Host keys are checked before authentication.** [`connect`] is given the server's pinned
//!   SHA-256 fingerprints ([`HostKeys`]); a key that isn't pinned closes the connection before
//!   any credential is sent, as `SSH_HOSTKEY_UNKNOWN` (nothing pinned yet: with the key's type
//!   and fingerprint, for the trust dialog of E25-02) or `SSH_HOSTKEY_CHANGED` (another key is
//!   pinned). A key changed during a rekey is refused too (russh's default).
//! - **Keep-alive** every 30 s; three unanswered close the connection.
//! - **Pool.** At most 2 connections per server at a time ([`POOL_MAX`]); an unused one is kept
//!   for reuse and closed after 5 minutes idle. Each new connection is audited (`ssh.connect`)
//!   with the server's ID and the purpose, never its address.
//! - **Exec.** [`Connection::exec`] runs exact argv, each argument quoted with POSIX
//!   single-quote escaping ([`quote`]), optionally writing stdin; it returns the exit status,
//!   stdout and stderr. Typed remote actions build on it (E25-05).

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use russh::client;
use russh::keys::{Algorithm, EcdsaCurve, HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKey};
use russh::{ChannelMsg, Preferred};
use serde_json::json;

use crate::db::Database;
use crate::ipc::jsonrpc::RpcError;

/// Keep-alive interval (§10.3).
pub const KEEPALIVE: Duration = Duration::from_secs(30);
/// Unanswered keep-alives before the connection is closed.
pub const KEEPALIVE_MAX: usize = 3;
/// How long an unused pooled connection is kept.
pub const IDLE_CLOSE: Duration = Duration::from_secs(5 * 60);
/// Connections per server at a time (§6.2).
pub const POOL_MAX: usize = 2;
/// The longest a connection, with its key exchange and authentication, may take.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

/// The host-key algorithms the engine accepts, in order (§10.3).
pub const HOST_KEY_ALGORITHMS: &[Algorithm] = &[
    Algorithm::Ed25519,
    Algorithm::Ecdsa {
        curve: EcdsaCurve::NistP256,
    },
    Algorithm::Rsa {
        hash: Some(HashAlg::Sha512),
    },
    Algorithm::Rsa {
        hash: Some(HashAlg::Sha256),
    },
];

/// russh's defaults with the explicit host-key list.
pub fn preferred() -> Preferred {
    Preferred {
        key: Cow::Borrowed(HOST_KEY_ALGORITHMS),
        ..Preferred::DEFAULT
    }
}

/// The client configuration: [`preferred`] algorithms and keep-alive.
pub fn config() -> Arc<client::Config> {
    let mut c = client::Config::default();
    c.preferred = preferred();
    c.keepalive_interval = Some(KEEPALIVE);
    c.keepalive_max = KEEPALIVE_MAX;
    // The pool closes idle connections; russh doesn't time them out on its own.
    c.inactivity_timeout = None;
    c.nodelay = true;
    Arc::new(c)
}

/// Where to connect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub host: String,
    pub port: u16,
    pub user: String,
}

/// The server's pinned host keys: SHA-256 fingerprints as OpenSSH writes them
/// (`SHA256:…`). Empty when none is pinned yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostKeys(pub Vec<String>);

/// The host key a server presented.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerKey {
    /// `SHA256:…`, as `ssh-keygen -lf` prints it.
    pub fingerprint: String,
    /// For people: "Ed25519", "ECDSA P-256", "RSA 3072".
    pub key_type: String,
    /// The key's algorithm name (`ssh-ed25519`, `ssh-rsa` for any RSA key, §10.3).
    pub algorithm: String,
}

impl ServerKey {
    pub fn of(key: &PublicKey) -> Self {
        let key_type = match key.algorithm() {
            Algorithm::Ed25519 => "Ed25519".to_owned(),
            Algorithm::Ecdsa { curve } => match curve {
                EcdsaCurve::NistP256 => "ECDSA P-256".to_owned(),
                EcdsaCurve::NistP384 => "ECDSA P-384".to_owned(),
                EcdsaCurve::NistP521 => "ECDSA P-521".to_owned(),
            },
            Algorithm::Rsa { .. } => match key.key_data().rsa() {
                Some(rsa) => format!("RSA {}", rsa.key_size()),
                None => "RSA".to_owned(),
            },
            other => other.as_str().to_owned(),
        };
        Self {
            fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
            key_type,
            algorithm: key.algorithm().as_str().to_owned(),
        }
    }

    pub fn json(&self) -> serde_json::Value {
        json!({ "fingerprint": self.fingerprint, "key_type": self.key_type, "algorithm": self.algorithm })
    }
}

/// What was negotiated, for the trust dialog and the log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Negotiated {
    pub kex: String,
    /// The host-key signature algorithm (`rsa-sha2-512` for an RSA key, §10.3).
    pub host_key: String,
    pub cipher: String,
    pub mac: String,
}

/// Why a connection or a command failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SshError {
    /// The server couldn't be reached, or the connection broke.
    Unreachable(String),
    /// The presented key isn't pinned and nothing is pinned yet.
    HostKeyUnknown(ServerKey),
    /// A different key is pinned.
    HostKeyChanged {
        presented: ServerKey,
        pinned: Vec<String>,
    },
    /// The server refused the key.
    AuthFailed,
}

impl std::fmt::Display for SshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreachable(why) => write!(f, "the server can't be reached: {why}"),
            Self::HostKeyUnknown(k) => {
                write!(
                    f,
                    "the server's {} host key {} isn't trusted yet",
                    k.key_type, k.fingerprint
                )
            }
            Self::HostKeyChanged { presented, .. } => write!(
                f,
                "the server presented a different host key ({} {}) from the one trusted",
                presented.key_type, presented.fingerprint
            ),
            Self::AuthFailed => f.write_str("the server refused the key"),
        }
    }
}

impl std::error::Error for SshError {}

impl From<SshError> for RpcError {
    fn from(e: SshError) -> Self {
        let message = e.to_string();
        match e {
            SshError::Unreachable(_) => RpcError::veltrix("SSH_UNREACHABLE", message, json!({})),
            SshError::HostKeyUnknown(k) => {
                RpcError::veltrix("SSH_HOSTKEY_UNKNOWN", message, k.json())
            }
            SshError::HostKeyChanged { presented, pinned } => RpcError::veltrix(
                "SSH_HOSTKEY_CHANGED",
                message,
                json!({ "presented": presented.json(), "pinned": pinned }),
            ),
            SshError::AuthFailed => RpcError::veltrix("SSH_AUTH_FAILED", message, json!({})),
        }
    }
}

/// What the handler saw during the handshake.
#[derive(Debug, Default)]
struct Seen {
    key: Option<ServerKey>,
    /// The presented key in OpenSSH's one-line form, for pinning (E25-02).
    openssh: Option<String>,
    refused: Option<SshError>,
    negotiated: Option<Negotiated>,
}

struct Client {
    /// `None` when probing ([`probe`]): any key completes the key exchange, and nothing is
    /// authenticated.
    pinned: Option<HostKeys>,
    seen: Arc<Mutex<Seen>>,
}

impl client::Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &russh::keys::PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        // No certificates are advertised, so a plain key is all that can come.
        let russh::keys::PublicKeyOrCertificate::PublicKey { key, .. } = key else {
            return Ok(false);
        };
        let presented = ServerKey::of(key);
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        seen.key = Some(presented.clone());
        seen.openssh = key.to_openssh().ok();
        let Some(pinned) = &self.pinned else {
            return Ok(true);
        };
        if pinned.0.contains(&presented.fingerprint) {
            return Ok(true);
        }
        seen.refused = Some(if pinned.0.is_empty() {
            SshError::HostKeyUnknown(presented)
        } else {
            SshError::HostKeyChanged {
                presented,
                pinned: pinned.0.clone(),
            }
        });
        Ok(false)
    }

    async fn kex_done(
        &mut self,
        _: Option<&[u8]>,
        names: &russh::Names,
        _: &mut client::Session,
    ) -> Result<(), Self::Error> {
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        seen.negotiated = Some(Negotiated {
            kex: names.kex.as_ref().to_owned(),
            host_key: names.key.as_str().to_owned(),
            cipher: names.client_cipher.as_ref().to_owned(),
            mac: names.client_mac.as_ref().to_owned(),
        });
        Ok(())
    }
}

/// An authenticated connection.
pub struct Connection {
    handle: client::Handle<Client>,
    pub server_key: ServerKey,
    pub negotiated: Negotiated,
}

impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connection")
            .field("server_key", &self.server_key)
            .field("negotiated", &self.negotiated)
            .finish_non_exhaustive()
    }
}

/// A command's outcome. Success is decided by `status` only (§10.3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExecOutput {
    /// `None` when the server sent no exit status (the command was killed).
    pub status: Option<u32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// `arg` in POSIX single quotes for the server's shell.
pub fn quote(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', r"'\''"))
}

/// `argv` as one command line: each element quoted ([`quote`]).
pub fn command_line(argv: &[&str]) -> String {
    argv.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ")
}

/// How to authenticate.
pub enum Auth {
    /// A private key (from the vault).
    Key(Arc<PrivateKey>),
    /// A password, only to install a key the first time (PRD §18.4; E25-03). Never stored or
    /// logged.
    Password(secrecy::SecretString),
}

impl std::fmt::Debug for Auth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the key or the password.
        f.write_str(match self {
            Self::Key(_) => "Auth::Key",
            Self::Password(_) => "Auth::Password",
        })
    }
}

/// Connects to `target`, checks its host key against `pinned` before authenticating, then
/// authenticates as `target.user` with `key`.
pub async fn connect(
    target: &Target,
    pinned: &HostKeys,
    key: Arc<PrivateKey>,
) -> Result<Connection, SshError> {
    connect_with(target, pinned, Auth::Key(key)).await
}

/// [`connect`] with either a key or a one-time password.
pub async fn connect_with(
    target: &Target,
    pinned: &HostKeys,
    auth: Auth,
) -> Result<Connection, SshError> {
    let seen = Arc::new(Mutex::new(Seen::default()));
    let handler = Client {
        pinned: Some(pinned.clone()),
        seen: Arc::clone(&seen),
    };
    let refused = || {
        seen.lock()
            .unwrap_or_else(|e| e.into_inner())
            .refused
            .take()
    };
    let address = (target.host.clone(), target.port);
    let mut handle =
        match tokio::time::timeout(CONNECT_TIMEOUT, client::connect(config(), address, handler))
            .await
        {
            Ok(Ok(h)) => h,
            Ok(Err(e)) => {
                return Err(refused().unwrap_or_else(|| SshError::Unreachable(e.to_string())));
            }
            Err(_) => return Err(SshError::Unreachable("it didn't answer in time".into())),
        };
    let auth = match auth {
        Auth::Key(key) => {
            let hash = if matches!(key.algorithm(), Algorithm::Rsa { .. }) {
                handle
                    .best_supported_rsa_hash()
                    .await
                    .map_err(|e| SshError::Unreachable(e.to_string()))?
                    .flatten()
                    .or(Some(HashAlg::Sha512))
            } else {
                None
            };
            tokio::time::timeout(
                CONNECT_TIMEOUT,
                handle.authenticate_publickey(
                    target.user.clone(),
                    PrivateKeyWithHashAlg::new(key, hash),
                ),
            )
            .await
        }
        Auth::Password(password) => {
            use secrecy::ExposeSecret;
            tokio::time::timeout(
                CONNECT_TIMEOUT,
                handle.authenticate_password(
                    target.user.clone(),
                    password.expose_secret().to_owned(),
                ),
            )
            .await
        }
    }
    .map_err(|_| SshError::Unreachable("authentication didn't finish in time".into()))?
    .map_err(|e| SshError::Unreachable(e.to_string()))?;
    if !auth.success() {
        let _ = handle
            .disconnect(russh::Disconnect::ByApplication, "", "en")
            .await;
        return Err(SshError::AuthFailed);
    }
    let (server_key, negotiated) = {
        let mut s = seen.lock().unwrap_or_else(|e| e.into_inner());
        (s.key.take(), s.negotiated.take().unwrap_or_default())
    };
    Ok(Connection {
        handle,
        server_key: server_key.ok_or_else(|| SshError::Unreachable("no host key".into()))?,
        negotiated,
    })
}

/// What [`probe`] learned: the presented key, in OpenSSH's one-line form too, and what was
/// negotiated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub key: ServerKey,
    pub openssh: String,
    pub negotiated: Negotiated,
}

/// Connects to `host:port` far enough to see its host key and the negotiated algorithms (the
/// key exchange completes, so the server has proved it holds the key), then disconnects. No
/// credential is sent, so any key is safe to look at (E25-02).
pub async fn probe(host: &str, port: u16) -> Result<Probe, SshError> {
    let seen = Arc::new(Mutex::new(Seen::default()));
    let handler = Client {
        pinned: None,
        seen: Arc::clone(&seen),
    };
    let handle = match tokio::time::timeout(
        CONNECT_TIMEOUT,
        client::connect(config(), (host.to_owned(), port), handler),
    )
    .await
    {
        Ok(Ok(h)) => h,
        Ok(Err(e)) => return Err(SshError::Unreachable(e.to_string())),
        Err(_) => return Err(SshError::Unreachable("it didn't answer in time".into())),
    };
    let _ = handle
        .disconnect(russh::Disconnect::ByApplication, "", "en")
        .await;
    let mut s = seen.lock().unwrap_or_else(|e| e.into_inner());
    match (s.key.take(), s.openssh.take()) {
        (Some(key), Some(openssh)) => Ok(Probe {
            key,
            openssh,
            negotiated: s.negotiated.take().unwrap_or_default(),
        }),
        _ => Err(SshError::Unreachable(
            "the server presented no host key".into(),
        )),
    }
}

impl Connection {
    /// Whether the connection is gone (closed, or keep-alives went unanswered).
    pub fn is_closed(&self) -> bool {
        self.handle.is_closed()
    }

    /// Runs `argv` (quoted, [`command_line`]), writing `stdin` first if given, and waits for it
    /// to finish.
    pub async fn exec(&self, argv: &[&str], stdin: Option<&[u8]>) -> Result<ExecOutput, SshError> {
        let lost = |e: russh::Error| SshError::Unreachable(e.to_string());
        let mut channel = self.handle.channel_open_session().await.map_err(lost)?;
        channel.exec(true, command_line(argv)).await.map_err(lost)?;
        if let Some(input) = stdin {
            channel.data(input).await.map_err(lost)?;
        }
        channel.eof().await.map_err(lost)?;
        let mut out = ExecOutput::default();
        while let Some(msg) = channel.wait().await {
            match msg {
                ChannelMsg::Data { data } => out.stdout.extend_from_slice(&data),
                ChannelMsg::ExtendedData { data, ext: 1 } => out.stderr.extend_from_slice(&data),
                ChannelMsg::ExitStatus { exit_status } => out.status = Some(exit_status),
                ChannelMsg::Close => break,
                _ => {}
            }
        }
        Ok(out)
    }

    /// Runs `argv` with stdin streamed from `source` in 256 KiB chunks, from its current
    /// position; `on_sent` gets the bytes sent so far. A cancel stops between chunks. The SSH
    /// channel's window paces the sending (E28-02).
    pub async fn exec_stream(
        &self,
        argv: &[&str],
        source: &mut (dyn tokio::io::AsyncRead + Unpin + Send),
        on_sent: &mut (dyn FnMut(u64) + Send),
        token: &crate::cancel::CancelToken,
    ) -> Result<ExecOutput, crate::ipc::jsonrpc::RpcError> {
        use tokio::io::AsyncReadExt;
        let lost = |e: russh::Error| SshError::Unreachable(e.to_string());
        let mut channel = self.handle.channel_open_session().await.map_err(lost)?;
        channel.exec(true, command_line(argv)).await.map_err(lost)?;
        let mut buf = vec![0u8; 256 * 1024];
        let mut sent = 0u64;
        loop {
            token.checkpoint()?;
            let n = source.read(&mut buf).await.map_err(|e| {
                crate::ipc::jsonrpc::RpcError::veltrix(
                    "ENGINE_INTERNAL",
                    format!("the file being sent can't be read: {e}"),
                    serde_json::json!({}),
                )
            })?;
            if n == 0 {
                break;
            }
            channel.data(&buf[..n]).await.map_err(lost)?;
            sent += n as u64;
            on_sent(sent);
        }
        channel.eof().await.map_err(lost)?;
        let mut out = ExecOutput::default();
        let mut closed = false;
        while let Some(msg) = channel.wait().await {
            match msg {
                ChannelMsg::Data { data } => out.stdout.extend_from_slice(&data),
                ChannelMsg::ExtendedData { data, ext: 1 } => out.stderr.extend_from_slice(&data),
                ChannelMsg::ExitStatus { exit_status } => out.status = Some(exit_status),
                ChannelMsg::Close => {
                    closed = true;
                    break;
                }
                _ => {}
            }
        }
        if out.status.is_none() && !closed && self.is_closed() {
            return Err(SshError::Unreachable("the connection closed".into()).into());
        }
        Ok(out)
    }

    /// Drops the connection without closing it politely: tests use it to cut a transfer.
    pub async fn cut(&self) {
        let _ = self
            .handle
            .disconnect(russh::Disconnect::ByApplication, "", "en")
            .await;
    }

    /// Closes the connection.
    pub async fn close(self) {
        let _ = self
            .handle
            .disconnect(russh::Disconnect::ByApplication, "", "en")
            .await;
    }
}

struct Idle {
    connection: Arc<Connection>,
    since: Instant,
}

#[derive(Default)]
struct Slot {
    permits: Option<Arc<tokio::sync::Semaphore>>,
    idle: Vec<Idle>,
}

struct PoolInner {
    slots: Mutex<HashMap<[u8; 16], Slot>>,
    database: Option<Arc<Database>>,
    idle_close: Duration,
}

/// Connections per server (see the module docs). Cheap to clone.
#[derive(Clone)]
pub struct Pool(Arc<PoolInner>);

impl std::fmt::Debug for Pool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pool").finish_non_exhaustive()
    }
}

/// A connection borrowed from the pool; it goes back when dropped (unless it closed).
pub struct Lease {
    connection: Arc<Connection>,
    server: [u8; 16],
    pool: Arc<PoolInner>,
    _permit: tokio::sync::OwnedSemaphorePermit,
}

impl std::fmt::Debug for Lease {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lease")
            .field("connection", &self.connection)
            .finish_non_exhaustive()
    }
}

impl std::ops::Deref for Lease {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        &self.connection
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if !self.connection.is_closed() {
            let mut slots = self.pool.slots.lock().unwrap_or_else(|e| e.into_inner());
            slots.entry(self.server).or_default().idle.push(Idle {
                connection: Arc::clone(&self.connection),
                since: Instant::now(),
            });
        }
    }
}

impl Pool {
    /// A pool that audits new connections in `database`, when given.
    pub fn new(database: Option<Arc<Database>>) -> Self {
        Self::with_idle_close(database, IDLE_CLOSE)
    }

    /// [`Pool::new`] with another idle limit (tests).
    pub fn with_idle_close(database: Option<Arc<Database>>, idle_close: Duration) -> Self {
        Self(Arc::new(PoolInner {
            slots: Mutex::new(HashMap::new()),
            database,
            idle_close,
        }))
    }

    /// A connection to `server` for `purpose`: an idle one if there is one, else a new one from
    /// `connect`. Waits while [`POOL_MAX`] are in use.
    pub async fn get<F, Fut>(
        &self,
        server: [u8; 16],
        purpose: &str,
        connect: F,
    ) -> Result<Lease, SshError>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<Connection, SshError>>,
    {
        let permits = {
            let mut slots = self.0.slots.lock().unwrap_or_else(|e| e.into_inner());
            let slot = slots.entry(server).or_default();
            Arc::clone(
                slot.permits
                    .get_or_insert_with(|| Arc::new(tokio::sync::Semaphore::new(POOL_MAX))),
            )
        };
        let permit = permits
            .acquire_owned()
            .await
            .map_err(|_| SshError::Unreachable("the pool closed".into()))?;
        self.reap().await;
        let reused = {
            let mut slots = self.0.slots.lock().unwrap_or_else(|e| e.into_inner());
            let slot = slots.entry(server).or_default();
            let mut found = None;
            while let Some(i) = slot.idle.pop() {
                if !i.connection.is_closed() {
                    found = Some(i.connection);
                    break;
                }
            }
            found
        };
        let connection = match reused {
            Some(c) => c,
            None => {
                let c = connect().await?;
                self.audit(server, purpose, &c).await;
                Arc::new(c)
            }
        };
        Ok(Lease {
            connection,
            server,
            pool: Arc::clone(&self.0),
            _permit: permit,
        })
    }

    /// Closes connections idle for longer than the limit. How many.
    pub async fn reap(&self) -> usize {
        let old: Vec<Arc<Connection>> = {
            let mut slots = self.0.slots.lock().unwrap_or_else(|e| e.into_inner());
            let mut old = Vec::new();
            for slot in slots.values_mut() {
                let (keep, gone): (Vec<Idle>, Vec<Idle>) = slot.idle.drain(..).partition(|i| {
                    i.since.elapsed() < self.0.idle_close && !i.connection.is_closed()
                });
                slot.idle = keep;
                old.extend(gone.into_iter().map(|i| i.connection));
            }
            old
        };
        let n = old.len();
        for c in old {
            // Nothing else holds an idle connection, so it can be closed politely.
            if let Ok(c) = Arc::try_unwrap(c) {
                c.close().await;
            }
        }
        n
    }

    /// Idle connections to `server` (tests and diagnostics).
    pub fn idle(&self, server: [u8; 16]) -> usize {
        self.0
            .slots
            .lock()
            .map(|s| s.get(&server).map_or(0, |slot| slot.idle.len()))
            .unwrap_or(0)
    }

    /// Reaps idle connections every [`KEEPALIVE`] until aborted.
    pub fn spawn_reaper(&self) -> tokio::task::JoinHandle<()> {
        let pool = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(KEEPALIVE).await;
                pool.reap().await;
            }
        })
    }

    async fn audit(&self, server: [u8; 16], purpose: &str, c: &Connection) {
        let Some(db) = &self.0.database else {
            return;
        };
        let mut event = crate::audit::AuditEvent::new(
            "ssh.connect",
            json!({
                "purpose": purpose,
                "host_key": c.server_key.fingerprint,
                "kex": c.negotiated.kex,
                "host_key_algorithm": c.negotiated.host_key,
            }),
        );
        event.subject_type = Some("server".into());
        event.subject_id = Some(server);
        if let Err(e) = db
            .write(move |tx| crate::audit::record(tx, &event).map(drop))
            .await
        {
            tracing::warn!(error = %e, "can't audit the SSH connection");
        }
    }
}

/// Test SSH servers for other modules' tests.
#[cfg(test)]
pub(crate) mod testing {
    use russh::server;

    struct Any;

    impl server::Handler for Any {
        type Error = russh::Error;
    }

    /// Serves `host_key` on a local port until the test ends; it accepts no authentication,
    /// which probes don't need. Returns the port.
    pub async fn serve(host_key: russh::keys::PrivateKey) -> u16 {
        let mut config = server::Config::default();
        config.inactivity_timeout = None;
        config.keys.push(host_key);
        let config = std::sync::Arc::new(config);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((socket, _)) = listener.accept().await else {
                    return;
                };
                let config = std::sync::Arc::clone(&config);
                tokio::spawn(async move {
                    if let Ok(session) = server::run_stream(config, socket, Any).await {
                        let _ = session.await;
                    }
                });
            }
        });
        port
    }

    /// Runs `docker` with `args`; `None` when it isn't there or fails.
    pub fn docker(args: &[&str], stdin: Option<&str>) -> Option<String> {
        use std::io::Write;
        let mut cmd = std::process::Command::new("docker");
        cmd.args(args)
            .stdin(if stdin.is_some() {
                std::process::Stdio::piped()
            } else {
                std::process::Stdio::null()
            })
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut child = cmd.spawn().ok()?;
        if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
            pipe.write_all(text.as_bytes()).ok()?;
        }
        let out = child.wait_with_output().ok()?;
        if !out.status.success() {
            eprintln!("docker {args:?}: {}", String::from_utf8_lossy(&out.stderr));
            return None;
        }
        Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }

    /// Removes the container and image when the test ends, however it ends.
    pub struct Cleanup {
        pub container: String,
        pub image: String,
    }

    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = docker(&["rm", "-f", "-v", &self.container], None);
            let _ = docker(&["rmi", &self.image], None);
        }
    }

    pub fn key() -> russh::keys::PrivateKey {
        russh::keys::PrivateKey::random(&mut rand::rng(), russh::keys::Algorithm::Ed25519).unwrap()
    }
}

#[cfg(test)]
mod tests;
