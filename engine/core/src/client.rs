//! The client side of the engine IPC (Engine Spec §3.3 "The desktop app's start-up", §4.2, §4.3),
//! used by the desktop's Tauri core and, later, by the `git-credential` and `trigger`
//! subcommands.
//!
//! Before the session token is sent, the client checks who is serving the endpoint: the server
//! process must be the PID named in `engine.json` and run as the same OS user (UID or SID).
//! Otherwise a process that created the endpoint first could collect the token.

use std::fmt;
use std::io;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::ipc::frame::{read_frame, write_frame};
use crate::ipc::handshake::HELLO;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::SessionToken;
use crate::paths::EnginePaths;
use crate::{IPC_PROTOCOL_MAX, IPC_PROTOCOL_MIN};

/// The stream type for a client connection.
#[cfg(unix)]
pub type ClientStream = tokio::net::UnixStream;
/// The stream type for a client connection.
#[cfg(windows)]
pub type ClientStream = tokio::net::windows::named_pipe::NamedPipeClient;

/// What a client needs from `engine.json`. Present only once the engine has published its
/// endpoint and token; until then the engine counts as not ready (§3.3 step 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedEngine {
    /// Engine process ID.
    pub pid: u32,
    /// Socket path or pipe name.
    pub endpoint: String,
    /// Session token.
    pub token: SessionToken,
    /// Engine version.
    pub engine_version: String,
}

#[derive(Deserialize)]
struct InfoFile {
    pid: u32,
    endpoint: Option<String>,
    token: Option<String>,
    engine_version: String,
}

/// Reads `<run>/engine.json`. `Ok(None)` when it is missing, unreadable as JSON, or has no
/// endpoint or token yet: in each case there is no engine to connect to.
pub fn read_published(paths: &EnginePaths) -> io::Result<Option<PublishedEngine>> {
    let text = match std::fs::read_to_string(paths.info_file()) {
        Ok(t) => t,
        // No file, or no usable `<run>` yet: the engine reports the latter when it starts.
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(None);
        }
        Err(e) => return Err(e),
    };
    let Ok(info) = serde_json::from_str::<InfoFile>(&text) else {
        // A torn or foreign file; the engine writes it atomically, so this isn't a live engine.
        return Ok(None);
    };
    Ok(match (info.endpoint, info.token) {
        (Some(endpoint), Some(token)) => Some(PublishedEngine {
            pid: info.pid,
            endpoint,
            token: SessionToken::from_engine_json(token),
            engine_version: info.engine_version,
        }),
        _ => None,
    })
}

/// Why a client couldn't talk to the engine.
#[derive(Debug)]
pub enum ClientError {
    /// Nothing is listening at the endpoint (the engine isn't running).
    NotListening(io::Error),
    /// The endpoint is served by a process other than the published engine, or by another
    /// user. The token was not sent.
    UntrustedServer(String),
    /// The engine refused the request or the handshake.
    Refused(RpcError),
    /// The engine closed the connection.
    Closed,
    /// The engine's reply couldn't be understood.
    BadReply(String),
    /// Reading or writing failed.
    Io(io::Error),
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotListening(e) => write!(f, "the engine isn't listening ({e})"),
            Self::UntrustedServer(why) => write!(f, "refused to trust the engine endpoint: {why}"),
            Self::Refused(e) => {
                let code = e.data["code"].as_str().unwrap_or("?");
                write!(f, "the engine refused: {code}: {}", e.message)
            }
            Self::Closed => f.write_str("the engine closed the connection"),
            Self::BadReply(why) => write!(f, "unexpected reply from the engine: {why}"),
            Self::Io(e) => write!(f, "IPC failed: {e}"),
        }
    }
}

impl std::error::Error for ClientError {}

impl ClientError {
    /// The VELTRIX error code when the engine refused, such as `PROTOCOL_INCOMPATIBLE`.
    pub fn refusal_code(&self) -> Option<&str> {
        match self {
            Self::Refused(e) => e.data["code"].as_str(),
            _ => None,
        }
    }
}

/// The engine's answer to `engine.hello`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hello {
    /// Agreed protocol version.
    pub protocol: String,
    /// Engine version.
    pub engine_version: String,
    /// Lifecycle state when the handshake completed.
    pub state: String,
    /// The engine's ID for this connection.
    pub connection_id: String,
}

/// An authenticated connection to the engine.
#[derive(Debug)]
pub struct EngineClient {
    stream: ClientStream,
    next_id: u64,
    /// The engine's PID, verified against the endpoint's server.
    pub engine_pid: u32,
    /// The handshake result.
    pub hello: Hello,
}

impl EngineClient {
    /// Connects to `engine`, verifies the server process, then sends `engine.hello` as
    /// `client` (`desktop`, `git-credential` or `trigger`).
    pub async fn connect(
        engine: &PublishedEngine,
        client: &str,
        client_version: &str,
    ) -> Result<Self, ClientError> {
        let stream = imp::open(&engine.endpoint).await?;
        imp::verify_server(&stream, engine.pid)?;
        let mut c = Self {
            stream,
            next_id: 0,
            engine_pid: engine.pid,
            hello: Hello {
                protocol: String::new(),
                engine_version: String::new(),
                state: String::new(),
                connection_id: String::new(),
            },
        };
        let result = c
            .call_raw(
                HELLO,
                json!({
                    "token": engine.token.expose(),
                    "client": client,
                    "client_version": client_version,
                    "protocol": { "min": IPC_PROTOCOL_MIN, "max": IPC_PROTOCOL_MAX },
                }),
            )
            .await?;
        let field = |k: &str| -> Result<String, ClientError> {
            result[k]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| ClientError::BadReply(format!("hello result without `{k}`")))
        };
        c.hello = Hello {
            protocol: field("protocol")?,
            engine_version: field("engine_version")?,
            state: field("state")?,
            connection_id: field("connection_id")?,
        };
        Ok(c)
    }

    /// Calls `method` with `input`, in the `{meta, input}` envelope with a fresh
    /// `operation_id` (Engine Spec §4.4), and waits for the result.
    pub async fn call(&mut self, method: &str, input: Value) -> Result<Value, ClientError> {
        self.request(method, serde_json::Map::new(), input).await
    }

    /// Calls `method` with `meta` and `input` in the `{meta, input}` envelope (Engine Spec
    /// §4.4), adding a fresh `operation_id` if `meta` has none, and waits for the result. The
    /// desktop core forwards the webview's calls this way (E04-09).
    pub async fn request(
        &mut self,
        method: &str,
        mut meta: serde_json::Map<String, Value>,
        input: Value,
    ) -> Result<Value, ClientError> {
        if !meta.contains_key("operation_id") {
            let operation_id = crate::ipc::secret::uuid_v7().map_err(ClientError::Io)?;
            meta.insert("operation_id".into(), Value::String(operation_id));
        }
        self.call_raw(method, json!({ "meta": meta, "input": input }))
            .await
    }

    /// Sends one request with exactly these `params` and waits for its response.
    /// Notifications that arrive in between (events, E04-06) are skipped for now.
    async fn call_raw(&mut self, method: &str, params: Value) -> Result<Value, ClientError> {
        self.next_id += 1;
        let id = self.next_id;
        let msg = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        write_frame(&mut self.stream, msg.to_string().as_bytes())
            .await
            .map_err(ClientError::Io)?;
        loop {
            let payload = match read_frame(&mut self.stream).await {
                Ok(Some(p)) => p,
                Ok(None) => return Err(ClientError::Closed),
                Err(e) => return Err(ClientError::BadReply(e.to_string())),
            };
            let reply: Value = serde_json::from_slice(&payload)
                .map_err(|e| ClientError::BadReply(format!("not JSON: {e}")))?;
            if reply.get("id").is_none() {
                continue; // a notification
            }
            if reply["id"] != json!(id) {
                return Err(ClientError::BadReply(format!(
                    "response for id {} while waiting for {id}",
                    reply["id"]
                )));
            }
            if let Some(err) = reply.get("error") {
                return Err(ClientError::Refused(RpcError {
                    code: err["code"].as_i64().unwrap_or(0),
                    message: err["message"].as_str().unwrap_or_default().to_owned(),
                    data: err.get("data").cloned().unwrap_or(Value::Null),
                }));
            }
            return reply
                .get("result")
                .cloned()
                .ok_or_else(|| ClientError::BadReply("response without result".into()));
        }
    }

    /// Splits the connection so the engine's events can be read while requests are sent: the
    /// desktop core's event connection (E09-01). A task reads everything the engine sends
    /// into the returned channel, which ends with an error once the connection is gone. The
    /// channel is bounded, so a slow reader slows the engine's sending, and the engine drops
    /// log events (reporting a `log_gap`) rather than state events (§4.7).
    pub fn split(
        self,
    ) -> (
        Requests,
        tokio::sync::mpsc::Receiver<Result<Incoming, ClientError>>,
    ) {
        let (mut reader, writer) = tokio::io::split(self.stream);
        let (tx, rx) = tokio::sync::mpsc::channel(INCOMING_CAPACITY);
        tokio::spawn(async move {
            loop {
                let got = match read_frame(&mut reader).await {
                    Ok(Some(p)) => Incoming::parse(&p),
                    Ok(None) => Err(ClientError::Closed),
                    Err(e) => Err(ClientError::BadReply(e.to_string())),
                };
                let end = got.is_err();
                if tx.send(got).await.is_err() || end {
                    return;
                }
            }
        });
        (
            Requests {
                writer,
                next_id: self.next_id,
            },
            rx,
        )
    }

    /// Waits until the engine closes the connection, skipping anything it sends meanwhile.
    pub async fn closed(&mut self) {
        while let Ok(Some(_)) = read_frame(&mut self.stream).await {}
    }
}

/// Messages a split connection holds before its reader waits.
const INCOMING_CAPACITY: usize = 1_024;

/// Something the engine sent on a split connection.
#[derive(Debug)]
pub enum Incoming {
    /// The response to request `id`.
    Response {
        /// The request's ID, from [`Requests::send`].
        id: u64,
        /// Its result or error.
        result: Result<Value, RpcError>,
    },
    /// An `event` notification's `params`: `topic`, `seq`, `ts`, `epoch`, `type`, `data`
    /// (§4.7).
    Event(Value),
}

impl Incoming {
    fn parse(payload: &[u8]) -> Result<Self, ClientError> {
        let msg: Value = serde_json::from_slice(payload)
            .map_err(|e| ClientError::BadReply(format!("not JSON: {e}")))?;
        if let Some(id) = msg.get("id") {
            let id = id
                .as_u64()
                .ok_or_else(|| ClientError::BadReply(format!("response id {id}")))?;
            let result = match (msg.get("result"), msg.get("error")) {
                (_, Some(err)) => Err(RpcError {
                    code: err["code"].as_i64().unwrap_or(0),
                    message: err["message"].as_str().unwrap_or_default().to_owned(),
                    data: err.get("data").cloned().unwrap_or(Value::Null),
                }),
                (Some(r), None) => Ok(r.clone()),
                (None, None) => {
                    return Err(ClientError::BadReply("response without result".into()));
                }
            };
            return Ok(Self::Response { id, result });
        }
        match (msg["method"].as_str(), msg.get("params")) {
            (Some("event"), Some(params)) => Ok(Self::Event(params.clone())),
            (method, _) => Err(ClientError::BadReply(format!(
                "unexpected notification {}",
                method.unwrap_or("without a method")
            ))),
        }
    }
}

/// The sending half of a split connection ([`EngineClient::split`]).
#[derive(Debug)]
pub struct Requests {
    writer: tokio::io::WriteHalf<ClientStream>,
    next_id: u64,
}

impl Requests {
    /// Sends `method` with `input` in the `{meta, input}` envelope with a fresh
    /// `operation_id`, and returns the request's ID: its response arrives as
    /// [`Incoming::Response`] with that ID.
    pub async fn send(&mut self, method: &str, input: Value) -> Result<u64, ClientError> {
        let operation_id = crate::ipc::secret::uuid_v7().map_err(ClientError::Io)?;
        self.next_id += 1;
        let id = self.next_id;
        let msg = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": { "meta": { "operation_id": operation_id }, "input": input },
        });
        write_frame(&mut self.writer, msg.to_string().as_bytes())
            .await
            .map_err(ClientError::Io)?;
        Ok(id)
    }
}

#[cfg(unix)]
mod imp {
    use super::{ClientError, ClientStream};

    pub async fn open(endpoint: &str) -> Result<ClientStream, ClientError> {
        ClientStream::connect(endpoint)
            .await
            .map_err(ClientError::NotListening)
    }

    /// The socket's peer must be the published engine process, running as this user. The
    /// socket lives in the owner-only `<run>` directory, so this is defence in depth.
    pub fn verify_server(stream: &ClientStream, pid: u32) -> Result<(), ClientError> {
        let cred = stream.peer_cred().map_err(ClientError::Io)?;
        if cred.uid() != crate::secure_fs::euid() {
            return Err(ClientError::UntrustedServer(format!(
                "the endpoint is served by UID {}",
                cred.uid()
            )));
        }
        match cred.pid() {
            Some(p) if u32::try_from(p).ok() != Some(pid) => Err(ClientError::UntrustedServer(
                format!("the endpoint is served by PID {p}, not the published engine PID {pid}"),
            )),
            _ => Ok(()),
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::io;
    use std::os::windows::io::AsRawHandle;
    use std::time::Duration;

    use tokio::net::windows::named_pipe::ClientOptions;
    use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;

    use super::{ClientError, ClientStream};
    use crate::win_security::{current_user_sid, process_user_sid};

    /// `ERROR_PIPE_BUSY`: every instance is taken; the engine creates the next one right after
    /// each connection.
    const PIPE_BUSY: i32 = 231;

    pub async fn open(endpoint: &str) -> Result<ClientStream, ClientError> {
        let mut tries = 0;
        loop {
            match ClientOptions::new().open(endpoint) {
                Ok(c) => return Ok(c),
                Err(e) if e.raw_os_error() == Some(PIPE_BUSY) && tries < 50 => {
                    tries += 1;
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                Err(e) if e.raw_os_error() == Some(PIPE_BUSY) => return Err(ClientError::Io(e)),
                Err(e) => return Err(ClientError::NotListening(e)),
            }
        }
    }

    /// The pipe's server must be the published engine process, running as this user's SID, so
    /// a pipe created by someone else before the engine started can't collect the token (§4.2).
    pub fn verify_server(stream: &ClientStream, pid: u32) -> Result<(), ClientError> {
        let mut server = 0u32;
        #[allow(unsafe_code)]
        // SAFETY: the handle is a connected pipe client owned by `stream`, alive for the call.
        let ok = unsafe { GetNamedPipeServerProcessId(stream.as_raw_handle(), &mut server) };
        if ok == 0 {
            return Err(ClientError::Io(io::Error::last_os_error()));
        }
        if server != pid {
            return Err(ClientError::UntrustedServer(format!(
                "the pipe is served by PID {server}, not the published engine PID {pid}"
            )));
        }
        let own = current_user_sid().map_err(ClientError::Io)?;
        match process_user_sid(server) {
            Ok(sid) if sid == own => Ok(()),
            Ok(_) => Err(ClientError::UntrustedServer(format!(
                "the pipe server (PID {server}) runs as another user"
            ))),
            Err(e) => Err(ClientError::UntrustedServer(format!(
                "can't read the pipe server's user: {e}"
            ))),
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

    #[test]
    fn engine_json_without_endpoint_or_token_is_not_ready() {
        let t = TempDir::new("client-info");
        let paths = paths_in(&t);
        assert_eq!(read_published(&paths).unwrap(), None);

        let write = |v: Value| std::fs::write(paths.info_file(), v.to_string()).unwrap();
        write(
            json!({"pid": 7, "engine_version": "0.0.0", "protocol": {"min": "1.0", "max": "1.0"}}),
        );
        assert_eq!(read_published(&paths).unwrap(), None);

        std::fs::write(paths.info_file(), b"{ torn").unwrap();
        assert_eq!(read_published(&paths).unwrap(), None);

        write(
            json!({"pid": 7, "endpoint": "/x.sock", "token": "t", "engine_version": "0.0.0",
            "protocol": {"min": "1.0", "max": "1.0"}, "started_at": "2026-11-30T00:00:00Z"}),
        );
        let p = read_published(&paths).unwrap().unwrap();
        assert_eq!((p.pid, p.endpoint.as_str()), (7, "/x.sock"));
        assert!(p.token.matches("t"));
        assert!(!format!("{p:?}").contains("\"t\""), "Debug hides the token");
    }

    #[tokio::test]
    async fn token_is_not_sent_to_a_server_with_another_pid() {
        let t = TempDir::new("client-pid");
        let paths = paths_in(&t);
        let mut listener = crate::ipc::IpcListener::bind(&paths).unwrap();
        let engine = PublishedEngine {
            pid: std::process::id().wrapping_add(1), // not the process serving the endpoint
            endpoint: listener.endpoint().to_owned(),
            token: SessionToken::from_test_value("secret"),
            engine_version: "0.0.0".into(),
        };
        // Returns whatever the client sent before giving up.
        let server = tokio::spawn(async move {
            match listener.accept().await.unwrap() {
                crate::ipc::Incoming::Accepted(mut conn) => {
                    read_frame(&mut conn.stream).await.ok().flatten()
                }
                // The client hung up before its identity could be read: it sent nothing.
                crate::ipc::Incoming::Rejected(_) => None,
            }
        });
        let err = EngineClient::connect(&engine, "desktop", "test")
            .await
            .unwrap_err();
        assert!(matches!(err, ClientError::UntrustedServer(_)), "{err}");
        assert_eq!(server.await.unwrap(), None, "nothing was sent");
    }
}
