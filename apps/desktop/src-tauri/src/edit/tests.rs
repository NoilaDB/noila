use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use noila_core::{
    CancelHandle, ColumnDefault, ColumnDescription, DatabaseInfo, DbError, DbSession, ExecOptions,
    ExecSummary, IndexDescription, IndexPart, ObjectInfo, ObjectKind, ObjectRef, ResultColumn,
    ResultSink, Scope, ServerError, ServerInfo, StatementStatus, TableDescription, TableRef,
    TxMode,
};
use noila_driver_mysql::MySqlDialect;
use serde_json::json;

use super::{
    ApplyOutcomeItem, EditItem, EditRequest, EditValueItem, ReadOnlyReason, RollbackReasonItem,
    apply, editing_info, preview,
};
use crate::sessions::{ConnectResult, Connected, ServerSummary, Sessions, Target};

/// What the fake session answers to one statement.
enum Answer {
    Status { rows: u64, affected: u64 },
    Fail(DbError),
}

#[derive(Default)]
struct Probe {
    description: Mutex<Option<TableDescription>>,
    answers: Mutex<VecDeque<Answer>>,
    /// The SQL that ran, with the transaction's commands.
    ran: Mutex<Vec<String>>,
    rollback: Mutex<Option<DbError>>,
    commit: Mutex<Option<DbError>>,
    /// Whether a transaction is open, as the server would say.
    open: Mutex<bool>,
}

struct FakeSession(Arc<Probe>);

fn unsupported<T>() -> Result<T, DbError> {
    Err(DbError::NotSupportedYet {
        operation: "this fake",
    })
}

#[async_trait]
impl DbSession for FakeSession {
    async fn server_info(&mut self) -> Result<ServerInfo, DbError> {
        unsupported()
    }

    async fn list_databases(&mut self) -> Result<Vec<DatabaseInfo>, DbError> {
        unsupported()
    }

    async fn list_objects(
        &mut self,
        _scope: &Scope,
        _kind: ObjectKind,
    ) -> Result<Vec<ObjectInfo>, DbError> {
        unsupported()
    }

    async fn describe_table(&mut self, table: &TableRef) -> Result<TableDescription, DbError> {
        assert_eq!(
            (table.database.as_str(), table.name.as_str()),
            ("shop", "items")
        );
        self.0
            .description
            .lock()
            .unwrap()
            .clone()
            .map_or_else(unsupported, Ok)
    }

    async fn get_ddl(&mut self, _object: &ObjectRef) -> Result<String, DbError> {
        unsupported()
    }

    async fn execute_stream(
        &mut self,
        sql: &str,
        _options: ExecOptions,
        sink: &mut dyn ResultSink,
    ) -> Result<ExecSummary, DbError> {
        self.0.ran.lock().unwrap().push(sql.to_owned());
        let answer = self.0.answers.lock().unwrap().pop_front();
        match answer.expect("an answer for each statement") {
            Answer::Fail(error) => Err(error),
            Answer::Status { rows, affected } => {
                if rows > 0 {
                    sink.begin_result(&[ResultColumn {
                        name: "1".to_owned(),
                        type_name: "BIGINT".to_owned(),
                        fraction_digits: None,
                    }])
                    .await?;
                }
                sink.end_statement(&StatementStatus {
                    rows,
                    affected_rows: affected,
                    warnings: Some(0),
                    ..StatementStatus::default()
                })
                .await?;
                Ok(ExecSummary {
                    statements: 1,
                    elapsed: Duration::ZERO,
                })
            }
        }
    }

    async fn begin(&mut self, _mode: TxMode) -> Result<(), DbError> {
        self.0.ran.lock().unwrap().push("BEGIN".to_owned());
        Ok(())
    }

    async fn commit(&mut self) -> Result<(), DbError> {
        self.0.ran.lock().unwrap().push("COMMIT".to_owned());
        self.0.commit.lock().unwrap().take().map_or(Ok(()), Err)
    }

    async fn rollback(&mut self) -> Result<(), DbError> {
        self.0.ran.lock().unwrap().push("ROLLBACK".to_owned());
        self.0.rollback.lock().unwrap().take().map_or(Ok(()), Err)
    }

    async fn in_transaction(&mut self) -> Result<bool, DbError> {
        Ok(*self.0.open.lock().unwrap())
    }

    async fn savepoint(&mut self) -> Result<(), DbError> {
        self.0.ran.lock().unwrap().push("SAVEPOINT".to_owned());
        Ok(())
    }

    async fn rollback_to_savepoint(&mut self) -> Result<(), DbError> {
        self.0.ran.lock().unwrap().push("UNDO".to_owned());
        self.0.rollback.lock().unwrap().take().map_or(Ok(()), Err)
    }

    fn cancel_handle(&self) -> CancelHandle {
        unreachable!("edits are not cancelled")
    }

    async fn close(self: Box<Self>) -> Result<(), DbError> {
        Ok(())
    }
}

fn connected(probe: &Arc<Probe>) -> ConnectResult {
    Ok(Ok(Connected {
        session: Box::new(FakeSession(Arc::clone(probe))),
        tunnel: None,
        server: ServerSummary {
            server: "MySQL".to_owned(),
            version: "8.4.3".to_owned(),
            session_time_zone: "+00:00".to_owned(),
        },
    }))
}

fn column(name: &str, data_type: &str, nullable: bool) -> ColumnDescription {
    ColumnDescription {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
        nullable,
        default: None,
        auto_increment: false,
        generated: false,
    }
}

/// `items(id, label, note, total)`, keyed by `id`, which the server numbers; `total` is generated.
fn items() -> TableDescription {
    let mut id = column("id", "int", false);
    id.auto_increment = true;
    let mut total = column("total", "int", true);
    total.generated = true;
    let mut status = column("status", "varchar(8)", false);
    status.default = Some(ColumnDefault::Value("new".to_owned()));
    TableDescription {
        columns: vec![
            id,
            column("label", "varchar(40)", false),
            column("note", "text", true),
            status,
            total,
        ],
        indexes: vec![IndexDescription {
            name: "PRIMARY".to_owned(),
            parts: vec![IndexPart::Column {
                name: "id".to_owned(),
                prefix_length: None,
                descending: false,
            }],
            unique: true,
            primary: true,
        }],
        foreign_keys: Vec::new(),
    }
}

struct App {
    sessions: Sessions,
    tab: String,
    probe: Arc<Probe>,
}

async fn app(description: TableDescription) -> App {
    let sessions = Sessions::default();
    let probe = Arc::new(Probe::default());
    *probe.description.lock().unwrap() = Some(description);
    sessions
        .open("c1", |_| async { connected(&probe) })
        .await
        .unwrap();
    let (tab, _) = sessions
        .open_tab("c1", |_| async { connected(&probe) })
        .await
        .unwrap()
        .unwrap();
    App {
        sessions,
        tab,
        probe,
    }
}

fn table() -> TableRef {
    TableRef {
        database: "shop".to_owned(),
        name: "items".to_owned(),
    }
}

/// An update of row 1's note, a delete of row 2 and an insert, as the webview sends them.
fn request() -> EditRequest {
    serde_json::from_value(json!({
        "edits": [
            {
                "kind": "update",
                "key": [{ "column": "id", "value": { "kind": "number", "text": "1" } }],
                "changes": [{
                    "column": "note",
                    "original": { "kind": "null" },
                    "value": { "kind": "text", "text": "it's" }
                }]
            },
            { "kind": "delete", "key": [{ "column": "id", "value": { "kind": "number", "text": "2" } }] },
            { "kind": "insert", "values": [{ "column": "label", "value": { "kind": "text", "text": "new" } }] }
        ]
    }))
    .unwrap()
}

fn answers(app: &App, answers: Vec<Answer>) {
    *app.probe.answers.lock().unwrap() = answers.into();
}

fn ran(app: &App) -> Vec<String> {
    app.probe.ran.lock().unwrap().clone()
}

#[test]
fn reads_the_requests_json_with_null_values() {
    let request = request();
    assert_eq!(request.edits.len(), 3);
    match &request.edits[0] {
        EditItem::Update { changes, .. } => {
            assert_eq!(changes[0].original, EditValueItem::Null);
            assert_eq!(changes[0].value, EditValueItem::Text("it's".to_owned()));
        }
        other => panic!("not an update: {other:?}"),
    }
    assert_eq!(
        serde_json::to_value(ApplyOutcomeItem::RolledBack {
            edit: 1,
            sql: "DELETE".to_owned(),
            reason: RollbackReasonItem::Rows { rows: 0 },
            transaction_open: false,
        })
        .unwrap(),
        json!({ "kind": "rolledBack", "edit": 1, "sql": "DELETE", "reason": { "kind": "rows", "rows": 0 }, "transactionOpen": false })
    );
    assert_eq!(
        serde_json::to_value(ApplyOutcomeItem::Applied {
            inserted: 1,
            updated: 2,
            deleted: 3,
            elapsed_ms: 4,
            transaction_open: true,
        })
        .unwrap(),
        json!({ "kind": "applied", "inserted": 1, "updated": 2, "deleted": 3, "elapsedMs": 4, "transactionOpen": true })
    );
}

#[tokio::test]
async fn says_which_tables_can_be_edited_and_what_a_new_row_needs() {
    let app = app(items()).await;
    let info = editing_info(&app.sessions, &MySqlDialect, &app.tab, table())
        .await
        .unwrap();
    assert_eq!(info.key, Some(vec!["id".to_owned()]));
    assert_eq!(info.read_only, None);
    let required: Vec<(&str, bool, bool)> = info
        .columns
        .iter()
        .map(|column| (column.name.as_str(), column.required, column.generated))
        .collect();
    assert_eq!(
        required,
        [
            ("id", false, false),
            ("label", true, false),
            ("note", false, false),
            ("status", false, false),
            ("total", false, true),
        ]
    );

    let mut keyless = items();
    keyless.indexes.clear();
    let app = self::app(keyless).await;
    let info = editing_info(&app.sessions, &MySqlDialect, &app.tab, table())
        .await
        .unwrap();
    assert_eq!(
        (info.key, info.read_only),
        (None, Some(ReadOnlyReason::NoKey))
    );

    let mut float_key = items();
    float_key.columns[0].data_type = "float".to_owned();
    let app = self::app(float_key).await;
    let info = editing_info(&app.sessions, &MySqlDialect, &app.tab, table())
        .await
        .unwrap();
    assert_eq!(
        (info.key, info.read_only),
        (
            None,
            Some(ReadOnlyReason::KeyNotComparable {
                column: "id".to_owned()
            })
        )
    );
}

#[tokio::test]
async fn previews_the_sql_in_the_order_that_it_runs_without_running_it() {
    let app = app(items()).await;
    let statements = preview(&app.sessions, &MySqlDialect, &app.tab, table(), request())
        .await
        .unwrap();
    let shown: Vec<(u32, &str)> = statements
        .iter()
        .map(|statement| (statement.edit, statement.sql.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            (1, "DELETE FROM `shop`.`items` WHERE `id` = 2"),
            (
                0,
                "SELECT 1 FROM `shop`.`items` WHERE `id` = 1 AND `note` <=> NULL FOR UPDATE"
            ),
            (
                0,
                "UPDATE `shop`.`items` SET `note` = 'it''s' WHERE `id` = 1 AND `note` <=> NULL"
            ),
            (2, "INSERT INTO `shop`.`items` (`label`) VALUES ('new')"),
        ]
    );
    assert!(ran(&app).is_empty());

    let wrong: EditRequest = serde_json::from_value(json!({ "edits": [
        { "kind": "delete", "key": [{ "column": "id", "value": { "kind": "number", "text": "1" } }] },
        { "kind": "insert", "values": [{ "column": "total", "value": { "kind": "number", "text": "3" } }] }
    ] }))
    .unwrap();
    let error = preview(
        &app.sessions,
        &MySqlDialect,
        &app.tab,
        table(),
        wrong.clone(),
    )
    .await
    .unwrap_err();
    assert_eq!(error.code, "EDIT_INVALID");
    assert_eq!(
        error.message,
        "Edit 2: The column total is generated by the server and cannot be set."
    );
    let error = apply(
        &app.sessions,
        &MySqlDialect,
        &app.tab,
        table(),
        wrong,
        false,
    )
    .await
    .unwrap_err();
    assert_eq!(error.code, "EDIT_INVALID");
    assert!(ran(&app).is_empty(), "a refused apply runs nothing");

    let mut keyless = items();
    keyless.indexes.clear();
    let app = self::app(keyless).await;
    let error = apply(
        &app.sessions,
        &MySqlDialect,
        &app.tab,
        table(),
        request(),
        false,
    )
    .await
    .unwrap_err();
    assert_eq!(error.code, "TABLE_READ_ONLY");
    assert!(ran(&app).is_empty());
}

#[tokio::test]
async fn applies_in_one_transaction_or_reports_the_edit_that_rolled_it_back() {
    let app = app(items()).await;
    answers(
        &app,
        vec![
            Answer::Status {
                rows: 0,
                affected: 1,
            },
            Answer::Status {
                rows: 1,
                affected: 0,
            },
            Answer::Status {
                rows: 0,
                affected: 1,
            },
            Answer::Status {
                rows: 0,
                affected: 1,
            },
        ],
    );
    let outcome = apply(
        &app.sessions,
        &MySqlDialect,
        &app.tab,
        table(),
        request(),
        false,
    )
    .await
    .unwrap();
    assert!(
        matches!(
            outcome,
            ApplyOutcomeItem::Applied {
                inserted: 1,
                updated: 1,
                deleted: 1,
                ..
            }
        ),
        "{outcome:?}"
    );
    assert_eq!(ran(&app).first().map(String::as_str), Some("BEGIN"));
    assert_eq!(ran(&app).last().map(String::as_str), Some("COMMIT"));

    // Another session changed row 1's note: its lock finds no row.
    app.probe.ran.lock().unwrap().clear();
    answers(
        &app,
        vec![
            Answer::Status {
                rows: 0,
                affected: 1,
            },
            Answer::Status {
                rows: 0,
                affected: 0,
            },
        ],
    );
    let outcome = apply(
        &app.sessions,
        &MySqlDialect,
        &app.tab,
        table(),
        request(),
        false,
    )
    .await
    .unwrap();
    assert_eq!(
        outcome,
        ApplyOutcomeItem::RolledBack {
            edit: 0,
            sql: "SELECT 1 FROM `shop`.`items` WHERE `id` = 1 AND `note` <=> NULL FOR UPDATE"
                .to_owned(),
            reason: RollbackReasonItem::Rows { rows: 0 },
            transaction_open: false,
        }
    );
    assert_eq!(ran(&app).last().map(String::as_str), Some("ROLLBACK"));

    // The server refuses the insert; its error keeps the server's code.
    answers(
        &app,
        vec![
            Answer::Status {
                rows: 0,
                affected: 1,
            },
            Answer::Status {
                rows: 1,
                affected: 0,
            },
            Answer::Status {
                rows: 0,
                affected: 1,
            },
            Answer::Fail(DbError::Server(ServerError {
                code: "1062".to_owned(),
                sql_state: Some("23000".to_owned()),
                message: "Duplicate entry 'new' for key 'by_label'".to_owned(),
                position: None,
            })),
        ],
    );
    match apply(
        &app.sessions,
        &MySqlDialect,
        &app.tab,
        table(),
        request(),
        false,
    )
    .await
    .unwrap()
    {
        ApplyOutcomeItem::RolledBack {
            edit: 2,
            reason: RollbackReasonItem::Failed { error },
            ..
        } => {
            assert_eq!(error.server_code.as_deref(), Some("1062"));
            assert_eq!(error.code, "DB_SERVER_ERROR");
        }
        other => panic!("not rolled back for the insert: {other:?}"),
    }
}

/// Whether the app's tab session still runs commands.
async fn still_open(app: &App) -> Result<(), crate::error::CommandError> {
    app.sessions
        .run(Target::Tab(&app.tab), |_| Box::pin(async { Ok(()) }))
        .await
}

#[tokio::test]
async fn closes_the_session_when_the_rollback_or_the_commit_fails_and_marks_a_lost_one_lost() {
    let refused = DbError::Server(ServerError {
        code: "1105".to_owned(),
        sql_state: None,
        message: "unknown error".to_owned(),
        position: None,
    });

    let app = app(items()).await;
    *app.probe.rollback.lock().unwrap() = Some(refused.clone());
    answers(
        &app,
        vec![Answer::Status {
            rows: 0,
            affected: 0,
        }],
    );
    let error = apply(
        &app.sessions,
        &MySqlDialect,
        &app.tab,
        table(),
        request(),
        false,
    )
    .await
    .unwrap_err();
    assert_eq!(error.code, "EDIT_ROLLBACK_FAILED");
    assert!(
        error.message.contains("nothing was saved"),
        "{}",
        error.message
    );
    assert_eq!(still_open(&app).await.unwrap_err().code, "SESSION_NOT_OPEN");

    let app = self::app(items()).await;
    *app.probe.commit.lock().unwrap() = Some(refused);
    answers(
        &app,
        vec![
            Answer::Status {
                rows: 0,
                affected: 1,
            },
            Answer::Status {
                rows: 1,
                affected: 1,
            },
            Answer::Status {
                rows: 0,
                affected: 1,
            },
            Answer::Status {
                rows: 0,
                affected: 1,
            },
        ],
    );
    let error = apply(
        &app.sessions,
        &MySqlDialect,
        &app.tab,
        table(),
        request(),
        false,
    )
    .await
    .unwrap_err();
    assert_eq!(error.code, "EDIT_COMMIT_FAILED");
    assert!(error.message.contains("is not known"), "{}", error.message);
    assert_eq!(still_open(&app).await.unwrap_err().code, "SESSION_NOT_OPEN");

    // A connection lost during a statement: the server rolls back, and the session is marked lost.
    let app = self::app(items()).await;
    answers(
        &app,
        vec![Answer::Fail(DbError::ConnectionLost {
            message: "gone".to_owned(),
        })],
    );
    let error = apply(
        &app.sessions,
        &MySqlDialect,
        &app.tab,
        table(),
        request(),
        false,
    )
    .await
    .unwrap_err();
    assert_eq!(error.code, "CONNECTION_LOST");
    assert_eq!(still_open(&app).await.unwrap_err().code, "CONNECTION_LOST");
}

#[tokio::test]
async fn applies_in_the_open_transaction_only_when_the_webview_and_the_server_agree_that_it_is_open()
 {
    let app = app(items()).await;
    let one = || Answer::Status {
        rows: 0,
        affected: 1,
    };
    let locked = || Answer::Status {
        rows: 1,
        affected: 0,
    };
    let apply_in = |open| {
        apply(
            &app.sessions,
            &MySqlDialect,
            &app.tab,
            table(),
            request(),
            open,
        )
    };

    // The webview thinks that a transaction is open, but the server ended it.
    let error = apply_in(true).await.unwrap_err();
    assert_eq!(error.code, "TRANSACTION_ENDED");
    // The reverse: beginning one would commit the open one.
    *app.probe.open.lock().unwrap() = true;
    let error = apply_in(false).await.unwrap_err();
    assert_eq!(error.code, "TRANSACTION_OPEN");
    assert!(ran(&app).is_empty(), "nothing ran");
    still_open(&app).await.unwrap();

    answers(&app, vec![one(), locked(), one(), one()]);
    let outcome = apply_in(true).await.unwrap();
    assert!(
        matches!(
            outcome,
            ApplyOutcomeItem::Applied {
                transaction_open: true,
                ..
            }
        ),
        "{outcome:?}"
    );
    assert_eq!(ran(&app).first().map(String::as_str), Some("SAVEPOINT"));
    assert!(!ran(&app).contains(&"COMMIT".to_owned()));
}
