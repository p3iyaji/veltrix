//! External links (E09-03; threats T-UI-4 and T-UI-5).
//!
//! The page never navigates away and has no shell or opener permission. A link to the outside
//! world goes through the `open_external` command:
//!
//! 1. [`checked`] accepts `https:` URLs with a host and nothing else: no `http:`, `file:`,
//!    `javascript:` or custom schemes, and no `user:password@` part, which can make a link
//!    look like it goes to another site.
//! 2. The core shows the URL in a native dialog, as [`checked`] wrote it out: international
//!    host names in their ASCII (punycode) form, and anything unusual in the path or query
//!    percent-encoded, so the text can't hide where the link goes. The dialog takes its turn
//!    at the bridge's gate like a confirmation ([`crate::bridge::Bridge::open_link`]).
//! 3. Only after the user chooses **Open** does the OS open it in the default browser.

use serde_json::json;
use tauri::Url;
use veltrix_core::ipc::jsonrpc::RpcError;

/// The longest URL the core opens. Browsers take more, but no help or documentation link
/// needs it, and a dialog can't show it.
pub const MAX_URL_LEN: usize = 2048;

fn not_allowed(reason: &str, message: &str) -> RpcError {
    RpcError::veltrix("LINK_NOT_ALLOWED", message, json!({ "reason": reason }))
}

/// The URL to open, if it is one the core opens (see the module docs).
pub fn checked(raw: &str) -> Result<Url, RpcError> {
    if raw.len() > MAX_URL_LEN {
        return Err(not_allowed("too_long", "the link is too long to open"));
    }
    let url = Url::parse(raw.trim())
        .map_err(|_| not_allowed("invalid", "the link isn't a valid web address"))?;
    if url.scheme() != "https" {
        return Err(not_allowed(
            "scheme",
            "only secure web links (https:) can be opened",
        ));
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(not_allowed("no_host", "the link has no web site"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(not_allowed(
            "credentials",
            "links with a user name or password can't be opened",
        ));
    }
    if url.as_str().len() > MAX_URL_LEN {
        return Err(not_allowed("too_long", "the link is too long to open"));
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn reason(raw: &str) -> String {
        let e = checked(raw).unwrap_err();
        assert_eq!(e.data["code"], Value::from("LINK_NOT_ALLOWED"), "{raw}");
        e.data["details"]["reason"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }

    #[test]
    fn https_links_are_opened_as_written() {
        let url = checked("https://docs.example.org/guides/deploy?step=2#backups").unwrap();
        assert_eq!(
            url.as_str(),
            "https://docs.example.org/guides/deploy?step=2#backups"
        );
        assert_eq!(
            checked("  https://example.com  ").unwrap().as_str(),
            "https://example.com/"
        );
    }

    #[test]
    fn other_schemes_are_refused() {
        for raw in [
            "http://example.com",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vscode://file/etc/hosts",
            "ftp://example.com",
            "HTTPS:/",
            "mailto:someone@example.com",
        ] {
            let r = reason(raw);
            assert!(
                r == "scheme" || r == "invalid" || r == "no_host",
                "{raw}: {r}"
            );
        }
        assert_eq!(reason("not a url"), "invalid");
        assert_eq!(reason("/relative/path"), "invalid");
    }

    #[test]
    fn credentials_are_refused() {
        assert_eq!(
            reason("https://docs.example.org@evil.example/"),
            "credentials"
        );
        assert_eq!(reason("https://user:secret@example.com/"), "credentials");
    }

    #[test]
    fn long_links_are_refused() {
        let long = format!("https://example.com/{}", "a".repeat(MAX_URL_LEN));
        assert_eq!(reason(&long), "too_long");
        // Encoding can make a link longer than the page sent it.
        let grows = format!("https://example.com/{}x", " ".repeat(MAX_URL_LEN / 2));
        assert_eq!(reason(&grows), "too_long");
    }

    #[test]
    fn what_the_dialog_shows_is_plain_ascii() {
        // An international host as punycode; bidi controls and spaces percent-encoded.
        let url = checked("https://exämple.com/a\u{202e}gpj.exe?q=a b").unwrap();
        assert_eq!(
            url.as_str(),
            "https://xn--exmple-cua.com/a%E2%80%AEgpj.exe?q=a%20b"
        );
        assert!(url.as_str().is_ascii());
        assert!(!url.as_str().chars().any(char::is_control));
    }
}
