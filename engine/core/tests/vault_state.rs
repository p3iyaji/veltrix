//! The vault at engine start (Engine Spec §10.4; backlog E05-04): created on first start, kept
//! across restarts, and reported unavailable, never recreated, when its key is gone.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{Home, call, connect, hello, start_engine, token_of};
use serde_json::{Value, json};

async fn vault_status(home: &Home, endpoint: &str) -> Value {
    let mut c = connect(endpoint).await;
    hello(&mut c, &token_of(home), "desktop").await;
    call(&mut c, 1, "engine.status", json!({})).await["result"]["vault"].clone()
}

fn stop(engine: &mut common::Engine) {
    #[cfg(unix)]
    {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &engine.0.id().to_string()])
            .status();
        assert_eq!(common::wait_engine_exit(engine, 10), Some(0));
    }
    #[cfg(windows)]
    {
        let _ = engine.0.kill();
        let _ = engine.0.wait();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_vault_survives_restarts_and_a_lost_key_is_reported() {
    let home = Home::new("vault");
    let (mut engine, endpoint) = start_engine(&home);
    assert_eq!(
        vault_status(&home, &endpoint).await,
        json!({"state": "ready", "missing_values": 0})
    );
    assert!(home.data().join("vault.db").exists());
    stop(&mut engine);

    // Same key: still ready.
    let (mut engine, endpoint) = start_engine(&home);
    assert_eq!(vault_status(&home, &endpoint).await["state"], "ready");
    stop(&mut engine);

    // The key is gone (a reset keychain): reported, the engine still serves, nothing recreated.
    std::fs::remove_file(home.data().join("test-vault.key")).unwrap();
    let vault_before = std::fs::read(home.data().join("vault.db")).unwrap();
    let (mut engine, endpoint) = start_engine(&home);
    let status = vault_status(&home, &endpoint).await;
    assert_eq!(status["state"], "unavailable", "{status}");
    assert_eq!(status["code"], "VAULT_KEYCHAIN_UNAVAILABLE");
    assert!(
        !home.data().join("test-vault.key").exists(),
        "no new key was made over the existing vault"
    );
    stop(&mut engine);
    let vault_after = std::fs::read(home.data().join("vault.db")).unwrap();
    assert_eq!(vault_before.len(), vault_after.len());
}
