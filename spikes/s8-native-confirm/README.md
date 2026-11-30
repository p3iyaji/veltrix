# Spike S8: native confirmation + device authentication (Tauri)

A Tauri 2 app whose webview can only *start* a high-risk operation. The Rust core shows a
native dialog with engine-supplied text (the page's text is ignored), then asks for device
authentication via robius-authentication (Touch ID / password on macOS). The page runs attack
checks on load (direct confirm call, dialog plugin calls) and offers manual tests, including
a stacking test (second request must get CONFIRM_PENDING).

```sh
cargo build --release
S8_OUT=/tmp/s8.jsonl ./target/release/spike-s8-native-confirm      # interactive
S8_AUTOSTACK=1 S8_OUT=/tmp/s8.jsonl ./target/release/spike-s8-native-confirm   # stacking check
```
Pinned to Tauri 2.12.x: 2.13.0 conflicts with tauri-plugin-dialog 2.8.4 (gtk-sys).
