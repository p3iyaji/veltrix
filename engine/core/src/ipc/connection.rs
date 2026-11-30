//! Serving one connection: frames in, JSON-RPC requests dispatched, responses out (§4.1).
//!
//! The handshake (E04-03), the operation registry (E04-05) and events (E04-06) build on this.

use std::future::Future;

use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};

use super::frame::{FrameError, read_frame, write_frame};
use super::jsonrpc::{self, Message, Request, RpcError};

/// Handles requests on a connection.
pub trait Handler: Send + Sync {
    /// Answers one request.
    fn handle(&self, request: &Request) -> impl Future<Output = Result<Value, RpcError>> + Send;
}

/// The handler until the first operations exist (E04-03): every method is unknown.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoOperations;

impl Handler for NoOperations {
    async fn handle(&self, request: &Request) -> Result<Value, RpcError> {
        Err(RpcError::unknown_method(&request.method))
    }
}

/// How a connection ended.
#[derive(Debug)]
pub enum Ended {
    /// The client closed the stream between frames.
    ClientClosed,
    /// A framing error; the stream couldn't be read any further.
    Frame(FrameError),
    /// Writing a response failed.
    Write(std::io::Error),
}

/// Serves `stream` until the client closes it or framing fails. Requests are answered in
/// order. A frame over the size limit gets a `PROTOCOL_FRAME_TOO_LARGE` error (id `null`)
/// before the connection is closed, because the rest of the stream can't be parsed.
pub async fn serve<S, H>(stream: S, handler: &H) -> Ended
where
    S: AsyncRead + AsyncWrite + Unpin,
    H: Handler,
{
    let (mut rd, mut wr) = tokio::io::split(stream);
    let ended = loop {
        let payload = match read_frame(&mut rd).await {
            Ok(Some(p)) => p,
            Ok(None) => break Ended::ClientClosed,
            Err(FrameError::TooLarge(len)) => {
                let reply = jsonrpc::failure(&Value::Null, &RpcError::frame_too_large(len));
                let _ = write_frame(&mut wr, &reply).await;
                break Ended::Frame(FrameError::TooLarge(len));
            }
            Err(e) => break Ended::Frame(e),
        };
        let reply = match jsonrpc::parse(&payload) {
            Ok(Message::Request(req)) => Some(match handler.handle(&req).await {
                Ok(result) => jsonrpc::success(&req.id, result),
                Err(err) => jsonrpc::failure(&req.id, &err),
            }),
            Ok(Message::Notification { .. }) => None,
            Err(rej) => Some(jsonrpc::failure(&rej.id, &rej.error)),
        };
        if let Some(reply) = reply
            && let Err(e) = write_frame(&mut wr, &reply).await
        {
            break Ended::Write(e);
        }
    };
    let _ = wr.shutdown().await;
    ended
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::io::AsyncReadExt;

    struct Echo;
    impl Handler for Echo {
        async fn handle(&self, request: &Request) -> Result<Value, RpcError> {
            if request.method == "echo" {
                Ok(Value::Object(request.params.clone()))
            } else {
                Err(RpcError::unknown_method(&request.method))
            }
        }
    }

    async fn exchange(input: Vec<u8>) -> (Vec<Value>, Ended) {
        let (mut client, server) = tokio::io::duplex(1 << 16);
        let task = tokio::spawn(async move { serve(server, &Echo).await });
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

    fn frame(payload: &[u8]) -> Vec<u8> {
        let mut v = (payload.len() as u32).to_be_bytes().to_vec();
        v.extend_from_slice(payload);
        v
    }

    #[tokio::test]
    async fn requests_answered_in_order_and_bad_messages_dont_close() {
        let mut input = Vec::new();
        input.extend(frame(
            br#"{"jsonrpc":"2.0","id":1,"method":"echo","params":{"a":1}}"#,
        ));
        input.extend(frame(b"not json"));
        input.extend(frame(br#"{"jsonrpc":"2.0","method":"echo"}"#)); // notification: no reply
        input.extend(frame(br#"{"jsonrpc":"2.0","id":"z","method":"missing"}"#));
        let (replies, ended) = exchange(input).await;
        assert!(matches!(ended, Ended::ClientClosed));
        assert_eq!(replies.len(), 3);
        assert_eq!(replies[0], json!({"jsonrpc":"2.0","id":1,"result":{"a":1}}));
        assert_eq!(replies[1]["id"], Value::Null);
        assert_eq!(replies[1]["error"]["code"], -32700);
        assert_eq!(replies[2]["id"], "z");
        assert_eq!(
            replies[2]["error"]["data"]["code"],
            "PROTOCOL_UNKNOWN_METHOD"
        );
    }

    #[tokio::test]
    async fn oversized_frame_gets_an_error_then_close() {
        let mut input = frame(br#"{"jsonrpc":"2.0","id":1,"method":"echo"}"#);
        input.extend_from_slice(&u32::MAX.to_be_bytes());
        input.extend(frame(br#"{"jsonrpc":"2.0","id":2,"method":"echo"}"#)); // never read
        let (replies, ended) = exchange(input).await;
        assert!(matches!(ended, Ended::Frame(FrameError::TooLarge(_))));
        assert_eq!(replies.len(), 2);
        assert_eq!(replies[0]["id"], 1);
        assert_eq!(replies[1]["id"], Value::Null);
        assert_eq!(
            replies[1]["error"]["data"]["code"],
            "PROTOCOL_FRAME_TOO_LARGE"
        );
    }

    #[tokio::test]
    async fn truncated_frame_ends_the_connection() {
        let mut input = frame(br#"{"jsonrpc":"2.0","id":1,"method":"echo"}"#);
        input.extend_from_slice(&[0, 0, 0, 10, b'{']);
        let (replies, ended) = exchange(input).await;
        assert_eq!(replies.len(), 1);
        assert!(matches!(ended, Ended::Frame(FrameError::Truncated)));
    }
}
