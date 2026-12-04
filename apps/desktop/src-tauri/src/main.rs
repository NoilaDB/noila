// Release builds on Windows run without a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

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
}
