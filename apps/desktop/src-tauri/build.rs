fn main() {
    // Declaring the app's own commands makes each of them need a permission in a capability, as the plugins'
    // commands do: `allow-open-log-folder` and the others in capabilities/main.json (MASTER.md §7.6, ADR-0012).
    let attributes =
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
            "open_log_folder",
            "open_external_link",
            "check_for_update",
            "install_update",
            "get_update_settings",
            "set_update_check_automatically",
            "list_connections",
            "create_connection",
            "update_connection",
            "clone_connection",
            "delete_connection",
            "create_connection_group",
            "rename_connection_group",
            "delete_connection_group",
            "test_connection",
            "choose_certificate_file",
            "choose_client_key",
            "choose_ssh_key",
            "discard_client_key",
            "trust_ssh_host_key",
            "get_secret_store_status",
            "create_vault",
            "unlock_vault",
            "open_connection",
            "reconnect_connection",
            "close_connection",
            "open_tab_session",
            "reconnect_tab_session",
            "close_tab_session",
            "list_databases",
            "list_objects",
            "describe_table",
            "get_ddl",
            "execute",
            "browse_table",
            "acknowledge_rows",
            "cell_value",
            "copy_rows",
            "table_editing",
            "preview_edits",
            "apply_edits",
            "begin_transaction",
            "commit_transaction",
            "rollback_transaction",
        ]));
    if let Err(error) = tauri_build::try_build(attributes) {
        panic!("tauri-build failed: {error:#}");
    }
}
