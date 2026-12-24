//! The staged edits: the SQL of each edit, the checks, and the transaction (T3.4, ADR-0032).

use std::collections::VecDeque;
use std::future::Future;
use std::task::{Context, Poll, Waker};

use crate::{
    ApplyError, ApplyIn, ApplyOutcome, CancelHandle, Change, ColumnDescription, ColumnValue,
    DatabaseInfo, DbError, DbSession, EditError, EditProblem, EditValue, ExecOptions, ExecSummary,
    Expect, IndexDescription, IndexPart, NotEditable, ObjectInfo, ObjectKind, ObjectRef,
    ResultColumn, ResultSink, RollbackReason, RowEdit, Scope, ServerError, ServerInfo,
    StatementStatus, TableDescription, TableRef, TxMode, apply_plan, async_trait, plan_edits,
};

use super::FakeDialect;

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("a test double waited"),
    }
}

fn table() -> TableRef {
    TableRef {
        database: "shop".to_owned(),
        name: "or`ders".to_owned(),
    }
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

fn key_index(name: &str, columns: &[&str], primary: bool) -> IndexDescription {
    IndexDescription {
        name: name.to_owned(),
        parts: columns
            .iter()
            .map(|column| IndexPart::Column {
                name: (*column).to_owned(),
                prefix_length: None,
                descending: false,
            })
            .collect(),
        unique: true,
        primary,
    }
}

/// `orders(region, id, note, price, weight, data, total)`, keyed by `(region, id)`; `total` is generated.
pub(super) fn orders() -> TableDescription {
    let mut total = column("total", "decimal(10,2)", true);
    total.generated = true;
    TableDescription {
        columns: vec![
            column("region", "varchar(8)", false),
            column("id", "bigint unsigned", false),
            column("note", "text", true),
            column("price", "decimal(10,2)", true),
            column("weight", "float", true),
            column("data", "json", true),
            total,
        ],
        indexes: vec![key_index("PRIMARY", &["region", "id"], true)],
        foreign_keys: Vec::new(),
    }
}

fn text(value: &str) -> EditValue {
    EditValue::Text(value.to_owned())
}

fn number(value: &str) -> EditValue {
    EditValue::Number(value.to_owned())
}

fn value(column: &str, value: EditValue) -> ColumnValue {
    ColumnValue {
        column: column.to_owned(),
        value,
    }
}

fn key(region: &str, id: &str) -> Vec<ColumnValue> {
    vec![value("id", number(id)), value("region", text(region))]
}

fn change(column: &str, original: EditValue, new: EditValue) -> Change {
    Change {
        column: column.to_owned(),
        original,
        value: new,
    }
}

fn sql_of(edits: &[RowEdit]) -> Vec<(usize, String, Expect)> {
    plan_edits(&FakeDialect, &table(), &orders(), edits)
        .unwrap()
        .statements
        .into_iter()
        .map(|statement| (statement.edit, statement.sql, statement.expect))
        .collect()
}

#[test]
fn writes_deletes_then_updates_then_inserts_with_each_rows_key() {
    let edits = [
        RowEdit::Insert {
            values: vec![
                value("region", text("eu")),
                value("id", number(" 18446744073709551615 ")),
                value("note", text("it's \\ new")),
                value("price", EditValue::Null),
            ],
        },
        RowEdit::Update {
            key: key("eu", "7"),
            changes: vec![
                change("note", EditValue::Null, text("")),
                change("price", number("1.50"), number("2")),
                // FLOAT and JSON are set, but not compared: their values are not their literals.
                change("weight", number("0.1"), number("0.2")),
                change("data", text("{}"), text("[1]")),
                // A key column is compared once, as the key.
                change("id", number("7"), number("8")),
            ],
        },
        RowEdit::Delete {
            key: key("us", "9007199254740993"),
        },
    ];
    let condition = "`region` = 'eu' AND `id` = 7 AND `note` <=> NULL AND `price` <=> 1.50";
    assert_eq!(
        sql_of(&edits),
        vec![
            (
                2,
                "DELETE FROM `shop`.`or``ders` WHERE `region` = 'us' AND `id` = 9007199254740993"
                    .to_owned(),
                Expect::OneAffected
            ),
            (
                1,
                format!("SELECT 1 FROM `shop`.`or``ders` WHERE {condition} FOR UPDATE"),
                Expect::OneRow
            ),
            (
                1,
                format!(
                    "UPDATE `shop`.`or``ders` SET `note` = '', `price` = 2, `weight` = 0.2, `data` = '[1]', \
                     `id` = 8 WHERE {condition}"
                ),
                Expect::AtMostOneAffected
            ),
            (
                0,
                "INSERT INTO `shop`.`or``ders` (`region`, `id`, `note`, `price`) VALUES ('eu', \
                 18446744073709551615, 'it''s \\ new', NULL)"
                    .to_owned(),
                Expect::OneAffected
            ),
        ]
    );
    // Bytes become a binary literal.
    let mut binary = orders();
    binary.columns[2].data_type = "varbinary(16)".to_owned();
    let plan = plan_edits(
        &FakeDialect,
        &table(),
        &binary,
        &[RowEdit::Update {
            key: key("eu", "1"),
            changes: vec![change(
                "note",
                EditValue::Hex("0xcafe".to_owned()),
                EditValue::Hex(" 00ff ".to_owned()),
            )],
        }],
    )
    .unwrap();
    assert_eq!(
        plan.statements[1].sql,
        "UPDATE `shop`.`or``ders` SET `note` = X'00FF' WHERE `region` = 'eu' AND `id` = 1 AND `note` <=> \
         X'CAFE'"
    );
}

#[test]
fn refuses_a_table_without_a_key_and_edits_that_are_wrong() {
    let mut keyless = orders();
    keyless.indexes.clear();
    let edit = RowEdit::Delete {
        key: key("eu", "1"),
    };
    assert_eq!(
        plan_edits(
            &FakeDialect,
            &table(),
            &keyless,
            std::slice::from_ref(&edit)
        ),
        Err(EditError::NotEditable(NotEditable::NoKey))
    );
    let mut float_key = orders();
    float_key.indexes = vec![key_index("PRIMARY", &["weight"], true)];
    float_key.columns[4].nullable = false;
    assert_eq!(
        plan_edits(
            &FakeDialect,
            &table(),
            &float_key,
            std::slice::from_ref(&edit)
        ),
        Err(EditError::NotEditable(NotEditable::KeyNotComparable {
            column: "weight".to_owned()
        }))
    );

    let invalid = |edit: RowEdit| match plan_edits(
        &FakeDialect,
        &table(),
        &orders(),
        &[
            RowEdit::Delete {
                key: key("eu", "1"),
            },
            edit,
        ],
    ) {
        Err(EditError::Invalid { edit: 1, problem }) => problem,
        other => panic!("not refused as edit 2: {other:?}"),
    };
    assert_eq!(
        invalid(RowEdit::Delete {
            key: vec![value("id", number("1"))]
        }),
        EditProblem::KeyMismatch
    );
    assert_eq!(
        invalid(RowEdit::Delete {
            key: vec![value("id", number("1")), value("note", text("eu"))]
        }),
        EditProblem::KeyMismatch
    );
    assert_eq!(
        invalid(RowEdit::Delete {
            key: vec![value("id", number("1")), value("region", EditValue::Null)]
        }),
        EditProblem::NullKey("region".to_owned())
    );
    assert_eq!(
        invalid(RowEdit::Delete {
            key: key("eu", "1 OR 1=1")
        }),
        EditProblem::NotANumber("id".to_owned())
    );
    assert_eq!(
        invalid(RowEdit::Update {
            key: key("eu", "1"),
            changes: Vec::new()
        }),
        EditProblem::Empty
    );
    assert_eq!(
        invalid(RowEdit::Insert { values: Vec::new() }),
        EditProblem::Empty
    );
    assert_eq!(
        invalid(RowEdit::Update {
            key: key("eu", "1"),
            changes: vec![change("total", EditValue::Null, number("3"))]
        }),
        EditProblem::Generated("total".to_owned())
    );
    assert_eq!(
        invalid(RowEdit::Insert {
            values: vec![value("missing", text("x"))]
        }),
        EditProblem::UnknownColumn("missing".to_owned())
    );
    assert_eq!(
        invalid(RowEdit::Insert {
            values: vec![value("note", text("a")), value("note", text("b"))]
        }),
        EditProblem::DuplicateColumn("note".to_owned())
    );
    assert_eq!(
        invalid(RowEdit::Update {
            key: key("eu", "1"),
            changes: vec![change("note", EditValue::Hex("abc".to_owned()), text("x"))]
        }),
        EditProblem::NotHex("note".to_owned())
    );
    assert_eq!(
        EditError::Invalid {
            edit: 1,
            problem: EditProblem::KeyMismatch
        }
        .to_string(),
        "Edit 2: The row's key does not match the table's key. The table may have changed; refresh it."
    );
}

/// What the scripted session answers to one statement.
enum Answer {
    /// The statement returns `rows` rows, or affects `affected` rows, with `warnings`.
    Status {
        rows: u64,
        affected: u64,
        warnings: Option<u32>,
    },
    /// The statement fails.
    Fail(DbError),
}

fn rows(rows: u64) -> Answer {
    Answer::Status {
        rows,
        affected: 0,
        warnings: Some(0),
    }
}

fn affected(affected: u64) -> Answer {
    Answer::Status {
        rows: 0,
        affected,
        warnings: Some(0),
    }
}

/// A session that answers each statement from a script and records what ran, with the transaction's commands.
#[derive(Default)]
struct Scripted {
    answers: VecDeque<Answer>,
    ran: Vec<String>,
    rollback: Option<DbError>,
    commit: Option<DbError>,
    /// Whether a transaction is open, as the server would say.
    open: bool,
    /// The statement that fails also ends the transaction, as a deadlock does.
    deadlock: bool,
}

#[async_trait]
impl DbSession for Scripted {
    async fn server_info(&mut self) -> Result<ServerInfo, DbError> {
        Err(DbError::SessionClosed)
    }

    async fn list_databases(&mut self) -> Result<Vec<DatabaseInfo>, DbError> {
        Err(DbError::SessionClosed)
    }

    async fn list_objects(
        &mut self,
        _scope: &Scope,
        _kind: ObjectKind,
    ) -> Result<Vec<ObjectInfo>, DbError> {
        Err(DbError::SessionClosed)
    }

    async fn describe_table(&mut self, _table: &TableRef) -> Result<TableDescription, DbError> {
        Err(DbError::SessionClosed)
    }

    async fn get_ddl(&mut self, _object: &ObjectRef) -> Result<String, DbError> {
        Err(DbError::SessionClosed)
    }

    async fn execute_stream(
        &mut self,
        sql: &str,
        options: ExecOptions,
        sink: &mut dyn ResultSink,
    ) -> Result<ExecSummary, DbError> {
        self.ran.push(sql.to_owned());
        // A lock must be able to tell one row from two.
        assert_eq!(options.row_limit, Some(2));
        match self
            .answers
            .pop_front()
            .expect("an answer for each statement")
        {
            Answer::Fail(error) => {
                self.open = self.open && !self.deadlock;
                Err(error)
            }
            Answer::Status {
                rows,
                affected,
                warnings,
            } => {
                if sql.starts_with("SELECT") {
                    sink.begin_result(&[ResultColumn {
                        name: "1".to_owned(),
                        type_name: "BIGINT".to_owned(),
                        fraction_digits: None,
                    }])
                    .await?;
                }
                sink.end_statement(&StatementStatus {
                    affected_rows: affected,
                    warnings,
                    rows,
                    ..StatementStatus::default()
                })
                .await?;
                Ok(ExecSummary {
                    statements: 1,
                    elapsed: std::time::Duration::ZERO,
                })
            }
        }
    }

    async fn begin(&mut self, mode: TxMode) -> Result<(), DbError> {
        assert_eq!(mode, TxMode::ReadWrite);
        self.ran.push("BEGIN".to_owned());
        Ok(())
    }

    async fn commit(&mut self) -> Result<(), DbError> {
        self.ran.push("COMMIT".to_owned());
        self.commit.take().map_or(Ok(()), Err)
    }

    async fn rollback(&mut self) -> Result<(), DbError> {
        self.ran.push("ROLLBACK".to_owned());
        self.rollback.take().map_or(Ok(()), Err)
    }

    async fn in_transaction(&mut self) -> Result<bool, DbError> {
        Ok(self.open)
    }

    async fn savepoint(&mut self) -> Result<(), DbError> {
        self.ran.push("SAVEPOINT".to_owned());
        Ok(())
    }

    async fn rollback_to_savepoint(&mut self) -> Result<(), DbError> {
        self.ran.push("UNDO".to_owned());
        if self.open {
            self.rollback.take().map_or(Ok(()), Err)
        } else {
            Err(server_error("1305", "SAVEPOINT noila_apply does not exist"))
        }
    }

    fn cancel_handle(&self) -> CancelHandle {
        unreachable!("edits are not cancelled")
    }

    async fn close(self: Box<Self>) -> Result<(), DbError> {
        Ok(())
    }
}

/// An update, a delete and an insert: five statements.
fn three_edits() -> Vec<RowEdit> {
    vec![
        RowEdit::Update {
            key: key("eu", "1"),
            changes: vec![change("note", text("old"), text("new"))],
        },
        RowEdit::Delete {
            key: key("eu", "2"),
        },
        RowEdit::Insert {
            values: vec![value("region", text("eu")), value("id", number("3"))],
        },
    ]
}

fn apply(session: &mut Scripted, answers: Vec<Answer>) -> Result<ApplyOutcome, ApplyError> {
    apply_in(session, answers, ApplyIn::OwnTransaction)
}

fn apply_in(
    session: &mut Scripted,
    answers: Vec<Answer>,
    within: ApplyIn,
) -> Result<ApplyOutcome, ApplyError> {
    session.answers = answers.into();
    let plan = plan_edits(&FakeDialect, &table(), &orders(), &three_edits()).unwrap();
    block_on(apply_plan(session, &plan, within))
}

fn server_error(code: &str, message: &str) -> DbError {
    DbError::Server(ServerError {
        code: code.to_owned(),
        sql_state: None,
        message: message.to_owned(),
        position: None,
    })
}

fn short(ran: &[String]) -> Vec<&str> {
    ran.iter()
        .map(|sql| sql.split(' ').next().unwrap_or_default())
        .collect()
}

#[test]
fn applies_every_edit_in_one_transaction_when_each_statement_touches_one_row() {
    let mut session = Scripted::default();
    // An update that changes nothing after the server's conversion, such as 1.5 for 1.50, affects no row.
    match apply(
        &mut session,
        vec![affected(1), rows(1), affected(0), affected(1)],
    ) {
        Ok(ApplyOutcome::Applied {
            inserted: 1,
            updated: 1,
            deleted: 1,
            transaction_open: false,
            ..
        }) => {}
        other => panic!("not applied: {other:?}"),
    }
    assert_eq!(
        short(&session.ran),
        ["BEGIN", "DELETE", "SELECT", "UPDATE", "INSERT", "COMMIT"]
    );
}

#[test]
fn rolls_back_everything_and_names_the_edit_when_a_statement_does_not_touch_one_row() {
    let rolled_back = |answers: Vec<Answer>| {
        let mut session = Scripted::default();
        let outcome = apply(&mut session, answers);
        match outcome {
            Ok(ApplyOutcome::RolledBack {
                edit,
                sql,
                reason,
                transaction_open: false,
            }) => {
                assert_eq!(session.ran.last().map(String::as_str), Some("ROLLBACK"));
                assert_eq!(session.ran[session.ran.len() - 2], sql);
                (edit, reason)
            }
            other => panic!("not rolled back: {other:?}"),
        }
    };
    // The deleted row is gone already.
    assert_eq!(
        rolled_back(vec![affected(0)]),
        (1, RollbackReason::Rows { rows: 0 })
    );
    // Another session changed the note since the rows were read: the lock finds no row.
    assert_eq!(
        rolled_back(vec![affected(1), rows(0)]),
        (0, RollbackReason::Rows { rows: 0 })
    );
    assert_eq!(
        rolled_back(vec![affected(1), rows(2)]),
        (0, RollbackReason::Rows { rows: 2 })
    );
    assert_eq!(
        rolled_back(vec![affected(1), rows(1), affected(2)]),
        (0, RollbackReason::Rows { rows: 2 })
    );
    // The server cut or converted a value.
    assert_eq!(
        rolled_back(vec![
            affected(1),
            rows(1),
            affected(1),
            Answer::Status {
                rows: 0,
                affected: 1,
                warnings: Some(2)
            }
        ]),
        (2, RollbackReason::Warnings { count: 2 })
    );
    // A duplicate key.
    let duplicate = DbError::Server(ServerError {
        code: "1062".to_owned(),
        sql_state: Some("23000".to_owned()),
        message: "Duplicate entry 'eu-3' for key 'PRIMARY'".to_owned(),
        position: None,
    });
    assert_eq!(
        rolled_back(vec![
            affected(1),
            rows(1),
            affected(1),
            Answer::Fail(duplicate.clone())
        ]),
        (2, RollbackReason::Failed(duplicate))
    );
}

#[test]
fn says_what_is_known_when_the_session_fails_around_the_statements() {
    let lost = DbError::ConnectionLost {
        message: "gone".to_owned(),
    };
    // The connection ends during a statement: the server rolls back, and nothing more is sent.
    let mut session = Scripted::default();
    assert_eq!(
        apply(&mut session, vec![affected(1), Answer::Fail(lost.clone())]),
        Err(ApplyError::NotApplied(lost.clone()))
    );
    assert_eq!(short(&session.ran), ["BEGIN", "DELETE", "SELECT"]);
    // The rollback fails without ending the session: the caller must close it.
    let refused = DbError::Server(ServerError {
        code: "1105".to_owned(),
        sql_state: None,
        message: "unknown error".to_owned(),
        position: None,
    });
    let mut session = Scripted {
        rollback: Some(refused.clone()),
        ..Scripted::default()
    };
    assert_eq!(
        apply(&mut session, vec![affected(0)]),
        Err(ApplyError::RollbackFailed(refused))
    );
    // The commit fails.
    let mut session = Scripted {
        commit: Some(lost.clone()),
        ..Scripted::default()
    };
    assert_eq!(
        apply(
            &mut session,
            vec![affected(1), rows(1), affected(1), affected(1)]
        ),
        Err(ApplyError::CommitFailed(lost))
    );
}

/// A session with the user's transaction open.
fn in_a_transaction() -> Scripted {
    Scripted {
        open: true,
        ..Scripted::default()
    }
}

#[test]
fn applies_in_the_users_transaction_after_a_savepoint_and_leaves_the_commit_to_the_user() {
    let mut session = in_a_transaction();
    let outcome = apply_in(
        &mut session,
        vec![affected(1), rows(1), affected(1), affected(1)],
        ApplyIn::OpenTransaction,
    );
    assert!(
        matches!(
            outcome,
            Ok(ApplyOutcome::Applied {
                inserted: 1,
                updated: 1,
                deleted: 1,
                transaction_open: true,
                ..
            })
        ),
        "{outcome:?}"
    );
    assert_eq!(
        short(&session.ran),
        ["SAVEPOINT", "DELETE", "SELECT", "UPDATE", "INSERT"]
    );
}

#[test]
fn undoes_only_the_failed_apply_in_the_users_transaction() {
    let mut session = in_a_transaction();
    let outcome = apply_in(
        &mut session,
        vec![affected(1), rows(0)],
        ApplyIn::OpenTransaction,
    );
    assert!(
        matches!(
            outcome,
            Ok(ApplyOutcome::RolledBack {
                edit: 0,
                reason: RollbackReason::Rows { rows: 0 },
                transaction_open: true,
                ..
            })
        ),
        "{outcome:?}"
    );
    assert_eq!(
        short(&session.ran),
        ["SAVEPOINT", "DELETE", "SELECT", "UNDO"]
    );

    // The rollback to the savepoint fails while the transaction is open: the caller must close the session.
    let refused = server_error("1105", "unknown error");
    let mut session = Scripted {
        rollback: Some(refused.clone()),
        ..in_a_transaction()
    };
    assert_eq!(
        apply_in(&mut session, vec![affected(0)], ApplyIn::OpenTransaction),
        Err(ApplyError::RollbackFailed(refused))
    );
}

#[test]
fn says_that_the_server_ended_the_users_transaction() {
    let deadlock = server_error("1213", "Deadlock found when trying to get lock");
    let mut session = Scripted {
        deadlock: true,
        ..in_a_transaction()
    };
    let outcome = apply_in(
        &mut session,
        vec![affected(1), Answer::Fail(deadlock.clone())],
        ApplyIn::OpenTransaction,
    );
    match outcome {
        Ok(ApplyOutcome::RolledBack {
            edit: 0,
            reason: RollbackReason::Failed(error),
            transaction_open: false,
            ..
        }) => assert_eq!(error, deadlock),
        other => panic!("not ended by the deadlock: {other:?}"),
    }
}

#[test]
fn runs_nothing_when_the_transaction_is_not_as_the_caller_says() {
    // Beginning a transaction would commit the open one.
    let mut session = in_a_transaction();
    assert_eq!(
        apply(&mut session, Vec::new()),
        Err(ApplyError::TransactionChanged { open: true })
    );
    assert!(session.ran.is_empty());
    // The server ended the transaction since: the edits would be saved at once.
    let mut session = Scripted::default();
    assert_eq!(
        apply_in(&mut session, Vec::new(), ApplyIn::OpenTransaction),
        Err(ApplyError::TransactionChanged { open: false })
    );
    assert!(session.ran.is_empty());
}
