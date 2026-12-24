//! The commands the webview can call, and their TypeScript bindings (MASTER.md §7.6, ADR-0007).
//!
//! One list, [`builder`], gives both the command handler and the bindings in `apps/desktop/src/ipc/bindings.ts`.
//! The bindings are written by an explicit step, `pnpm ipc:bindings`, never at start-up. A test fails when the
//! committed file differs from a fresh export, so `pnpm check` catches a command or type that changed without
//! its bindings.

use tauri::Wry;
use tauri::ipc::Invoke;

use crate::{
    connections, copy, credentials, edit, execute, files, links, logging, sessions, transaction,
    tunnel, updater,
};

/// Every command the webview can call. A new command also needs its entry in `build.rs` and a permission in a
/// capability, and the bindings are regenerated.
fn builder() -> tauri_specta::Builder<Wry> {
    tauri_specta::Builder::<Wry>::new().commands(tauri_specta::collect_commands![
        logging::open_log_folder,
        links::open_external_link,
        updater::check_for_update,
        updater::install_update,
        updater::get_update_settings,
        updater::set_update_check_automatically,
        connections::list_connections,
        connections::create_connection,
        connections::update_connection,
        connections::clone_connection,
        connections::delete_connection,
        connections::create_connection_group,
        connections::rename_connection_group,
        connections::delete_connection_group,
        connections::test_connection,
        files::choose_certificate_file,
        files::choose_client_key,
        files::choose_ssh_key,
        files::discard_client_key,
        tunnel::trust_ssh_host_key,
        credentials::get_secret_store_status,
        credentials::create_vault,
        credentials::unlock_vault,
        sessions::open_connection,
        sessions::reconnect_connection,
        sessions::close_connection,
        sessions::open_tab_session,
        sessions::reconnect_tab_session,
        sessions::close_tab_session,
        sessions::list_databases,
        sessions::list_objects,
        sessions::describe_table,
        sessions::get_ddl,
        execute::execute,
        execute::browse_table,
        execute::acknowledge_rows,
        copy::cell_value,
        copy::copy_rows,
        edit::table_editing,
        edit::preview_edits,
        edit::apply_edits,
        transaction::begin_transaction,
        transaction::commit_transaction,
        transaction::rollback_transaction,
    ])
}

/// The command handler for [`tauri::Builder::invoke_handler`]. Called once, at start-up.
pub fn invoke_handler() -> impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static {
    // `invoke_handler(&self)` returns `impl Fn + 'static`, which in a 2024-edition crate captures the borrow of the
    // builder, so the builder must live for the whole run: it is leaked once (ADR-0007).
    let builder: &'static tauri_specta::Builder<Wry> = Box::leak(Box::new(builder()));
    builder.invoke_handler()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use specta_typescript::Typescript;

    use super::builder;

    /// Written above tauri-specta's own "do not edit" line.
    const HEADER: &str = "// Regenerate with `pnpm ipc:bindings` after changing a command or a type it uses (ADR-0007).";

    /// The committed bindings file.
    fn bindings_path() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/ipc/bindings.ts")
    }

    /// Writes the bindings to `path`. Fails if a command uses a type that cannot be exported as it is, such as a
    /// 64-bit integer without an explicit decision (ADR-0007 point 6).
    fn export(path: &Path) {
        builder()
            .export(Typescript::default().header(HEADER), path)
            .unwrap();
    }

    /// The drift check (ADR-0007 point 3).
    #[test]
    fn committed_bindings_match_a_fresh_export() {
        let fresh = tempfile::tempdir().unwrap();
        let fresh_path = fresh.path().join("bindings.ts");
        export(&fresh_path);
        let exported = std::fs::read_to_string(&fresh_path).unwrap();
        let committed = std::fs::read_to_string(bindings_path()).unwrap_or_default();
        assert!(
            committed == exported,
            "apps/desktop/src/ipc/bindings.ts is out of date: run `pnpm ipc:bindings` and commit the file"
        );
    }

    /// The main window may call each of the app's own commands and set its theme, and nothing else: no plugin
    /// command, such as the dialog plugin's, which only Rust uses (ADR-0021).
    #[test]
    fn the_webview_may_call_the_app_commands_and_no_plugin_command() {
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/main.json")).unwrap();
        let mut granted: Vec<&str> = capability["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|permission| permission.as_str().unwrap())
            .filter(|permission| *permission != "core:window:allow-set-theme")
            .collect();
        granted.sort_unstable();

        // The commands declared in build.rs, each as its permission.
        let build = include_str!("../build.rs");
        let list = &build[build.find("commands(&[").unwrap()..];
        let list = &list[..list.find("]").unwrap()];
        let mut declared: Vec<String> = list
            .split('"')
            .skip(1)
            .step_by(2)
            .map(|command| format!("allow-{}", command.replace('_', "-")))
            .collect();
        declared.sort_unstable();

        assert_eq!(granted, declared);
        assert_eq!(declared.len(), 44);
    }

    /// The export step, run by `pnpm ipc:bindings`. Ignored, so that a normal `cargo test` only checks the file.
    #[test]
    #[ignore = "writes apps/desktop/src/ipc/bindings.ts; run it with `pnpm ipc:bindings`"]
    fn export_bindings() {
        export(&bindings_path());
    }
}
