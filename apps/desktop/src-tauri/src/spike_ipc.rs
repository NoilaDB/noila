//! SPIKE T1.6d (spike branch only): shapes that later commands will have, for comparing the two IPC type
//! generators. Nothing here connects to a database; `run_query` sends made-up events.
//!
//! The same Rust types derive `specta::Type` (feature `ipc-specta`) and `ts_rs::TS` (feature `ipc-ts-rs`).

use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;

use crate::error::CommandError;

/// The kind of server. A unit-only enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ipc-specta", derive(specta::Type))]
#[cfg_attr(feature = "ipc-ts-rs", derive(ts_rs::TS))]
pub enum ServerFlavor {
    Mysql,
    Mariadb,
}

/// Options sent by the UI: optional fields, a `u64`, a default and an enum.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ipc-specta", derive(specta::Type))]
#[cfg_attr(feature = "ipc-ts-rs", derive(ts_rs::TS))]
pub struct QueryOptions {
    pub row_limit: Option<u32>,
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub read_only: bool,
    pub flavor: ServerFlavor,
}

/// A result column.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ipc-specta", derive(specta::Type))]
#[cfg_attr(feature = "ipc-ts-rs", derive(ts_rs::TS))]
pub struct Column {
    pub name: String,
    pub type_name: String,
    pub nullable: bool,
}

/// One cell: `null`, text, a signed 64-bit number or bytes. Untagged, so `Null` is JSON `null`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
#[cfg_attr(feature = "ipc-specta", derive(specta::Type))]
#[cfg_attr(feature = "ipc-ts-rs", derive(ts_rs::TS))]
pub enum Cell {
    Null,
    Text(String),
    Int(i64),
    Bytes { hex: String },
}

/// The events of a running query, sent over a `Channel`. Internally tagged by `kind`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "ipc-specta", derive(specta::Type))]
#[cfg_attr(feature = "ipc-ts-rs", derive(ts_rs::TS))]
pub enum QueryEvent {
    Columns {
        columns: Vec<Column>,
    },
    Rows {
        rows: Vec<Vec<Cell>>,
    },
    Done {
        rows_affected: u64,
        warnings: u16,
        elapsed_ms: u32,
    },
    Failed {
        error: CommandError,
    },
}

/// The ID of a running query. A newtype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ipc-specta", derive(specta::Type))]
#[cfg_attr(feature = "ipc-ts-rs", derive(ts_rs::TS))]
pub struct QueryId(pub u32);

/// Sample values, serialized by `serde_json` for the TypeScript checks.
pub fn sample_events() -> Vec<QueryEvent> {
    vec![
        QueryEvent::Columns {
            columns: vec![
                Column {
                    name: "id".to_owned(),
                    type_name: "BIGINT UNSIGNED".to_owned(),
                    nullable: false,
                },
                Column {
                    name: "note".to_owned(),
                    type_name: "TEXT".to_owned(),
                    nullable: true,
                },
            ],
        },
        QueryEvent::Rows {
            rows: vec![
                vec![Cell::Int(1), Cell::Text("first".to_owned())],
                vec![Cell::Int(i64::MAX), Cell::Null],
                vec![
                    Cell::Int(-3),
                    Cell::Bytes {
                        hex: "00ff".to_owned(),
                    },
                ],
            ],
        },
        QueryEvent::Done {
            rows_affected: u64::MAX,
            warnings: 1,
            elapsed_ms: 12,
        },
        QueryEvent::Failed {
            error: CommandError::new("QUERY_FAILED", "The query failed.")
                .with_detail("syntax error"),
        },
        QueryEvent::Failed {
            error: CommandError::new("QUERY_EMPTY", "The query is empty."),
        },
    ]
}

/// Runs a made-up query: sends columns, rows and the end over `on_event`, then returns its ID.
#[tauri::command]
#[cfg_attr(feature = "ipc-specta", specta::specta)]
pub async fn run_query(
    sql: String,
    options: QueryOptions,
    on_event: Channel<QueryEvent>,
) -> Result<QueryId, CommandError> {
    if sql.trim().is_empty() {
        return Err(CommandError::new("QUERY_EMPTY", "The query is empty."));
    }
    tracing::info!("spike run_query with {options:?}");
    for event in sample_events().into_iter().take(3) {
        on_event.send(event).map_err(|error| {
            CommandError::new("CHANNEL_CLOSED", "The result channel was closed.")
                .with_detail(error.to_string())
        })?;
    }
    Ok(QueryId(7))
}

/// Declared in the app manifest but not granted to the window, so the ACL refuses it.
#[tauri::command]
#[cfg_attr(feature = "ipc-specta", specta::specta)]
pub fn spike_denied() -> Result<(), CommandError> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{QueryOptions, ServerFlavor, sample_events};

    /// Writes the serde output of the samples as TypeScript constants for `tsc` to check against each
    /// generator's types.
    fn samples_ts(imports: &str) -> String {
        let events = serde_json::to_string_pretty(&sample_events()).unwrap();
        let id = serde_json::to_string(&super::QueryId(7)).unwrap();
        format!(
            "// Generated by the spike test from serde_json output. Do not edit.\n\
             {imports}\n\n\
             export const events = {events} satisfies QueryEvent[];\n\n\
             export const id = {id} satisfies QueryId;\n"
        )
    }

    #[test]
    fn options_from_the_ui_deserialize_with_and_without_optional_fields() {
        let minimal: QueryOptions = serde_json::from_str(r#"{"flavor":"mysql"}"#).unwrap();
        assert_eq!(
            minimal,
            QueryOptions {
                row_limit: None,
                timeout_ms: None,
                read_only: false,
                flavor: ServerFlavor::Mysql,
            }
        );
        let nulls: QueryOptions = serde_json::from_str(
            r#"{"rowLimit":null,"timeoutMs":null,"readOnly":true,"flavor":"mariadb"}"#,
        )
        .unwrap();
        assert!(nulls.read_only);
    }

    #[test]
    fn writes_the_samples() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/ipc/spike");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("samples.specta.ts"),
            samples_ts(
                "import type { QueryEvent_Serialize as QueryEvent, QueryId } from \"../generated/specta\";",
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("samples.ts-rs.ts"),
            samples_ts(
                "import type { QueryEvent } from \"../generated/ts-rs/QueryEvent\";\n\
                 import type { QueryId } from \"../generated/ts-rs/QueryId\";",
            ),
        )
        .unwrap();
    }

    #[cfg(any(feature = "ipc-specta", feature = "ipc-ts-rs"))]
    fn generated_dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/ipc/generated")
    }

    /// The files in `dir` with their contents, sorted by name.
    #[cfg(feature = "ipc-ts-rs")]
    fn files(dir: &std::path::Path) -> Vec<(std::ffi::OsString, String)> {
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                (
                    entry.file_name(),
                    std::fs::read_to_string(entry.path()).unwrap(),
                )
            })
            .collect();
        files.sort();
        files
    }

    #[cfg(feature = "ipc-specta")]
    fn builder() -> tauri_specta::Builder<tauri::Wry> {
        tauri_specta::Builder::<tauri::Wry>::new().commands(tauri_specta::collect_commands![
            crate::logging::open_log_folder,
            super::run_query,
            super::spike_denied
        ])
    }

    /// The drift check: the committed bindings equal a fresh export.
    #[cfg(feature = "ipc-specta")]
    #[test]
    fn specta_bindings_are_current() {
        use specta_typescript::Typescript;

        let fresh = tempfile::tempdir().unwrap();
        builder()
            .dangerously_cast_bigints_to_number()
            .export(Typescript::default(), fresh.path().join("specta.ts"))
            .unwrap();
        let committed = std::fs::read_to_string(generated_dir().join("specta.ts")).unwrap();
        let exported = std::fs::read_to_string(fresh.path().join("specta.ts")).unwrap();
        assert!(
            committed == exported,
            "specta.ts is out of date; run the export test"
        );
    }

    /// The drift check: the committed bindings equal a fresh export.
    #[cfg(feature = "ipc-ts-rs")]
    #[test]
    fn ts_rs_bindings_are_current() {
        let fresh = tempfile::tempdir().unwrap();
        export_ts_rs(fresh.path());
        assert!(
            files(&generated_dir().join("ts-rs")) == files(fresh.path()),
            "the ts-rs files are out of date; run the export test"
        );
    }

    #[cfg(feature = "ipc-ts-rs")]
    fn export_ts_rs(out: &std::path::Path) {
        use ts_rs::{Config, TS};

        // Configured: 64-bit integers as `number`, the JSON value serde_json writes (default: `bigint`).
        let cfg = Config::new().with_out_dir(out).with_large_int("number");
        super::QueryEvent::export_all(&cfg).unwrap();
        super::QueryOptions::export_all(&cfg).unwrap();
        super::QueryId::export_all(&cfg).unwrap();
        crate::error::CommandError::export_all(&cfg).unwrap();
    }

    #[cfg(feature = "ipc-specta")]
    #[test]
    fn export_specta_bindings() {
        use specta_typescript::Typescript;

        let out = generated_dir();
        std::fs::create_dir_all(&out).unwrap();
        // The default refuses i64 and u64 (finding); the JSON on the wire is a JavaScript number.
        let refused = builder()
            .export(Typescript::default(), out.join("specta-default.ts"))
            .unwrap_err();
        assert!(refused.to_string().contains("BigInt"), "{refused}");
        builder()
            .dangerously_cast_bigints_to_number()
            .export(Typescript::default(), out.join("specta.ts"))
            .unwrap();
        // Errors returned in a status-tagged object instead of thrown.
        builder()
            .dangerously_cast_bigints_to_number()
            .error_handling(tauri_specta::ErrorHandlingMode::Result)
            .export(Typescript::default(), out.join("specta-result-mode.ts"))
            .unwrap();
        // One type per Rust type instead of the serialize and deserialize phases.
        builder()
            .dangerously_cast_bigints_to_number()
            .disable_serde_phases()
            .export(Typescript::default(), out.join("specta-unified.ts"))
            .unwrap();
    }

    #[cfg(feature = "ipc-ts-rs")]
    #[test]
    fn export_ts_rs_bindings() {
        export_ts_rs(&generated_dir().join("ts-rs"));
    }
}
