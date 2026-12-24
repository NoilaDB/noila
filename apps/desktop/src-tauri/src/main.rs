// Release builds on Windows run without a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod connections;
mod copy;
mod credentials;
mod edit;
mod error;
mod execute;
mod files;
mod ipc;
mod launch;
mod links;
mod logging;
mod redact;
mod sessions;
#[cfg(test)]
mod test_support;
mod tls;
mod transaction;
mod tunnel;
mod updater;

use std::time::Duration;

use tauri::{Manager, RunEvent};

/// The application configuration from `tauri.conf.json`, compiled into the binary.
fn context() -> tauri::Context<tauri::Wry> {
    tauri::generate_context!()
}

/// Start-up after the logger is installed.
fn start(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    // The app database (MASTER.md §7.7) in the OS app-data directory, created or migrated at start.
    // If it cannot be opened, setup fails and the app does not start (KI-9); the reason is in the log file.
    let app_data = app.path().app_data_dir()?;
    let storage = noila_storage::Storage::open_in_dir(&app_data)?;
    tracing::info!("opened the app database {}", storage.path().display());
    app.manage(storage);
    // Secrets (MASTER.md §7.8): the credential store is opened at its first use; the vault, where there is no store,
    // sits next to the app database.
    app.manage(credentials::Credentials::new(
        app_data.join(credentials::VAULT_FILE_NAME),
    ));
    app.manage(files::PendingKeys::default());
    // SSH tunnels (MASTER.md §7.9): host keys that the user trusts go to the app's own known_hosts file; the user's
    // OpenSSH file is read, never written (ADR-0022, ADR-0023).
    app.manage(tunnel::Tunnels::new(
        app_data.join(tunnel::KNOWN_HOSTS_FILE_NAME),
    ));
    // The session manager: each open connection's tunnel, metadata session and tab sessions (MASTER.md §7.2,
    // ADR-0025, ADR-0026).
    app.manage(sessions::Sessions::default());
    // The running executions of SQL, whose chunks of rows the webview acknowledges (MASTER.md §7.3, ADR-0029).
    app.manage(execute::Executions::default());
    Ok(())
}

#[expect(
    clippy::expect_used,
    reason = "startup invariant: without a running event loop there is no application to fall back to"
)]
fn main() {
    // Before anything can open a TLS connection (ADR-0006).
    tls::install_crypto_provider();
    tauri::Builder::default()
        // Restores the window size, position and maximized state of the last run (MASTER.md §4.1).
        .plugin(tauri_plugin_window_state::Builder::default().build())
        // In-app updates (MASTER.md §9.2): configured in tauri.conf.json, used only through updater.rs.
        .plugin(tauri_plugin_updater::Builder::new().build())
        // Native open dialogs (MASTER.md §4.1), used only through files.rs; the webview gets none of its commands.
        .plugin(tauri_plugin_dialog::init())
        .manage(updater::PendingUpdate::default())
        // The app's commands, from the same list as their TypeScript bindings (ADR-0007).
        .invoke_handler(ipc::invoke_handler())
        .setup(|app| {
            // First, so that the rest of start-up can log (MASTER.md §7.10).
            logging::init(app.handle());
            tracing::info!("Noila {} starting", app.package_info().version);
            start(app).inspect_err(|error| {
                tracing::error!("start-up failed: {}", error::chain(error.as_ref()));
            })
        })
        .build(context())
        .expect("the Tauri application failed to start")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                close_sessions(app);
            }
        });
}

/// How long quitting waits for the open connections to close (ADR-0026).
const CLOSE_SESSIONS_TIMEOUT: Duration = Duration::from_secs(3);

/// Closes every session and SSH tunnel when the app quits, so that servers see the connections end; a server that
/// does not answer in time is left to the operating system, which closes the sockets (MASTER.md §7.2, ADR-0026).
fn close_sessions(app: &tauri::AppHandle) {
    let Some(sessions) = app.try_state::<sessions::Sessions>() else {
        return;
    };
    // The time limit is made inside the runtime: a tokio timer needs one when it is created.
    let closed = tauri::async_runtime::block_on(async {
        tokio::time::timeout(CLOSE_SESSIONS_TIMEOUT, sessions.close_all()).await
    });
    match closed {
        Ok(()) => tracing::info!("closed every connection"),
        Err(_) => tracing::warn!(
            "closing the connections took longer than {} seconds; quitting anyway",
            CLOSE_SESSIONS_TIMEOUT.as_secs()
        ),
    }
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
