//! Integration tests of a tab's manual transaction (T3.5, ADR-0033) on every server of the matrix: another session
//! sees the changes only after the commit; a rollback saves none; a failed apply undoes only itself; a change by
//! another session since the transaction's snapshot; a deadlock, after which the server has ended the whole
//! transaction; and a killed connection. The edits run through `noila-core`'s `apply_plan`, as the app runs them.
//!
//! They need Docker and the four images, so `pnpm check` compiles and ignores them; `pnpm check:int` runs them.

use noila_core::{
    ApplyError, ApplyIn, ApplyOutcome, Change, ColumnValue, DbError, DbSession, DbValue, EditValue,
    ExecOptions, ResultColumn, ResultSink, RollbackReason, RowEdit, StatementStatus, TableRef,
    TxMode, apply_plan, async_trait, plan_edits,
};
use noila_driver_mysql::{MySqlDialect, MySqlDriver, MySqlSession};
use noila_test_support::{ServerImage, TestServer};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_0_transactions() {
    transactions(ServerImage::MySql80).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_4_transactions() {
    transactions(ServerImage::MySql84).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_10_11_transactions() {
    transactions(ServerImage::MariaDb1011).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_11_8_transactions() {
    transactions(ServerImage::MariaDb118).await;
}

fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what}: {error}"),
    }
}

const SETUP: &str = "\
CREATE DATABASE noila_tx;
CREATE TABLE noila_tx.items (id INT NOT NULL PRIMARY KEY, note VARCHAR(40) NOT NULL);
INSERT INTO noila_tx.items VALUES (1, 'one'), (2, 'two'), (3, 'three');
CREATE TABLE noila_tx.weight (id INT NOT NULL PRIMARY KEY);";

async fn transactions(image: ServerImage) {
    let server = ok(
        TestServer::start(image).await,
        &format!("{image} did not start"),
    );
    ok(server.query(SETUP).await, "creating noila_tx");
    let mut session = open(&server).await;
    let mut other = open(&server).await;

    commits(&mut session, &mut other, image).await;
    rolls_back(&mut session, &mut other, image).await;
    undoes_a_failed_apply(&mut session, &mut other, image).await;
    concurrent_change(&mut session, &mut other, image).await;
    deadlock(&mut session, &mut other, image).await;
    killed(session, &mut other, &server).await;

    ok(Box::new(other).close().await, "closing the other session");
    ok(server.stop().await, &format!("{image} did not stop"));
}

async fn open(server: &TestServer) -> MySqlSession {
    let config = ok(server.connection_config().await, "the connection settings");
    ok(
        MySqlDriver::new().open(&config, &server.secrets()).await,
        "opening a session",
    )
}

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

/// The notes of the rows, in the order of their ids, as `session` sees them.
async fn notes(session: &mut MySqlSession) -> Vec<String> {
    run(session, "SELECT note FROM noila_tx.items ORDER BY id")
        .await
        .into_iter()
        .map(|row| match row.first() {
            Some(DbValue::Text(text)) => text.clone(),
            other => panic!("not a note: {other:?}"),
        })
        .collect()
}

fn id(id: u32) -> Vec<ColumnValue> {
    vec![ColumnValue {
        column: "id".to_owned(),
        value: EditValue::Number(id.to_string()),
    }]
}

fn update(row: u32, original: &str, note: &str) -> RowEdit {
    RowEdit::Update {
        key: id(row),
        changes: vec![Change {
            column: "note".to_owned(),
            original: EditValue::Text(original.to_owned()),
            value: EditValue::Text(note.to_owned()),
        }],
    }
}

fn insert(row: u32, note: &str) -> RowEdit {
    let mut values = id(row);
    values.push(ColumnValue {
        column: "note".to_owned(),
        value: EditValue::Text(note.to_owned()),
    });
    RowEdit::Insert { values }
}

async fn apply(
    session: &mut MySqlSession,
    edits: &[RowEdit],
    within: ApplyIn,
) -> Result<ApplyOutcome, ApplyError> {
    let table = TableRef {
        database: "noila_tx".to_owned(),
        name: "items".to_owned(),
    };
    let description = ok(session.describe_table(&table).await, "describing the table");
    let plan = ok(
        plan_edits(&MySqlDialect, &table, &description, edits),
        "planning the edits",
    );
    apply_plan(session, &plan, within).await
}

/// Applies `edits` in the open transaction, which must stay open.
async fn applied(session: &mut MySqlSession, edits: &[RowEdit], image: ServerImage) {
    let outcome = apply(session, edits, ApplyIn::OpenTransaction).await;
    assert!(
        matches!(
            outcome,
            Ok(ApplyOutcome::Applied {
                transaction_open: true,
                ..
            })
        ),
        "{image}: {outcome:?}"
    );
}

async fn begin(session: &mut MySqlSession) {
    assert!(!is_open(session).await, "a transaction is open already");
    ok(session.begin(TxMode::ReadWrite).await, "beginning");
    // The server says so at once, before the transaction's first statement.
    assert!(is_open(session).await, "no transaction after Begin");
}

async fn is_open(session: &mut MySqlSession) -> bool {
    ok(session.in_transaction().await, "the transaction's state")
}

async fn commits(session: &mut MySqlSession, other: &mut MySqlSession, image: ServerImage) {
    begin(session).await;
    applied(session, &[update(1, "one", "uno")], image).await;
    applied(session, &[insert(4, "four")], image).await;
    assert_eq!(notes(session).await, ["uno", "two", "three", "four"]);
    assert_eq!(notes(other).await, ["one", "two", "three"], "{image}");
    // An apply that expects no transaction runs nothing: beginning one would commit this one.
    assert_eq!(
        apply(session, &[insert(5, "five")], ApplyIn::OwnTransaction).await,
        Err(ApplyError::TransactionChanged { open: true }),
        "{image}"
    );
    assert_eq!(notes(other).await, ["one", "two", "three"], "{image}");
    ok(session.commit().await, "committing");
    assert!(!is_open(session).await, "{image}: open after the commit");
    assert_eq!(notes(other).await, ["uno", "two", "three", "four"]);
}

async fn rolls_back(session: &mut MySqlSession, other: &mut MySqlSession, image: ServerImage) {
    begin(session).await;
    let edits = [RowEdit::Delete { key: id(4) }, update(2, "two", "dos")];
    applied(session, &edits, image).await;
    assert_eq!(notes(session).await, ["uno", "dos", "three"]);
    ok(session.rollback().await, "rolling back");
    assert!(!is_open(session).await, "{image}: open after the rollback");
    for session in [session, other] {
        assert_eq!(
            notes(session).await,
            ["uno", "two", "three", "four"],
            "{image}"
        );
    }
}

/// A duplicate key undoes its own apply, also the statements before it, and nothing else of the transaction.
async fn undoes_a_failed_apply(
    session: &mut MySqlSession,
    other: &mut MySqlSession,
    image: ServerImage,
) {
    begin(session).await;
    applied(session, &[update(1, "uno", "eins")], image).await;
    let edits = [update(2, "two", "zwei"), insert(3, "again")];
    match apply(session, &edits, ApplyIn::OpenTransaction).await {
        Ok(ApplyOutcome::RolledBack {
            edit: 1,
            reason: RollbackReason::Failed(DbError::Server(error)),
            transaction_open: true,
            ..
        }) => assert_eq!(error.code, "1062", "{image}"),
        other => panic!("{image}: not undone for the duplicate key: {other:?}"),
    }
    assert!(is_open(session).await, "{image}");
    assert_eq!(notes(session).await, ["eins", "two", "three", "four"]);
    applied(session, &[update(2, "two", "deux")], image).await;
    ok(session.commit().await, "committing");
    assert_eq!(notes(other).await, ["eins", "deux", "three", "four"]);
}

/// Another session changes a row after the transaction read it. The transaction still reads the old row, and an
/// edit of it does not overwrite the change.
async fn concurrent_change(
    session: &mut MySqlSession,
    other: &mut MySqlSession,
    image: ServerImage,
) {
    begin(session).await;
    assert_eq!(notes(session).await, ["eins", "deux", "three", "four"]);
    run(
        other,
        "UPDATE noila_tx.items SET note = 'theirs' WHERE id = 3",
    )
    .await;
    let read = notes(session).await;
    assert_eq!(read, ["eins", "deux", "three", "four"], "{image}");
    let outcome = apply(
        session,
        &[update(3, "three", "mine")],
        ApplyIn::OpenTransaction,
    )
    .await;
    let open = is_open(session).await;
    match &outcome {
        Ok(ApplyOutcome::RolledBack {
            edit: 0,
            reason,
            transaction_open,
            ..
        }) => {
            assert_eq!(*transaction_open, open, "{image}: {reason:?}");
            if image == ServerImage::MariaDb118 {
                // `innodb_snapshot_isolation`, on by default since MariaDB 11.6: the server refuses the locking
                // read and rolls back the whole transaction.
                assert!(!open, "{image}: still open");
                assert!(
                    matches!(reason, RollbackReason::Failed(DbError::Server(error)) if error.code == "1020"),
                    "{image}: {reason:?}"
                );
            } else {
                assert!(open, "{image}: ended");
                assert_eq!(*reason, RollbackReason::Rows { rows: 0 }, "{image}");
            }
        }
        other => panic!("{image}: not rolled back for the change: {other:?}"),
    }
    ok(session.rollback().await, "rolling back");
    assert_eq!(notes(session).await, ["eins", "deux", "theirs", "four"]);
}

/// The server rolls back the whole transaction of a deadlock's victim, not only its statement.
async fn deadlock(session: &mut MySqlSession, other: &mut MySqlSession, image: ServerImage) {
    begin(session).await;
    applied(session, &[update(1, "eins", "lost")], image).await;
    ok(other.begin(TxMode::ReadWrite).await, "beginning");
    // InnoDB ends the transaction that changed fewer rows.
    let rows: Vec<String> = (1..=500).map(|id| format!("({id})")).collect();
    run(
        other,
        &format!("INSERT INTO noila_tx.weight VALUES {}", rows.join(",")),
    )
    .await;
    run(
        other,
        "UPDATE noila_tx.items SET note = 'winner' WHERE id = 2",
    )
    .await;
    let edits = [update(2, "deux", "never")];
    let (outcome, _) = tokio::join!(
        apply(session, &edits, ApplyIn::OpenTransaction),
        run(
            other,
            "UPDATE noila_tx.items SET note = 'winner' WHERE id = 1"
        ),
    );
    match outcome {
        Ok(ApplyOutcome::RolledBack {
            reason: RollbackReason::Failed(DbError::Server(error)),
            transaction_open: false,
            ..
        }) => assert_eq!(error.code, "1213", "{image}"),
        other => panic!("{image}: not ended by the deadlock: {other:?}"),
    }
    ok(other.commit().await, "committing");
    assert!(!is_open(session).await, "{image}: open after the deadlock");
    // An apply that expects the transaction runs nothing: without it, the edit would be saved at once.
    assert_eq!(
        apply(session, &[insert(6, "six")], ApplyIn::OpenTransaction).await,
        Err(ApplyError::TransactionChanged { open: false }),
        "{image}"
    );
    assert_eq!(
        notes(session).await,
        ["winner", "winner", "theirs", "four"],
        "{image}"
    );
}

/// A connection that ends takes its transaction with it.
async fn killed(mut session: MySqlSession, other: &mut MySqlSession, server: &TestServer) {
    let image = server.image();
    begin(&mut session).await;
    applied(&mut session, &[update(4, "four", "lost")], image).await;
    let Some(connection) = session.connection_id() else {
        panic!("an open session has no connection ID");
    };
    ok(server.query(&format!("KILL {connection}")).await, "KILL");
    match session.in_transaction().await {
        Err(error) => assert!(error.ends_session(), "{image}: {error:?}"),
        Ok(open) => panic!("{image}: a killed connection answered: {open}"),
    }
    assert_eq!(session.commit().await, Err(DbError::SessionClosed));
    // The server may still be rolling back; a locking read waits for it.
    run(
        other,
        "SELECT id FROM noila_tx.items WHERE id = 4 FOR UPDATE",
    )
    .await;
    assert_eq!(
        notes(other).await,
        ["winner", "winner", "theirs", "four"],
        "{image}"
    );
    ok(
        Box::new(session).close().await,
        "closing the killed session",
    );
}
