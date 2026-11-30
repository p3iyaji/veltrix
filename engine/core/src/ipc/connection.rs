//! Serving one connection (Engine Spec §4.1, §4.3, §4.4): frames in, the handshake, then
//! JSON-RPC requests passed through the operation registry (allow-list per client kind,
//! envelope, `meta` and input validation) and dispatched, responses out. Every error carries
//! the request's correlation ID.
//!
//! Events (E04-06) build on this.

use std::future::Future;

use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tracing::Instrument;

use super::frame::{FrameError, read_frame, write_frame};
use super::handshake::{HELLO, HELLO_TIMEOUT, Handshake, Session};
use super::jsonrpc::{self, Message, Request, RpcError, code};
use crate::events::EventStream;
use crate::registry::{self, Call};

/// Handles requests after the handshake. Only registered operations the client's kind may
/// call reach it, with `meta` and `input` already validated.
pub trait Handler: Send + Sync {
    /// Answers one call.
    fn handle(
        &self,
        session: &Session,
        call: &Call,
    ) -> impl Future<Output = Result<Value, RpcError>> + Send;

    /// The connection's event stream (§4.7), registered once after the handshake. `None`: this
    /// handler has no events.
    fn events(&self, _session: &Session) -> Option<EventStream> {
        None
    }
}

/// A handler that implements nothing: every registered operation answers
/// `PROTOCOL_UNKNOWN_METHOD` (the fuzz target and tests).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoOperations;

impl Handler for NoOperations {
    async fn handle(&self, _session: &Session, call: &Call) -> Result<Value, RpcError> {
        Err(RpcError::unknown_method(call.method()))
    }
}

/// How a connection ended.
#[derive(Debug)]
pub enum Ended {
    /// The client closed the stream between frames.
    ClientClosed,
    /// No `engine.hello` within [`HELLO_TIMEOUT`].
    HelloTimeout,
    /// The first message wasn't an acceptable `engine.hello`; the error was sent.
    HandshakeRefused(RpcError),
    /// A framing error; the stream couldn't be read any further.
    Frame(FrameError),
    /// Writing a response failed.
    Write(std::io::Error),
    /// The engine is exiting; the connection was closed between requests.
    EngineClosing,
}

/// Reads the next frame. `Err` means the connection must end (after the frame-size error has
/// been sent, where there is one).
async fn next_payload<R, W>(rd: &mut R, wr: &mut W) -> Result<Vec<u8>, Ended>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    match read_frame(rd).await {
        Ok(Some(p)) => Ok(p),
        Ok(None) => Err(Ended::ClientClosed),
        Err(FrameError::TooLarge(len)) => {
            let reply = jsonrpc::failure(&Value::Null, &RpcError::frame_too_large(len));
            let _ = write_frame(wr, &reply).await;
            Err(Ended::Frame(FrameError::TooLarge(len)))
        }
        Err(e) => Err(Ended::Frame(e)),
    }
}

/// Serves `stream` until the client closes it, the handshake fails, or framing fails.
///
/// - The first message MUST be `engine.hello` and arrive within [`HELLO_TIMEOUT`]. Anything
///   else gets an error reply, and the connection is closed.
/// - After it, requests are answered in order. A method outside the client's allow-list gets
///   `PROTOCOL_UNKNOWN_METHOD`, exactly like a method that doesn't exist.
/// - A frame over the size limit gets `PROTOCOL_FRAME_TOO_LARGE` (id `null`), then the
///   connection is closed, because the rest of the stream can't be parsed.
/// - When `closing` completes, the connection is closed between requests: a reply being
///   written is finished first, so a client that asked the engine to shut down gets its answer.
pub async fn serve<S, H, C>(stream: S, handshake: &Handshake, handler: &H, closing: C) -> Ended
where
    S: AsyncRead + AsyncWrite + Unpin,
    H: Handler,
    C: Future<Output = ()>,
{
    let (mut rd, mut wr) = tokio::io::split(stream);
    tokio::pin!(closing);
    let ended = async {
        let first = tokio::time::timeout(HELLO_TIMEOUT, hello(&mut rd, &mut wr, handshake));
        let session = tokio::select! {
            () = &mut closing => return Ended::EngineClosing,
            first = first => match first {
                Err(_) => {
                    tracing::warn!("connection closed: no engine.hello within {} s", HELLO_TIMEOUT.as_secs());
                    return Ended::HelloTimeout;
                }
                Ok(Err(ended)) => {
                    if let Ended::HandshakeRefused(e) = &ended {
                        // The catalogue code only: never the parameters, which hold the token.
                        tracing::warn!(code = %e.data["code"].as_str().unwrap_or("?"), "handshake refused");
                    }
                    return ended;
                }
                Ok(Ok(session)) => session,
            },
        };
        // Every line logged for this connection carries its ID (§15.1).
        let span = tracing::info_span!(
            "connection",
            connection_id = %session.connection_id,
            client = ?session.client,
        );
        span.in_scope(|| {
            tracing::info!(
                client_version = %session.client_version,
                protocol = %session.protocol,
                "client connected"
            );
        });
        let mut events = handler.events(&session);
        // Frames are read by their own future, so waiting for an event never abandons a frame
        // half-read; the loop below takes whole frames from the channel.
        let (frames_tx, mut frames) = tokio::sync::mpsc::channel(1);
        let reader = async {
            loop {
                let frame = read_frame(&mut rd).await;
                let last = !matches!(frame, Ok(Some(_)));
                if frames_tx.send(frame).await.is_err() || last {
                    break;
                }
            }
            std::future::pending::<()>().await;
        };
        let work = async {
            loop {
                let next = tokio::select! {
                    biased;
                    () = &mut closing => {
                        // Deliver what's already queued (such as the final `stopping` state)
                        // before closing.
                        if let Some(stream) = events.as_mut() {
                            let epoch = stream.epoch().to_owned();
                            while let Some(e) = stream.try_next() {
                                let note = jsonrpc::notification("event", e.to_params(&epoch));
                                if write_frame(&mut wr, &note).await.is_err() {
                                    break;
                                }
                            }
                        }
                        return Ended::EngineClosing;
                    }
                    frame = frames.recv() => Incoming::Frame(frame),
                    event = next_event(events.as_mut()) => Incoming::Event(event),
                };
                let out = match next {
                    Incoming::Event(e) => {
                        let epoch = events.as_ref().map(|s| s.epoch().to_owned()).unwrap_or_default();
                        Some(jsonrpc::notification("event", e.to_params(&epoch)))
                    }
                    Incoming::Frame(None) | Incoming::Frame(Some(Ok(None))) => {
                        return Ended::ClientClosed;
                    }
                    Incoming::Frame(Some(Err(FrameError::TooLarge(len)))) => {
                        let reply = jsonrpc::failure(&Value::Null, &RpcError::frame_too_large(len));
                        let _ = write_frame(&mut wr, &reply).await;
                        return Ended::Frame(FrameError::TooLarge(len));
                    }
                    Incoming::Frame(Some(Err(e))) => return Ended::Frame(e),
                    Incoming::Frame(Some(Ok(Some(payload)))) => match jsonrpc::parse(&payload) {
                        Ok(Message::Request(req)) => {
                            let correlation_id = registry::correlation_id_of(&req.params);
                            let request = tracing::info_span!(
                                parent: &span,
                                "request",
                                correlation_id = %correlation_id,
                                operation = %req.method,
                            );
                            Some(
                                answer(&session, &req, correlation_id, handler)
                                    .instrument(request)
                                    .await,
                            )
                        }
                        Ok(Message::Notification { .. }) => None,
                        Err(rej) => Some(jsonrpc::failure(&rej.id, &rej.error)),
                    },
                };
                if let Some(out) = out
                    && let Err(e) = write_frame(&mut wr, &out).await
                {
                    return Ended::Write(e);
                }
            }
        };
        tokio::select! {
            () = reader => unreachable_end(),
            ended = work => ended,
        }
    }
    .await;
    let _ = wr.shutdown().await;
    ended
}

async fn hello<R, W>(rd: &mut R, wr: &mut W, handshake: &Handshake) -> Result<Session, Ended>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let payload = next_payload(rd, wr).await?;
    let (id, outcome) = match jsonrpc::parse(&payload) {
        Ok(Message::Request(req)) if req.method == HELLO => {
            (req.id.clone(), handshake.accept(&req.params))
        }
        Ok(Message::Request(req)) => (req.id, Err(handshake_required())),
        Ok(Message::Notification { .. }) => (Value::Null, Err(handshake_required())),
        Err(rej) => (rej.id, Err(rej.error)),
    };
    match outcome {
        Ok((session, result)) => {
            write_frame(wr, &jsonrpc::success(&id, result))
                .await
                .map_err(Ended::Write)?;
            Ok(session)
        }
        Err(error) => {
            let _ = write_frame(wr, &jsonrpc::failure(&id, &error)).await;
            Err(Ended::HandshakeRefused(error))
        }
    }
}

fn handshake_required() -> RpcError {
    RpcError::protocol(
        code::INVALID_REQUEST,
        "PROTOCOL_HANDSHAKE_REQUIRED",
        "the first message must be engine.hello",
    )
}

/// What the connection loop woke up for.
enum Incoming {
    Frame(Option<Result<Option<Vec<u8>>, FrameError>>),
    Event(crate::events::Event),
}

/// The next event, or never if the connection has no event stream.
async fn next_event(events: Option<&mut EventStream>) -> crate::events::Event {
    match events {
        Some(s) => s.next().await,
        None => std::future::pending().await,
    }
}

/// The reader future never finishes on its own (it parks after the last frame).
fn unreachable_end() -> Ended {
    Ended::ClientClosed
}

/// The request pipeline (§4.4): registry lookup for this client kind, then envelope, `meta`
/// and input validation, and only then the handler.
async fn answer<H: Handler>(
    session: &Session,
    req: &Request,
    correlation_id: String,
    handler: &H,
) -> Vec<u8> {
    let result = if req.method == HELLO {
        Err(RpcError::protocol(
            code::INVALID_REQUEST,
            "PROTOCOL_INVALID_REQUEST",
            "the handshake is already complete on this connection",
        ))
    } else {
        match registry::lookup(&req.method, session.client) {
            // Unknown, and known but not for this client kind, look the same (§4.12).
            None => Err(RpcError::unknown_method(&req.method)),
            Some(op) => match registry::prepare(op, &req.params, correlation_id.clone()) {
                Ok(call) => handler.handle(session, &call).await,
                Err(e) => Err(e),
            },
        }
    }
    .map_err(|e| e.with_correlation_id(&correlation_id));
    match result {
        Ok(v) => {
            tracing::debug!("succeeded");
            jsonrpc::success(&req.id, v)
        }
        Err(e) => {
            tracing::debug!(code = %e.data["code"].as_str().unwrap_or("?"), "refused");
            jsonrpc::failure(&req.id, &e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::secret::SessionToken;
    use serde_json::json;
    use tokio::io::AsyncReadExt;

    const TOKEN: &str = "tok";

    struct Echo;
    impl Handler for Echo {
        async fn handle(&self, _s: &Session, call: &Call) -> Result<Value, RpcError> {
            Ok(json!({
                "method": call.method(),
                "input": call.input,
                "correlation_id": call.correlation_id,
            }))
        }
    }

    fn frame(payload: &[u8]) -> Vec<u8> {
        let mut v = (payload.len() as u32).to_be_bytes().to_vec();
        v.extend_from_slice(payload);
        v
    }

    fn hello_frame(client: &str) -> Vec<u8> {
        frame(
            json!({"jsonrpc":"2.0","id":0,"method":"engine.hello","params":{
                "token": TOKEN, "client": client, "client_version": "t",
                "protocol": {"min":"1.0","max":"1.0"}}})
            .to_string()
            .as_bytes(),
        )
    }

    async fn exchange(input: Vec<u8>) -> (Vec<Value>, Ended) {
        let (mut client, server) = tokio::io::duplex(1 << 16);
        let task = tokio::spawn(async move {
            let hs = Handshake::new(SessionToken::from_test_value(TOKEN));
            serve(server, &hs, &Echo, std::future::pending()).await
        });
        client.write_all(&input).await.unwrap();
        client.shutdown().await.unwrap();
        let mut out = Vec::new();
        client.read_to_end(&mut out).await.unwrap();
        let ended = task.await.unwrap();
        let mut r = out.as_slice();
        let mut replies = Vec::new();
        while let Some(f) = read_frame(&mut r).await.unwrap() {
            replies.push(serde_json::from_slice(&f).unwrap());
        }
        (replies, ended)
    }

    #[tokio::test]
    async fn after_hello_requests_are_answered_in_order() {
        let mut input = hello_frame("desktop");
        input.extend(frame(
            br#"{"jsonrpc":"2.0","id":1,"method":"audit.list","params":{"input":{"limit":5},"meta":{"correlation_id":"0193a4b2-0000-7000-8000-00000000000c"}}}"#,
        ));
        input.extend(frame(b"not json"));
        input.extend(frame(br#"{"jsonrpc":"2.0","method":"engine.status"}"#)); // notification
        input.extend(frame(
            br#"{"jsonrpc":"2.0","id":2,"method":"engine.hello"}"#,
        ));
        let (r, ended) = exchange(input).await;
        assert!(matches!(ended, Ended::ClientClosed));
        assert_eq!(r.len(), 4);
        assert_eq!(r[0]["result"]["protocol"], "1.0");
        assert_eq!(
            r[1],
            json!({"jsonrpc":"2.0","id":1,"result":{"method":"audit.list","input":{"limit":5},
                   "correlation_id":"0193a4b2-0000-7000-8000-00000000000c"}})
        );
        assert_eq!(r[2]["error"]["code"], -32700);
        assert_eq!(r[3]["id"], 2);
        assert_eq!(r[3]["error"]["code"], -32600);
    }

    #[tokio::test]
    async fn first_message_must_be_hello() {
        let mut input = frame(br#"{"jsonrpc":"2.0","id":5,"method":"engine.status"}"#);
        input.extend(hello_frame("desktop")); // never read
        let (r, ended) = exchange(input).await;
        assert!(matches!(ended, Ended::HandshakeRefused(_)));
        assert_eq!(r.len(), 1);
        assert_eq!(r[0]["id"], 5);
        assert_eq!(r[0]["error"]["data"]["code"], "PROTOCOL_HANDSHAKE_REQUIRED");

        let (r, _) = exchange(frame(b"{bad")).await;
        assert_eq!(r.len(), 1);
        assert_eq!(r[0]["error"]["code"], -32700);
    }

    #[tokio::test]
    async fn wrong_token_closes_the_connection() {
        let mut input = frame(
            br#"{"jsonrpc":"2.0","id":0,"method":"engine.hello","params":{"token":"nope","client":"desktop","client_version":"t","protocol":{"min":"1.0","max":"1.0"}}}"#,
        );
        input.extend(frame(
            br#"{"jsonrpc":"2.0","id":1,"method":"engine.status"}"#,
        ));
        let (r, ended) = exchange(input).await;
        assert!(matches!(ended, Ended::HandshakeRefused(_)));
        assert_eq!(r.len(), 1);
        assert_eq!(r[0]["error"]["data"]["code"], "AUTH_INVALID_TOKEN");
    }

    #[tokio::test]
    async fn client_kinds_only_reach_their_allow_list() {
        // engine.status is for desktop clients only; deploy.start isn't registered yet.
        let mut input = hello_frame("git-credential");
        input.extend(frame(
            br#"{"jsonrpc":"2.0","id":1,"method":"engine.status"}"#,
        ));
        input.extend(frame(
            br#"{"jsonrpc":"2.0","id":2,"method":"deploy.start"}"#,
        ));
        let (r, _) = exchange(input).await;
        assert_eq!(r[1]["error"]["data"]["code"], "PROTOCOL_UNKNOWN_METHOD");
        assert_eq!(r[2]["error"]["data"]["code"], "PROTOCOL_UNKNOWN_METHOD");

        let mut input = hello_frame("desktop");
        input.extend(frame(
            br#"{"jsonrpc":"2.0","id":1,"method":"engine.status"}"#,
        ));
        let (r, _) = exchange(input).await;
        assert_eq!(r[1]["result"]["method"], "engine.status");
    }

    #[tokio::test]
    async fn invalid_requests_never_reach_the_handler_and_errors_carry_ids() {
        let mut input = hello_frame("desktop");
        // State-changing without an operation_id; bad input; a field outside the envelope.
        input.extend(frame(
            br#"{"jsonrpc":"2.0","id":1,"method":"engine.shutdown","params":{"input":{"mode":"drain"}}}"#,
        ));
        input.extend(frame(
            br#"{"jsonrpc":"2.0","id":2,"method":"audit.list","params":{"input":{"limit":9999}}}"#,
        ));
        input.extend(frame(
            br#"{"jsonrpc":"2.0","id":3,"method":"audit.list","params":{"limit":5}}"#,
        ));
        let (r, _) = exchange(input).await;
        for reply in &r[1..] {
            let data = &reply["error"]["data"];
            assert_eq!(data["code"], "PROTOCOL_INVALID_PARAMS", "{reply}");
            assert_eq!(data["explanation_id"], "protocol.invalid_params");
            assert_eq!(data["retryable"], false);
            assert!(crate::registry::is_uuid(
                data["correlation_id"].as_str().unwrap()
            ));
        }
        assert_eq!(
            r[1]["error"]["data"]["details"]["violations"][0]["path"],
            "/meta/operation_id"
        );
        assert_eq!(
            r[2]["error"]["data"]["details"]["violations"][0]["message"],
            "must be at most 500"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn silent_connection_is_closed_after_the_hello_timeout() {
        let (_client, server) = tokio::io::duplex(1024);
        let hs = Handshake::new(SessionToken::from_test_value(TOKEN));
        let ended = serve(server, &hs, &NoOperations, std::future::pending()).await;
        assert!(matches!(ended, Ended::HelloTimeout));
    }

    #[tokio::test]
    async fn closing_ends_an_idle_connection() {
        let (mut client, server) = tokio::io::duplex(1 << 16);
        client.write_all(&hello_frame("desktop")).await.unwrap();
        let (tx, mut rx) = tokio::sync::watch::channel(false);
        let task = tokio::spawn(async move {
            let hs = Handshake::new(SessionToken::from_test_value(TOKEN));
            let closing = async move {
                let _ = rx.wait_for(|c| *c).await;
            };
            serve(server, &hs, &NoOperations, closing).await
        });
        let r = {
            let mut header = [0u8; 4];
            client.read_exact(&mut header).await.unwrap();
            let mut body = vec![0u8; u32::from_be_bytes(header) as usize];
            client.read_exact(&mut body).await.unwrap();
            serde_json::from_slice::<Value>(&body).unwrap()
        };
        assert_eq!(r["result"]["protocol"], "1.0");
        tx.send_replace(true);
        assert!(matches!(task.await.unwrap(), Ended::EngineClosing));
        let mut rest = Vec::new();
        client.read_to_end(&mut rest).await.unwrap();
        assert!(rest.is_empty());
    }

    #[tokio::test]
    async fn oversized_frame_gets_an_error_then_close() {
        let mut input = hello_frame("desktop");
        input.extend_from_slice(&u32::MAX.to_be_bytes());
        let (r, ended) = exchange(input).await;
        assert!(matches!(ended, Ended::Frame(FrameError::TooLarge(_))));
        assert_eq!(r[1]["error"]["data"]["code"], "PROTOCOL_FRAME_TOO_LARGE");
    }
}
