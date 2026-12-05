// Release builds on Windows run without a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod error;
mod logging;
mod redact;
mod spike_ipc;

use tauri::Manager;

/// The application configuration from `tauri.conf.json`, compiled into the binary.
fn context() -> tauri::Context<tauri::Wry> {
    tauri::generate_context!()
}

/// SPIKE T1.6d: the command handler, from tauri-specta with `ipc-specta`, otherwise Tauri's own.
#[cfg(feature = "ipc-specta")]
fn invoke_handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    // `Builder::invoke_handler(&self)` returns `impl Fn + 'static` in a 2024-edition crate, so the opaque type
    // captures the borrow of the builder and the builder must live for 'static: leaked once at start-up.
    let builder: &'static _ = Box::leak(Box::new(
        tauri_specta::Builder::<tauri::Wry>::new().commands(tauri_specta::collect_commands![
            logging::open_log_folder,
            spike_ipc::run_query,
            spike_ipc::spike_denied
        ]),
    ));
    builder.invoke_handler()
}

#[cfg(not(feature = "ipc-specta"))]
fn invoke_handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        logging::open_log_folder,
        spike_ipc::run_query,
        spike_ipc::spike_denied
    ]
}

/// Start-up after the logger is installed.
fn start(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    // The app database (MASTER.md §7.7) in the OS app-data directory, created or migrated at start.
    // If it cannot be opened, setup fails and the app does not start (KI-9); the reason is in the log file.
    let storage = noila_storage::Storage::open_in_dir(&app.path().app_data_dir()?)?;
    tracing::info!("opened the app database {}", storage.path().display());
    app.manage(storage);
    Ok(())
}

#[expect(
    clippy::expect_used,
    reason = "startup invariant: without a running event loop there is no application to fall back to"
)]
fn main() {
    tauri::Builder::default()
        // Restores the window size, position and maximized state of the last run (MASTER.md §4.1).
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .invoke_handler(invoke_handler())
        .setup(|app| {
            // First, so that the rest of start-up can log (MASTER.md §7.10).
            logging::init(app.handle());
            tracing::info!("Noila {} starting", app.package_info().version);
            start(app).inspect_err(|error| {
                tracing::error!("start-up failed: {}", error::chain(error.as_ref()));
            })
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
