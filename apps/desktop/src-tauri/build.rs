fn main() {
    // Every command needs its own permission. Nothing is callable unless a capability names it.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&["connect", "office", "notify", "unread"]))).expect("build the desktop app");
}
