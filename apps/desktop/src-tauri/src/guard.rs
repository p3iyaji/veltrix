//! Keeps the main window on the app's own content (PRD §18.2, threat T-UI-4; backlog E04-10).
//!
//! The window is created here rather than from `tauri.conf.json` (`"create": false`) so it gets
//! two guards that configuration can't express:
//!
//! - **Navigation** is allowed only within the app's own origin: `tauri://localhost` (macOS,
//!   Linux) or `http(s)://tauri.localhost` (Windows), plus the Vite dev server in debug builds.
//!   Anything else (a link in rendered content, a redirect, `file:`, custom schemes) is
//!   refused. Opening `https:` links in the system browser, after showing the URL, comes with
//!   the first UI that renders links (SR-01; owner decision, 2026-11-30).
//! - **New windows** (`window.open`, `target="_blank"`) are always refused.
//!
//! The rest of the hardening is configuration, checked by the tests below: a strict CSP (no
//! inline scripts or styles, no `eval`, no remote origins), a frozen prototype, one
//! capability for the main window with only the app's commands, and no plugin permissions.

use tauri::webview::NewWindowResponse;
use tauri::{App, Url, WebviewWindowBuilder};

/// The Vite dev server (`build.devUrl`), allowed in debug builds only.
#[cfg(debug_assertions)]
const DEV_ORIGIN: (&str, &str, Option<u16>) = ("http", "localhost", Some(1420));

/// Whether the main window may show `url`.
pub fn allowed(url: &Url) -> bool {
    let host = url.host_str();
    let app_origin = match url.scheme() {
        "tauri" => host == Some("localhost"),
        "http" | "https" => host == Some("tauri.localhost") && url.port().is_none(),
        _ => false,
    };
    #[cfg(debug_assertions)]
    let app_origin =
        app_origin || (url.scheme(), host.unwrap_or_default(), url.port()) == DEV_ORIGIN;
    app_origin
}

/// Creates the main window from its configuration, with the navigation and new-window guards.
pub fn create_main_window(app: &App) -> tauri::Result<()> {
    let Some(config) = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")
        .cloned()
    else {
        return Err(tauri::Error::WindowNotFound);
    };
    WebviewWindowBuilder::from_config(app.handle(), &config)?
        .on_navigation(|url| {
            let ok = allowed(url);
            if !ok {
                eprintln!("veltrix: navigation to {url} blocked");
            }
            ok
        })
        .on_new_window(|url, _| {
            eprintln!("veltrix: new window for {url} blocked");
            NewWindowResponse::Deny
        })
        .build()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap_or_else(|e| panic!("{s}: {e}"))
    }

    #[test]
    fn only_the_apps_own_origin_is_allowed() {
        for ok in [
            "tauri://localhost/",
            "tauri://localhost/index.html#/projects",
            "http://tauri.localhost/",
            "https://tauri.localhost/assets/index.js",
        ] {
            assert!(allowed(&url(ok)), "{ok}");
        }
        for blocked in [
            "https://example.com/",
            "http://localhost:8080/",
            "https://tauri.localhost.evil.com/",
            "http://tauri.localhost:8080/",
            "tauri://evil/",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vscode://open?file=/x",
            "ssh://root@server/",
        ] {
            assert!(!allowed(&url(blocked)), "{blocked}");
        }
    }

    #[test]
    fn the_dev_server_is_allowed_in_debug_builds_only() {
        assert_eq!(
            allowed(&url("http://localhost:1420/")),
            cfg!(debug_assertions)
        );
        assert!(!allowed(&url("http://localhost:1421/")));
    }

    fn config() -> Value {
        serde_json::from_str(include_str!("../tauri.conf.json")).unwrap_or_default()
    }

    fn directives(csp: &str) -> Vec<(String, Vec<String>)> {
        csp.split(';')
            .filter_map(|d| {
                let mut parts = d.split_whitespace();
                let name = parts.next()?.to_owned();
                Some((name, parts.map(str::to_owned).collect()))
            })
            .collect()
    }

    #[test]
    fn the_production_csp_is_strict() {
        let csp = config()["app"]["security"]["csp"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let d = directives(&csp);
        let get = |n: &str| {
            d.iter()
                .find(|(k, _)| k == n)
                .map(|(_, v)| v.clone())
                .unwrap_or_else(|| panic!("CSP lacks {n}"))
        };
        for (name, sources) in &d {
            for s in sources {
                assert!(!s.contains("unsafe"), "{name} {s}");
                assert!(
                    s != "*" && !s.starts_with("https:") && s != "http:",
                    "{name} {s}"
                );
                if s.starts_with("http://") {
                    assert_eq!(s, "http://ipc.localhost", "remote origin in {name}");
                }
            }
        }
        assert_eq!(get("default-src"), ["'self'"]);
        assert_eq!(get("script-src"), ["'self'"]);
        assert_eq!(get("style-src"), ["'self'"]);
        for n in ["object-src", "base-uri", "form-action", "frame-ancestors"] {
            assert_eq!(get(n), ["'none'"], "{n}");
        }
    }

    #[test]
    fn the_window_and_its_capability_are_locked_down() {
        let c = config();
        assert_eq!(c["app"]["security"]["freezePrototype"], true);
        assert_ne!(c["app"]["withGlobalTauri"], true);
        assert!(c["app"]["security"]["dangerousDisableAssetCspModification"].is_null());
        assert!(c["app"]["security"]["assetProtocol"]["enable"] != true);
        let windows = c["app"]["windows"].as_array().cloned().unwrap_or_default();
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0]["label"], "main");
        assert_eq!(windows[0]["create"], false, "created by create_main_window");

        // One capability, for the main window, with only the app's commands and event listening.
        let caps: Vec<_> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/capabilities"))
            .map(|d| d.filter_map(Result::ok).map(|e| e.file_name()).collect())
            .unwrap_or_default();
        assert_eq!(caps, ["default.json"]);
        let cap: Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap_or_default();
        assert_eq!(cap["windows"], serde_json::json!(["main"]));
        assert!(
            cap.get("remote").is_none(),
            "no remote URLs get capabilities"
        );
        let perms: Vec<&str> = cap["permissions"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        assert_eq!(
            perms,
            [
                "core:event:allow-listen",
                "core:event:allow-unlisten",
                "allow-engine-status",
                "allow-engine-restart",
                "allow-device-auth-status",
                "allow-engine-call",
                "allow-events-subscribe",
                "allow-events-unsubscribe",
                "allow-open-external",
                "allow-export-audit",
                "allow-export-log",
                "allow-export-sbom",
                "allow-import-server-key",
                "allow-pick-folder",
                "allow-update-check",
                "allow-update-install"
            ]
        );
    }
}
