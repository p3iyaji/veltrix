//! Generates the Tauri context and the permissions for the app's own commands.

fn main() {
    // Every app command needs a permission, granted per window in capabilities/ (E04-10).
    let attributes =
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
            "engine_status",
            "engine_restart",
            "device_auth_status",
            "engine_call",
            "events_subscribe",
            "events_unsubscribe",
            "open_external",
            "export_audit",
            "export_log",
            "export_sbom",
            "import_server_key",
            "pick_folder",
            "update_check",
            "update_install",
        ]));
    if let Err(e) = tauri_build::try_build(attributes) {
        panic!("tauri-build failed: {e:#}");
    }
}
