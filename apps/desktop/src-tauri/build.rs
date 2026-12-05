fn main() {
    // Declaring the app's own commands makes each of them need a permission in a capability, as the plugins'
    // commands do: `allow-open-log-folder` in capabilities/main.json (MASTER.md §7.6, ADR-0012).
    let attributes =
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
            "open_log_folder",
            "run_query",
            "spike_denied",
        ]));
    if let Err(error) = tauri_build::try_build(attributes) {
        panic!("tauri-build failed: {error:#}");
    }
}
