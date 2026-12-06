//! Signed self-update (FR-26, Engine Spec §3.7; E10-04).
//!
//! - **Where:** a fixed `updates` GitHub release holds one feed per channel, `stable.json` and
//!   `beta.json`, in Tauri's update format. Each points at the installers in that version's
//!   own release (owner decision 2026-12-06).
//! - **Trust:** every installer is signed offline by the owner with the update key (Ed25519;
//!   threat model §11.2, SR-20). The app accepts only signatures from the public key built into
//!   it, and requires the signature to name the version the feed announces
//!   (`requireSignedVersion`), so a tampered feed can't send an older, genuinely signed release.
//! - **No key, no updates:** release builds get the public key from `VELTRIX_UPDATE_PUBKEY` at
//!   compile time. Builds without it (development, pull requests) report updates as
//!   unavailable instead of checking.
//! - **Installing** downloads and verifies first, then lets the engine finish its jobs and exit
//!   (`engine.shutdown` with `drain`), installs, and restarts the app, which starts the new
//!   engine. The engine outlives the app, so it must stop first.
//!
//! The page gets no updater permission: it asks the core through `update_check` and
//! `update_install` (main.rs).

use tauri::Url;

/// The release update key's public half, built in at compile time (`None` without one).
pub const PUBKEY: Option<&str> = option_env!("VELTRIX_UPDATE_PUBKEY");

/// The repository whose `updates` release holds the feeds.
const FEED_BASE: &str = "https://github.com/p3iyaji/veltrix/releases/download/updates";

/// The channels a user can choose (the `update_channel` setting).
pub const CHANNELS: &[&str] = &["stable", "beta"];

/// The public key, if this copy can update itself: the build has a usable key, and on Linux
/// it runs as an AppImage (the AppImage runtime sets `APPIMAGE`). A `.deb` or `.rpm` install
/// is updated as a package, not replaced by an AppImage.
pub fn pubkey() -> Option<&'static str> {
    let key = PUBKEY.map(str::trim).filter(|k| !k.is_empty())?;
    self_updating(
        cfg!(target_os = "linux"),
        std::env::var_os("APPIMAGE").is_some(),
    )
    .then_some(key)
}

/// Whether this kind of install replaces itself: everywhere but Linux, and on Linux only as an
/// AppImage.
fn self_updating(linux: bool, appimage: bool) -> bool {
    !linux || appimage
}

/// The feed for `channel`, or `None` for a channel that doesn't exist.
pub fn feed_url(channel: &str) -> Option<Url> {
    if !CHANNELS.contains(&channel) {
        return None;
    }
    Url::parse(&format!("{FEED_BASE}/{channel}.json")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_channel_has_its_feed_on_github() {
        assert_eq!(
            feed_url("stable").unwrap().as_str(),
            "https://github.com/p3iyaji/veltrix/releases/download/updates/stable.json"
        );
        assert_eq!(
            feed_url("beta").unwrap().as_str(),
            "https://github.com/p3iyaji/veltrix/releases/download/updates/beta.json"
        );
        for bad in ["", "nightly", "../stable", "stable.json"] {
            assert!(feed_url(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn linux_packages_update_through_the_package_manager() {
        assert!(self_updating(false, false));
        assert!(self_updating(true, true));
        assert!(!self_updating(true, false));
    }

    #[test]
    fn feeds_are_https() {
        for c in CHANNELS {
            assert_eq!(feed_url(c).unwrap().scheme(), "https");
        }
    }
}
