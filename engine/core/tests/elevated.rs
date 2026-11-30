//! SR-11: an elevated engine refuses to start, exit code 4, and creates nothing (backlog E03-06).
//! Runs where the test itself is elevated: GitHub's Windows runners, or `sudo cargo test`.
//! Linux and macOS CI also run the engine binary under `sudo` (ci.yml).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{Home, wait_exit};
use veltrix_core::hardening::{ALLOW_ELEVATED_ENV, Privilege, current_privilege};

#[test]
fn an_elevated_engine_refuses_to_start() {
    if current_privilege().unwrap() != Privilege::Elevated {
        eprintln!("skipped: this test process isn't elevated");
        return;
    }
    let home = Home::new("elevated");
    let mut cmd = home.command();
    cmd.env_remove(ALLOW_ELEVATED_ENV);
    let (code, err) = wait_exit(cmd.spawn().unwrap());
    assert_eq!(code, 4, "{err}");
    assert!(err.contains("refusing to run as"), "{err}");
    assert!(!home.data().exists(), "nothing was created");
}
