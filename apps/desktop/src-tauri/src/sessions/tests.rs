use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use noila_core::{
    CancelHandle, CancelQuery, ColumnDefault, ColumnDescription, DatabaseInfo, DbError, DbSession,
    ExecOptions, ExecSummary, ForeignKeyDescription, IndexDescription, IndexPart, ObjectInfo,
    ObjectKind, ObjectRef, ResultSink, Scope, ServerFlavor, ServerInfo, ServerVersion,
    TableDescription, TableRef, TxMode,
};
use serde_json::json;

use super::{ObjectKindName, OpenOutcome, OpenSession, ServerSummary, Sessions, TableStructure};
use crate::error::CommandError;
use crate::tunnel::HostKeyPrompt;

struct NoCancel;

#[async_trait]
impl CancelQuery for NoCancel {
    async fn cancel(&self) -> Result<(), DbError> {
        unsupported()
    }
}

/// A session that answers `list_databases` and records that it was closed.
struct FakeSession {
    closed: Arc<AtomicBool>,
}

fn unsupported<T>() -> Result<T, DbError> {
    Err(DbError::NotSupportedYet {
        operation: "this fake",
    })
}

#[async_trait]
impl DbSession for FakeSession {
    async fn server_info(&mut self) -> Result<ServerInfo, DbError> {
        Ok(ServerInfo {
            flavor: ServerFlavor::MySql,
            version: ServerVersion::new(8, 4, 3),
            version_text: "8.4.3".to_owned(),
            session_time_zone: "+00:00".to_owned(),
        })
    }

    async fn list_databases(&mut self) -> Result<Vec<DatabaseInfo>, DbError> {
        Ok(vec![DatabaseInfo {
            name: "noila_fixture".to_owned(),
            system: false,
        }])
    }

    async fn list_objects(
        &mut self,
        _scope: &Scope,
        _kind: ObjectKind,
    ) -> Result<Vec<ObjectInfo>, DbError> {
        unsupported()
    }

    async fn describe_table(&mut self, _table: &TableRef) -> Result<TableDescription, DbError> {
        unsupported()
    }

    async fn get_ddl(&mut self, _object: &ObjectRef) -> Result<String, DbError> {
        unsupported()
    }

    async fn execute_stream(
        &mut self,
        _sql: &str,
        _options: ExecOptions,
        _sink: &mut dyn ResultSink,
    ) -> Result<ExecSummary, DbError> {
        unsupported()
    }

    async fn begin(&mut self, _mode: TxMode) -> Result<(), DbError> {
        unsupported()
    }

    async fn commit(&mut self) -> Result<(), DbError> {
        unsupported()
    }

    async fn rollback(&mut self) -> Result<(), DbError> {
        unsupported()
    }

    fn cancel_handle(&self) -> CancelHandle {
        CancelHandle::new(NoCancel)
    }

    async fn close(self: Box<Self>) -> Result<(), DbError> {
        self.closed.store(true, Ordering::SeqCst);
        Ok(())
    }
}

fn server() -> ServerSummary {
    ServerSummary {
        server: "MySQL".to_owned(),
        version: "8.4.3".to_owned(),
    }
}

/// An open session whose closing sets `closed`.
fn open_session(closed: &Arc<AtomicBool>) -> OpenSession {
    OpenSession::new(
        Box::new(FakeSession {
            closed: closed.clone(),
        }),
        None,
        server(),
    )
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

async fn databases(sessions: &Sessions, id: &str) -> Result<Vec<String>, CommandError> {
    let mut locked = sessions.lock(id).await?;
    let databases = locked.session().list_databases().await.unwrap();
    Ok(databases
        .into_iter()
        .map(|database| database.name)
        .collect())
}

#[tokio::test]
async fn a_connection_that_was_never_opened_is_not_open() {
    let sessions = Sessions::default();
    let error = databases(&sessions, "c1").await.unwrap_err();
    assert_eq!(error.code, "CONNECTION_NOT_OPEN");
    assert!(!sessions.is_open("c1").await);
    // Closing it does nothing.
    sessions.close("c1").await;
}

#[tokio::test]
async fn opening_connects_once_and_later_opens_return_the_same_server() {
    let sessions = Sessions::default();
    let closed = Arc::new(AtomicBool::new(false));
    let connects = AtomicUsize::new(0);
    for _ in 0..2 {
        let outcome = sessions
            .open("c1", || async {
                connects.fetch_add(1, Ordering::SeqCst);
                Ok(Ok(open_session(&closed)))
            })
            .await
            .unwrap();
        assert_eq!(outcome, OpenOutcome::Opened { server: server() });
    }
    assert_eq!(connects.load(Ordering::SeqCst), 1);
    assert_eq!(databases(&sessions, "c1").await.unwrap(), ["noila_fixture"]);
    // Another connection is still not open.
    assert_eq!(
        databases(&sessions, "c2").await.unwrap_err().code,
        "CONNECTION_NOT_OPEN"
    );
}

#[tokio::test]
async fn an_unknown_host_key_or_a_failure_leaves_the_connection_closed() {
    let sessions = Sessions::default();
    let outcome = sessions
        .open("c1", || async { Ok(Err(prompt())) })
        .await
        .unwrap();
    assert_eq!(outcome, OpenOutcome::UnknownHostKey { prompt: prompt() });
    assert!(!sessions.is_open("c1").await);

    let error = sessions
        .open("c1", || async {
            Err(CommandError::new("DB_AUTH_FAILED", "access denied"))
        })
        .await
        .unwrap_err();
    assert_eq!(error.code, "DB_AUTH_FAILED");
    assert!(!sessions.is_open("c1").await);

    // Once the key is trusted, opening again connects.
    let closed = Arc::new(AtomicBool::new(false));
    sessions
        .open("c1", || async { Ok(Ok(open_session(&closed))) })
        .await
        .unwrap();
    assert!(sessions.is_open("c1").await);
}

#[tokio::test]
async fn closing_closes_the_session_and_the_next_open_connects_again() {
    let sessions = Sessions::default();
    let first = Arc::new(AtomicBool::new(false));
    sessions
        .open("c1", || async { Ok(Ok(open_session(&first))) })
        .await
        .unwrap();
    sessions.close("c1").await;
    assert!(first.load(Ordering::SeqCst));
    assert!(!sessions.is_open("c1").await);
    assert_eq!(
        databases(&sessions, "c1").await.unwrap_err().code,
        "CONNECTION_NOT_OPEN"
    );

    let second = Arc::new(AtomicBool::new(false));
    sessions
        .open("c1", || async { Ok(Ok(open_session(&second))) })
        .await
        .unwrap();
    assert_eq!(databases(&sessions, "c1").await.unwrap(), ["noila_fixture"]);
    assert!(!second.load(Ordering::SeqCst));
}

#[tokio::test]
async fn closing_waits_for_the_command_that_runs_on_the_session() {
    let sessions = Sessions::default();
    let closed = Arc::new(AtomicBool::new(false));
    sessions
        .open("c1", || async { Ok(Ok(open_session(&closed))) })
        .await
        .unwrap();
    let locked = sessions.lock("c1").await.unwrap();
    let waited = tokio::time::timeout(Duration::from_millis(50), sessions.close("c1")).await;
    assert!(waited.is_err(), "closing did not wait for the command");
    assert!(!closed.load(Ordering::SeqCst));
    drop(locked);
    sessions.close("c1").await;
    assert!(closed.load(Ordering::SeqCst));
}

#[tokio::test]
async fn a_second_open_waits_for_the_first_and_does_not_connect_again() {
    let sessions = Sessions::default();
    let closed = Arc::new(AtomicBool::new(false));
    let connects = AtomicUsize::new(0);
    let open = || {
        sessions.open("c1", || async {
            connects.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(20)).await;
            Ok(Ok(open_session(&closed)))
        })
    };
    let (first, second) = tokio::join!(open(), open());
    assert_eq!(first.unwrap(), OpenOutcome::Opened { server: server() });
    assert_eq!(second.unwrap(), OpenOutcome::Opened { server: server() });
    assert_eq!(connects.load(Ordering::SeqCst), 1);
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
