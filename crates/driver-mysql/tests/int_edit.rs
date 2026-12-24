//! Integration tests of the data tab's edits (T3.4, ADR-0032) on every server of the matrix: inserts, updates and
//! deletes applied in one transaction; a change by another session since the rows were read, which rolls back the
//! whole apply; a change of another column, which does not; a deleted row; a duplicate key; a value that the server
//! cuts with a warning; an update that the server's conversion makes a no-op; a binary key; and tables without a
//! key. The SQL is built by `noila-core`'s `plan_edits` through `MySqlDialect`, and run by `apply_plan`, as the app
//! does.
//!
//! They need Docker and the four images, so `pnpm check` compiles and ignores them; `pnpm check:int` runs them.

use noila_core::{
    ApplyIn, ApplyOutcome, Change, ColumnValue, DbError, DbSession, DbValue, EditError, EditValue,
    ExecOptions, NotEditable, ResultColumn, ResultSink, RollbackReason, RowEdit, StatementStatus,
    TableRef, apply_plan, async_trait, plan_edits,
};
use noila_driver_mysql::{MySqlDialect, MySqlDriver, MySqlSession};
use noila_test_support::{ServerImage, TestServer};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_0_edits() {
    edits(ServerImage::MySql80).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_4_edits() {
    edits(ServerImage::MySql84).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_10_11_edits() {
    edits(ServerImage::MariaDb1011).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_11_8_edits() {
    edits(ServerImage::MariaDb118).await;
}

fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what}: {error}"),
    }
}

/// The tables of these tests. A backslash is written with CHAR, so that the setup does not depend on the SQL mode.
const SETUP: &str = "\
CREATE DATABASE noila_edit;
CREATE TABLE noila_edit.items (
  id BIGINT UNSIGNED NOT NULL PRIMARY KEY,
  label VARCHAR(40) NOT NULL,
  note TEXT NULL,
  amount DECIMAL(30,10) NULL,
  weight FLOAT NULL,
  born DATE NULL,
  UNIQUE KEY by_label (label)
) DEFAULT CHARSET = utf8mb4;
INSERT INTO noila_edit.items VALUES
  (1, 'one', 'first', 1.5, 0.1, '2026-01-01'),
  (2, 'two', NULL, NULL, NULL, NULL),
  (3, 'three', 'third', 3, 3, NULL),
  (18446744073709551615, 'max', 'big', NULL, NULL, NULL);
CREATE TABLE noila_edit.tags (code BINARY(4) NOT NULL, name VARCHAR(20) NOT NULL, UNIQUE KEY by_code (code));
INSERT INTO noila_edit.tags VALUES (X'00FF5C27', 'bytes');
CREATE TABLE noila_edit.loose (a INT NULL, b INT NULL);
INSERT INTO noila_edit.loose VALUES (1, 1), (1, 1);
CREATE VIEW noila_edit.labels AS SELECT id, label FROM noila_edit.items;";

async fn edits(image: ServerImage) {
    let server = ok(
        TestServer::start(image).await,
        &format!("{image} did not start"),
    );
    ok(server.query(SETUP).await, "creating noila_edit");
    let driver = MySqlDriver::new();
    let config = ok(server.connection_config().await, "the connection settings");
    let mut session = ok(
        driver.open(&config, &server.secrets()).await,
        "opening the tab's session",
    );
    let mut other = ok(
        driver.open(&config, &server.secrets()).await,
        "opening another session",
    );

    without_a_key(&mut session, image).await;
    applies(&mut session, &mut other, image).await;
    conflicts(&mut session, &mut other, image).await;
    refusals(&mut session, &mut other, image).await;
    binary_key(&mut session, &mut other, image).await;

    ok(Box::new(other).close().await, "closing the other session");
    ok(Box::new(session).close().await, "closing the session");
    ok(server.stop().await, &format!("{image} did not stop"));
}

/// The rows of one statement.
#[derive(Default)]
struct Rows(Vec<Vec<DbValue>>);

#[async_trait]
impl ResultSink for Rows {
    async fn begin_result(&mut self, _columns: &[ResultColumn]) -> Result<(), DbError> {
        Ok(())
    }

    async fn rows(&mut self, rows: Vec<Vec<DbValue>>) -> Result<(), DbError> {
        self.0.extend(rows);
        Ok(())
    }

    async fn end_statement(&mut self, _status: &StatementStatus) -> Result<(), DbError> {
        Ok(())
    }
}

async fn run(session: &mut MySqlSession, sql: &str) -> Vec<Vec<DbValue>> {
    let mut rows = Rows::default();
    ok(
        session
            .execute_stream(sql, ExecOptions::default(), &mut rows)
            .await,
        sql,
    );
    rows.0
}

fn table(name: &str) -> TableRef {
    TableRef {
        database: "noila_edit".to_owned(),
        name: name.to_owned(),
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

fn id(id: &str) -> Vec<ColumnValue> {
    vec![value("id", number(id))]
}

fn change(column: &str, original: EditValue, new: EditValue) -> Change {
    Change {
        column: column.to_owned(),
        original,
        value: new,
    }
}

/// Plans `edits` of `name` with its description as the server gives it, and applies them on `session`.
async fn apply(
    session: &mut MySqlSession,
    name: &str,
    edits: &[RowEdit],
    image: ServerImage,
) -> ApplyOutcome {
    let description = ok(
        session.describe_table(&table(name)).await,
        "describing the table",
    );
    let plan = ok(
        plan_edits(&MySqlDialect, &table(name), &description, edits),
        &format!("{image}: planning the edits"),
    );
    match apply_plan(session, &plan, ApplyIn::OwnTransaction).await {
        Ok(outcome) => outcome,
        Err(error) => panic!("{image}: applying the edits: {error:?}"),
    }
}

/// The text of each column of the rows of `sql`, as another session reads them, NULL as `None`.
async fn texts(session: &mut MySqlSession, sql: &str) -> Vec<Vec<Option<String>>> {
    run(session, sql)
        .await
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|cell| match cell {
                    DbValue::Null => None,
                    DbValue::Int(int) => Some(int.to_string()),
                    DbValue::UInt(int) => Some(int.to_string()),
                    DbValue::Decimal(text) | DbValue::Text(text) => Some(text),
                    DbValue::Float(float) => Some(float.to_string()),
                    DbValue::Bytes(bytes) => Some(format!("{bytes:02X?}")),
                    other => Some(format!("{other:?}")),
                })
                .collect()
        })
        .collect()
}

fn row(cells: &[Option<&str>]) -> Vec<Option<String>> {
    cells.iter().map(|cell| cell.map(str::to_owned)).collect()
}

async fn without_a_key(session: &mut MySqlSession, image: ServerImage) {
    for name in ["loose", "labels"] {
        let description = ok(
            session.describe_table(&table(name)).await,
            "describing the table",
        );
        assert_eq!(
            plan_edits(
                &MySqlDialect,
                &table(name),
                &description,
                &[RowEdit::Delete { key: id("1") }]
            ),
            Err(EditError::NotEditable(NotEditable::NoKey)),
            "{image}: {name}"
        );
    }
}

async fn applies(session: &mut MySqlSession, other: &mut MySqlSession, image: ServerImage) {
    let backslash = "it's a \\ and \"quotes\", Oʻzbek";
    let outcome = apply(
        session,
        "items",
        &[
            RowEdit::Update {
                key: id("1"),
                changes: vec![
                    change("note", text("first"), text(backslash)),
                    change(
                        "amount",
                        number("1.5000000000"),
                        number("12345678901234567890.0123456789"),
                    ),
                    // FLOAT is set but not compared: its shortest text is not the server's DOUBLE of it.
                    change("weight", number("0.1"), number("0.25")),
                    change("born", text("2026-01-01"), EditValue::Null),
                ],
            },
            RowEdit::Delete { key: id("2") },
            RowEdit::Insert {
                values: vec![
                    value("id", number("4")),
                    value("label", text("four")),
                    value("note", text("")),
                ],
            },
            RowEdit::Update {
                key: id("18446744073709551615"),
                changes: vec![change("note", text("big"), text("bigger"))],
            },
        ],
        image,
    )
    .await;
    assert!(
        matches!(
            outcome,
            ApplyOutcome::Applied {
                inserted: 1,
                updated: 2,
                deleted: 1,
                ..
            }
        ),
        "{image}: {outcome:?}"
    );
    assert_eq!(
        texts(
            other,
            "SELECT id, label, note, amount, weight, born FROM noila_edit.items ORDER BY id"
        )
        .await,
        vec![
            row(&[
                Some("1"),
                Some("one"),
                Some(backslash),
                Some("12345678901234567890.0123456789"),
                Some("0.25"),
                None
            ]),
            row(&[
                Some("3"),
                Some("three"),
                Some("third"),
                Some("3.0000000000"),
                Some("3"),
                None
            ]),
            row(&[Some("4"), Some("four"), Some(""), None, None, None]),
            row(&[
                Some("18446744073709551615"),
                Some("max"),
                Some("bigger"),
                None,
                None,
                None
            ]),
        ],
        "{image}"
    );

    // The strings are the same with NO_BACKSLASH_ESCAPES, and an update that the server's conversion makes a no-op
    // (2.5 for 2.5000000000) still finds its row.
    let mode = "SET SESSION sql_mode = CONCAT(@@sql_mode, ',NO_BACKSLASH_ESCAPES')";
    run(session, mode).await;
    let outcome = apply(
        session,
        "items",
        &[RowEdit::Update {
            key: id("3"),
            changes: vec![change("note", text("third"), text(backslash))],
        }],
        image,
    )
    .await;
    assert!(
        matches!(outcome, ApplyOutcome::Applied { updated: 1, .. }),
        "{image}: {outcome:?}"
    );
    let outcome = apply(
        session,
        "items",
        &[RowEdit::Update {
            key: id("3"),
            changes: vec![change("amount", number("3.0000000000"), number("3.0"))],
        }],
        image,
    )
    .await;
    assert!(
        matches!(outcome, ApplyOutcome::Applied { updated: 1, .. }),
        "{image}: a no-op update: {outcome:?}"
    );
    run(session, "SET SESSION sql_mode = DEFAULT").await;
    assert_eq!(
        texts(
            other,
            "SELECT note, amount FROM noila_edit.items WHERE id = 3"
        )
        .await,
        vec![row(&[Some(backslash), Some("3.0000000000")])],
        "{image}"
    );
}

async fn conflicts(session: &mut MySqlSession, other: &mut MySqlSession, image: ServerImage) {
    let before = "SELECT id, label, note FROM noila_edit.items ORDER BY id";
    // Another session changes row 4's note after the tab read it as empty: the whole apply is rolled back, also
    // the delete of row 3 before it.
    run(
        other,
        "UPDATE noila_edit.items SET note = 'theirs' WHERE id = 4",
    )
    .await;
    let snapshot = texts(other, before).await;
    let edits = [
        RowEdit::Delete { key: id("3") },
        RowEdit::Update {
            key: id("4"),
            changes: vec![change("note", text(""), text("mine"))],
        },
    ];
    let outcome = apply(session, "items", &edits, image).await;
    match &outcome {
        ApplyOutcome::RolledBack {
            edit: 1,
            sql,
            reason: RollbackReason::Rows { rows: 0 },
            transaction_open: false,
        } => assert!(sql.starts_with("SELECT 1 FROM"), "{image}: {sql}"),
        other => panic!("{image}: not rolled back for the change: {other:?}"),
    }
    assert_eq!(texts(other, before).await, snapshot, "{image}");

    // A change of another column is not a conflict: the edit changes only the note.
    run(
        other,
        "UPDATE noila_edit.items SET label = 'FOUR' WHERE id = 4",
    )
    .await;
    let outcome = apply(
        session,
        "items",
        &[RowEdit::Update {
            key: id("4"),
            changes: vec![change("note", text("theirs"), text("mine"))],
        }],
        image,
    )
    .await;
    assert!(
        matches!(outcome, ApplyOutcome::Applied { updated: 1, .. }),
        "{image}: {outcome:?}"
    );
    assert_eq!(
        texts(
            other,
            "SELECT label, note FROM noila_edit.items WHERE id = 4"
        )
        .await,
        vec![row(&[Some("FOUR"), Some("mine")])],
        "{image}"
    );

    // Another session deleted the row: neither its delete nor its update finds it.
    run(other, "DELETE FROM noila_edit.items WHERE id = 4").await;
    for edit in [
        RowEdit::Delete { key: id("4") },
        RowEdit::Update {
            key: id("4"),
            changes: vec![change("note", text("mine"), text("again"))],
        },
    ] {
        let outcome = apply(session, "items", std::slice::from_ref(&edit), image).await;
        assert!(
            matches!(
                outcome,
                ApplyOutcome::RolledBack {
                    edit: 0,
                    reason: RollbackReason::Rows { rows: 0 },
                    ..
                }
            ),
            "{image}: {outcome:?}"
        );
    }
}

async fn refusals(session: &mut MySqlSession, other: &mut MySqlSession, image: ServerImage) {
    let all = "SELECT id, label, note, amount FROM noila_edit.items ORDER BY id";
    let snapshot = texts(other, all).await;
    // A duplicate key rolls back the delete before it.
    let outcome = apply(
        session,
        "items",
        &[
            RowEdit::Delete { key: id("3") },
            RowEdit::Insert {
                values: vec![value("id", number("5")), value("label", text("one"))],
            },
        ],
        image,
    )
    .await;
    match &outcome {
        ApplyOutcome::RolledBack {
            edit: 1,
            reason: RollbackReason::Failed(DbError::Server(error)),
            ..
        } => assert_eq!(error.code, "1062", "{image}: {error:?}"),
        other => panic!("{image}: not rolled back for the duplicate: {other:?}"),
    }
    assert_eq!(texts(other, all).await, snapshot, "{image}");

    // Without a strict SQL mode, the server cuts a value that does not fit and warns: nothing is applied. In the
    // default mode, which is strict on every server of the matrix, it refuses it.
    let bad = [RowEdit::Update {
        key: id("1"),
        changes: vec![change(
            "amount",
            number("12345678901234567890.0123456789"),
            text("12abc"),
        )],
    }];
    run(session, "SET SESSION sql_mode = ''").await;
    let outcome = apply(session, "items", &bad, image).await;
    assert!(
        matches!(
            outcome,
            ApplyOutcome::RolledBack {
                edit: 0,
                reason: RollbackReason::Warnings { count: 1.. },
                ..
            }
        ),
        "{image}: {outcome:?}"
    );
    run(session, "SET SESSION sql_mode = DEFAULT").await;
    let outcome = apply(session, "items", &bad, image).await;
    assert!(
        matches!(
            outcome,
            ApplyOutcome::RolledBack {
                edit: 0,
                reason: RollbackReason::Failed(DbError::Server(_)),
                ..
            }
        ),
        "{image}: {outcome:?}"
    );
    assert_eq!(texts(other, all).await, snapshot, "{image}");
}

async fn binary_key(session: &mut MySqlSession, other: &mut MySqlSession, image: ServerImage) {
    let outcome = apply(
        session,
        "tags",
        &[
            RowEdit::Update {
                key: vec![value("code", EditValue::Hex("0x00ff5c27".to_owned()))],
                changes: vec![change("name", text("bytes"), text("renamed"))],
            },
            RowEdit::Insert {
                values: vec![
                    value("code", EditValue::Hex("27275C5C".to_owned())),
                    value("name", text("quotes")),
                ],
            },
        ],
        image,
    )
    .await;
    assert!(
        matches!(
            outcome,
            ApplyOutcome::Applied {
                inserted: 1,
                updated: 1,
                ..
            }
        ),
        "{image}: {outcome:?}"
    );
    assert_eq!(
        texts(
            other,
            "SELECT code, name FROM noila_edit.tags ORDER BY name"
        )
        .await,
        vec![
            row(&[Some("[27, 27, 5C, 5C]"), Some("quotes")]),
            row(&[Some("[00, FF, 5C, 27]"), Some("renamed")]),
        ],
        "{image}"
    );
}
