//! IPC framing, JSON-RPC parsing and the handshake (E04-02, E04-03). The input is the raw byte stream a client could
//! send. Checks: nothing panics, and every byte the engine sends back is a well-formed frame
//! holding a JSON-RPC 2.0 response.
#![no_main]

use std::sync::LazyLock;

use libfuzzer_sys::fuzz_target;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use veltrix_core::ipc::connection::{self, NoOperations};
use veltrix_core::ipc::frame::{MAX_FRAME_LEN, read_frame};
use veltrix_core::ipc::handshake::Handshake;
use veltrix_core::ipc::jsonrpc;
use veltrix_core::ipc::secret::SessionToken;

/// Seeds start with an `engine.hello` carrying this token, so inputs can get past the handshake.
const FUZZ_TOKEN: &str = "fuzz-token";

static HANDSHAKE: LazyLock<Handshake> =
    LazyLock::new(|| Handshake::new(SessionToken::from_test_value(FUZZ_TOKEN)));

static RT: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
    // The engine's runtime has timers (the hello timeout). A paused clock jumps ahead when the
    // runtime is idle, so a stalled input costs no real time.
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .expect("runtime")
});

fuzz_target!(|data: &[u8]| {
    // The input as one message payload.
    let _ = jsonrpc::parse(data);

    RT.block_on(async {
        // The input as a stream of frames.
        let mut r = data;
        while let Ok(Some(payload)) = read_frame(&mut r).await {
            assert!(payload.len() <= MAX_FRAME_LEN);
            let _ = jsonrpc::parse(&payload);
        }

        // The input through the real connection loop. The client writes and reads at the same
        // time, so many small requests can't fill the pipe in both directions and deadlock.
        let (client, server) = tokio::io::duplex(64 * 1024);
        let (mut client_rd, mut client_wr) = tokio::io::split(client);
        let (_, _, out) = tokio::join!(
            async {
                let _ = client_wr.write_all(data).await;
                let _ = client_wr.shutdown().await;
            },
            connection::serve(server, &HANDSHAKE, &NoOperations, std::future::pending()),
            async {
                let mut out = Vec::new();
                let _ = client_rd.read_to_end(&mut out).await;
                out
            },
        );
        let mut r = out.as_slice();
        loop {
            match read_frame(&mut r).await {
                Ok(Some(reply)) => {
                    let v: serde_json::Value =
                        serde_json::from_slice(&reply).expect("reply is JSON");
                    assert_eq!(v["jsonrpc"], "2.0");
                    assert!(v.get("id").is_some(), "replies always carry an id");
                    assert!(v.get("error").is_some() || v.get("result").is_some());
                }
                Ok(None) => break,
                Err(e) => panic!("engine wrote a malformed frame: {e}"),
            }
        }
    });
});
