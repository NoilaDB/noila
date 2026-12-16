use noila_core::{
    ColumnDefault, ColumnDescription, ForeignKeyDescription, IndexDescription, IndexPart,
    ObjectKind, TableDescription, TableRef,
};
use serde_json::json;

use super::{
    ObjectKindName, OpenOutcome, ServerSummary, TabSession, TabSessionOutcome, TableStructure,
};
use crate::tunnel::HostKeyPrompt;

fn server() -> ServerSummary {
    ServerSummary {
        server: "MariaDB".to_owned(),
        version: "11.8.10".to_owned(),
        session_time_zone: "SYSTEM".to_owned(),
    }
}

fn prompt() -> HostKeyPrompt {
    HostKeyPrompt {
        token: "token".to_owned(),
        server: "ssh.example.test:22".to_owned(),
        key_type: "ssh-ed25519".to_owned(),
        fingerprint: "SHA256:abc".to_owned(),
        known_types: Vec::new(),
    }
}

#[test]
fn outcomes_reach_the_webview_tagged_by_kind() {
    assert_eq!(
        serde_json::to_value(OpenOutcome::Opened { server: server() }).unwrap(),
        json!({"kind": "opened", "server": {"server": "MariaDB", "version": "11.8.10", "sessionTimeZone": "SYSTEM"}})
    );
    assert_eq!(
        serde_json::to_value(TabSessionOutcome::Opened(TabSession {
            session_id: "tab-1".to_owned(),
            server: server(),
        }))
        .unwrap(),
        json!({
            "kind": "opened",
            "sessionId": "tab-1",
            "server": {"server": "MariaDB", "version": "11.8.10", "sessionTimeZone": "SYSTEM"},
        })
    );
    let unknown =
        serde_json::to_value(TabSessionOutcome::UnknownHostKey { prompt: prompt() }).unwrap();
    assert_eq!(unknown["kind"], json!("unknownHostKey"));
    assert_eq!(unknown["prompt"]["fingerprint"], json!("SHA256:abc"));
}

#[test]
fn kinds_map_to_the_core_kinds_and_have_camel_case_names() {
    for (name, kind, wire) in [
        (ObjectKindName::Table, ObjectKind::Table, "table"),
        (ObjectKindName::View, ObjectKind::View, "view"),
        (
            ObjectKindName::Procedure,
            ObjectKind::Procedure,
            "procedure",
        ),
        (ObjectKindName::Function, ObjectKind::Function, "function"),
        (ObjectKindName::Trigger, ObjectKind::Trigger, "trigger"),
        (ObjectKindName::Event, ObjectKind::Event, "event"),
    ] {
        assert_eq!(ObjectKind::from(name), kind);
        assert_eq!(serde_json::to_value(name).unwrap(), json!(wire));
        assert_eq!(
            serde_json::from_value::<ObjectKindName>(json!(wire)).unwrap(),
            name
        );
    }
}

#[test]
fn a_table_description_reaches_the_webview_with_every_field() {
    let description = TableDescription {
        columns: vec![
            ColumnDescription {
                name: "id".to_owned(),
                data_type: "int unsigned".to_owned(),
                nullable: false,
                default: None,
                auto_increment: true,
                generated: false,
            },
            ColumnDescription {
                name: "note".to_owned(),
                data_type: "varchar(20)".to_owned(),
                nullable: true,
                default: Some(ColumnDefault::Null),
                auto_increment: false,
                generated: false,
            },
            ColumnDescription {
                name: "status".to_owned(),
                data_type: "varchar(10)".to_owned(),
                nullable: false,
                default: Some(ColumnDefault::Value("it's".to_owned())),
                auto_increment: false,
                generated: false,
            },
            ColumnDescription {
                name: "created_at".to_owned(),
                data_type: "timestamp".to_owned(),
                nullable: false,
                default: Some(ColumnDefault::Expression("CURRENT_TIMESTAMP".to_owned())),
                auto_increment: false,
                generated: true,
            },
        ],
        indexes: vec![IndexDescription {
            name: "customers_name".to_owned(),
            parts: vec![
                IndexPart::Column {
                    name: "name".to_owned(),
                    prefix_length: Some(10),
                    descending: false,
                },
                IndexPart::Expression {
                    sql: "lower(`email`)".to_owned(),
                    descending: true,
                },
            ],
            unique: true,
            primary: false,
        }],
        foreign_keys: vec![ForeignKeyDescription {
            name: "orders_customer".to_owned(),
            columns: vec!["customer_id".to_owned()],
            referenced_table: TableRef {
                database: "noila_meta".to_owned(),
                name: "customers".to_owned(),
            },
            referenced_columns: vec!["id".to_owned()],
        }],
    };
    let wire = serde_json::to_value(TableStructure::from(description)).unwrap();
    assert_eq!(
        wire,
        json!({
            "columns": [
                {"name": "id", "dataType": "int unsigned", "nullable": false, "default": null,
                 "autoIncrement": true, "generated": false},
                {"name": "note", "dataType": "varchar(20)", "nullable": true, "default": {"kind": "null"},
                 "autoIncrement": false, "generated": false},
                {"name": "status", "dataType": "varchar(10)", "nullable": false,
                 "default": {"kind": "value", "text": "it's"}, "autoIncrement": false, "generated": false},
                {"name": "created_at", "dataType": "timestamp", "nullable": false,
                 "default": {"kind": "expression", "sql": "CURRENT_TIMESTAMP"},
                 "autoIncrement": false, "generated": true},
            ],
            "indexes": [{
                "name": "customers_name",
                "parts": [
                    {"kind": "column", "name": "name", "prefixLength": 10, "descending": false},
                    {"kind": "expression", "sql": "lower(`email`)", "descending": true},
                ],
                "unique": true,
                "primary": false,
            }],
            "foreignKeys": [{
                "name": "orders_customer",
                "columns": ["customer_id"],
                "referencedDatabase": "noila_meta",
                "referencedTable": "customers",
                "referencedColumns": ["id"],
            }],
        })
    );
}
