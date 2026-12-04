// Release builds on Windows run without a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::Manager;

/// The application configuration from `tauri.conf.json`, compiled into the binary.
fn context() -> tauri::Context<tauri::Wry> {
    tauri::generate_context!()
}

#[expect(
    clippy::expect_used,
    reason = "startup invariant: without a running event loop there is no application to fall back to"
)]
fn main() {
    tauri::Builder::default()
        // Restores the window size, position and maximized state of the last run (MASTER.md §4.1).
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .setup(|app| {
            // The app database (MASTER.md §7.7) in the OS app-data directory, created or migrated at start.
            // If it cannot be opened, setup fails and the app does not start (KI-9).
            let storage = noila_storage::Storage::open_in_dir(&app.path().app_data_dir()?)?;
            app.manage(storage);
            Ok(())
        })
        .run(context())
        .expect("the Tauri application failed to start");
}

#[cfg(test)]
mod tests {
    use super::context;

    #[test]
    fn identifier_is_the_permanent_app_identifier() {
        // CLAUDE.md: APP_IDENTIFIER never changes after the first public release.
        assert_eq!(context().config().identifier, "dev.noiladb.noila");
    }

    #[test]
    fn product_name_is_noila() {
        assert_eq!(context().config().product_name.as_deref(), Some("Noila"));
    }

    #[test]
    fn single_main_window_is_titled_noila() {
        let context = context();
        let windows = &context.config().app.windows;
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].label, "main");
        assert_eq!(windows[0].title, "Noila");
    }

    #[test]
    fn main_window_turns_off_browser_shortcuts_and_zoom_keys() {
        // MASTER.md §4.1 native feel. WebView2 on Windows; the UI blocks the same keys on every platform.
        let context = context();
        let window = &context.config().app.windows[0];
        assert!(!window.browser_accelerator_keys);
        assert!(!window.zoom_hotkeys_enabled);
    }
}
