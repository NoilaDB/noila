//! Integration tests of copying rows and of reading whole values (T3.6, ADR-0034) on every server of the matrix:
//! the copied SQL `INSERT` statements put the same values into a copy of the table, for every type of
//! `noila_fixture` and its awkward values, also without backslash escapes and with ANSI quotes; the copied JSON is
//! JSON to the server; a value longer than the webview's preview is read whole by its row's key; result columns
//! report how many digits of a second's fraction their type holds; and bytes and bits are edited as the cell viewer
//! sends them.
//!
//! They need Docker and the four images, so `pnpm check` compiles and ignores them; `pnpm check:int` runs them.

use noila_core::{
    ApplyIn, ApplyOutcome, Change, ColumnValue, CopyFormat, CopyRows, CopyValue, DbError,
    DbSession, DbValue, EditValue, ExecOptions, ResultColumn, ResultSink, RowEdit, SqlDialect,
    StatementStatus, TableRef, apply_plan, async_trait, cell_value_sql, copy_text, plan_edits,
};
use noila_driver_mysql::{MySqlDialect, MySqlDriver, MySqlSession};
use noila_test_support::{ServerImage, TestServer};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_0_copies() {
    copies(ServerImage::MySql80).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_4_copies() {
    copies(ServerImage::MySql84).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_10_11_copies() {
    copies(ServerImage::MariaDb1011).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_11_8_copies() {
    copies(ServerImage::MariaDb118).await;
}

fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what}: {error}"),
    }
}

/// The copies of the fixture's tables, and a table of values that the fixture does not have.
const SETUP: &str = "\
CREATE DATABASE noila_copy;
CREATE TABLE noila_copy.all_types LIKE noila_fixture.all_types;
CREATE TABLE noila_copy.texts LIKE noila_fixture.texts;
CREATE TABLE noila_copy.zero_dates LIKE noila_fixture.zero_dates;
CREATE DATABASE noila_awkward;
CREATE TABLE noila_awkward.odd (
  `a``key` VARBINARY(20) NOT NULL PRIMARY KEY,
  big LONGBLOB NULL,
  place GEOMETRY NULL,
  flags BIT(12) NULL,
  short_time TIME(3) NULL,
  long_time DATETIME(6) NULL,
  number DOUBLE NULL,
  filled INT NOT NULL DEFAULT 7
) DEFAULT CHARSET = utf8mb4;
INSERT INTO noila_awkward.odd VALUES
  (X'00FF27', REPEAT(X'00FF275C', 25000), ST_GeomFromText('POINT(41.3 69.2)', 4326), b'100000000101',
   '-01:02:03.120', '2026-12-24 10:00:00', -1.5e-300, 1),
  (X'', X'', ST_GeomFromText('POINT(1 2)'), b'0', '838:59:59.000', '1000-01-01 00:00:00.000001', 0.1, 2);
CREATE TABLE noila_copy.odd LIKE noila_awkward.odd;";

async fn copies(image: ServerImage) {
    let server = ok(
        TestServer::start(image).await,
        &format!("{image} did not start"),
    );
    ok(server.query(SETUP).await, "creating the tables");
    let driver = MySqlDriver::new();
    let config = ok(server.connection_config().await, "the connection settings");
    let mut session = ok(
        driver.open(&config, &server.secrets()).await,
        "opening the tab's session",
    );

    for mode in [
        "@@GLOBAL.sql_mode",
        "'NO_BACKSLASH_ESCAPES'",
        "'ANSI_QUOTES'",
    ] {
        run(
            &mut session,
            &format!("SET SESSION sql_mode = {mode}; USE noila_copy"),
        )
        .await;
        inserts_the_same(&mut session, "noila_fixture", "all_types", image).await;
        inserts_the_same(&mut session, "noila_fixture", "texts", image).await;
        inserts_the_same(&mut session, "noila_awkward", "odd", image).await;
        // The server's default mode refuses zero dates.
        if !mode.starts_with('@') {
            inserts_the_same(&mut session, "noila_fixture", "zero_dates", image).await;
        }
    }
    run(&mut session, "SET SESSION sql_mode = @@GLOBAL.sql_mode").await;
    default_values(&mut session, image).await;
    json(&mut session, image).await;
    whole_value(&mut session, image).await;
    fraction_digits(&mut session, image).await;
    edits(&mut session, image).await;

    ok(Box::new(session).close().await, "closing the session");
    ok(server.stop().await, &format!("{image} did not stop"));
}

/// The columns and the rows of the last result.
#[derive(Default)]
struct Rows {
    columns: Vec<ResultColumn>,
    rows: Vec<Vec<DbValue>>,
}

#[async_trait]
impl ResultSink for Rows {
    async fn begin_result(&mut self, columns: &[ResultColumn]) -> Result<(), DbError> {
        self.columns = columns.to_vec();
        self.rows.clear();
        Ok(())
    }

    async fn rows(&mut self, rows: Vec<Vec<DbValue>>) -> Result<(), DbError> {
        self.rows.extend(rows);
        Ok(())
    }

    async fn end_statement(&mut self, status: &StatementStatus) -> Result<(), DbError> {
        assert!(
            matches!(status.warnings, None | Some(0)),
            "a statement of these tests left warnings: {status:?}"
        );
        Ok(())
    }
}

async fn run(session: &mut MySqlSession, sql: &str) -> Rows {
    let mut rows = Rows::default();
    let what: String = sql.chars().take(2_000).collect();
    ok(
        session
            .execute_stream(sql, ExecOptions::default(), &mut rows)
            .await,
        &what,
    );
    rows
}

async fn read(session: &mut MySqlSession, database: &str, name: &str) -> Rows {
    // By the first column, which is the key of each of these tables.
    run(
        session,
        &format!("SELECT * FROM {database}.{name} ORDER BY 1"),
    )
    .await
}

/// `value` as the app sends it to be copied (`execute/cells.rs` and `copy-model.ts`).
fn copied(value: &DbValue) -> CopyValue {
    let fraction = |microseconds: u32| format!("{microseconds:06}");
    match value {
        DbValue::Null => CopyValue::Null,
        DbValue::Int(int) => CopyValue::Exact(int.to_string()),
        DbValue::UInt(int) => CopyValue::Exact(int.to_string()),
        DbValue::Float(float) => CopyValue::Number(float.to_string()),
        DbValue::Double(double) => CopyValue::Number(format!("{double:e}")),
        DbValue::Decimal(text) => CopyValue::Exact(text.clone()),
        DbValue::Text(text) | DbValue::Enum(text) => CopyValue::Text(text.clone()),
        DbValue::Json(text) => CopyValue::Json(text.clone()),
        DbValue::Bytes(bytes) => CopyValue::Bytes(bytes.clone()),
        DbValue::Bit { bits, width } => {
            CopyValue::Bits(format!("{bits:0width$b}", width = usize::from(*width)))
        }
        DbValue::Year(year) => CopyValue::Number(format!("{year:04}")),
        DbValue::Date(date) => CopyValue::Text(format!(
            "{:04}-{:02}-{:02}",
            date.year, date.month, date.day
        )),
        DbValue::Time(time) => CopyValue::Text(format!(
            "{}{:02}:{:02}:{:02}.{}",
            if time.negative { "-" } else { "" },
            time.hours,
            time.minutes,
            time.seconds,
            fraction(time.microseconds)
        )),
        DbValue::DateTime(value) => CopyValue::Text(format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{}",
            value.date.year,
            value.date.month,
            value.date.day,
            value.hour,
            value.minute,
            value.second,
            fraction(value.microseconds)
        )),
        DbValue::Set(members) => CopyValue::Members(members.clone()),
        DbValue::Geometry { srid, wkb } => CopyValue::Geometry {
            srid: *srid,
            wkb: wkb.clone(),
        },
    }
}

fn to_copy(name: &str, rows: &Rows) -> CopyRows {
    CopyRows {
        table: name.to_owned(),
        columns: rows
            .columns
            .iter()
            .map(|column| column.name.clone())
            .collect(),
        rows: rows
            .rows
            .iter()
            .map(|row| row.iter().map(copied).collect())
            .collect(),
        timestamp_zone: Some("+00:00".to_owned()),
    }
}

/// Copies every row of the table as SQL, runs it in `noila_copy`, and compares what both tables hold.
async fn inserts_the_same(
    session: &mut MySqlSession,
    database: &str,
    name: &str,
    image: ServerImage,
) {
    run(session, &format!("TRUNCATE TABLE noila_copy.{name}")).await;
    let source = read(session, database, name).await;
    assert!(!source.rows.is_empty(), "{image}: {name} has no rows");
    let sql = ok(
        copy_text(
            &MySqlDialect,
            CopyFormat::SqlInsert,
            &to_copy(name, &source),
        ),
        &format!("{image}: copying {name}"),
    );
    run(session, &sql).await;
    let copy = read(session, "noila_copy", name).await;
    assert_eq!(copy.rows.len(), source.rows.len(), "{image}: {name}");
    for (copied, original) in copy.rows.iter().zip(&source.rows) {
        for ((copied, original), column) in copied.iter().zip(original).zip(&source.columns) {
            assert_eq!(copied, original, "{image}: {name}.{}", column.name);
        }
    }
}

/// A new row's cell without a value is copied as the column's default.
async fn default_values(session: &mut MySqlSession, image: ServerImage) {
    let rows = CopyRows {
        table: "odd".to_owned(),
        columns: vec!["a`key".to_owned(), "filled".to_owned(), "flags".to_owned()],
        rows: vec![vec![
            CopyValue::Bytes(b"new".to_vec()),
            CopyValue::Default,
            CopyValue::Default,
        ]],
        timestamp_zone: None,
    };
    let sql = ok(
        copy_text(&MySqlDialect, CopyFormat::SqlInsert, &rows),
        "copying a new row",
    );
    run(session, &sql).await;
    let read = run(
        session,
        "SELECT filled, flags FROM odd WHERE `a``key` = 'new'",
    )
    .await;
    assert_eq!(
        read.rows,
        [vec![DbValue::Int(7), DbValue::Null]],
        "{image}: {sql}"
    );
}

/// The server's own JSON parser reads the copy, and finds the text as it was.
async fn json(session: &mut MySqlSession, image: ServerImage) {
    for (database, name) in [
        ("noila_fixture", "all_types"),
        ("noila_fixture", "zero_dates"),
        ("noila_fixture", "texts"),
    ] {
        let source = read(session, database, name).await;
        let json = ok(
            copy_text(&MySqlDialect, CopyFormat::Json, &to_copy(name, &source)),
            &format!("{image}: copying {name} as JSON"),
        );
        let quoted = MySqlDialect.quote_string(&json);
        let valid = run(
            session,
            &format!("SELECT JSON_VALID({quoted}), JSON_LENGTH({quoted})"),
        )
        .await;
        let count = i64::try_from(source.rows.len()).unwrap_or_default();
        assert_eq!(
            valid.rows,
            [vec![DbValue::Int(1), DbValue::Int(count)]],
            "{image}: {json}"
        );
        if name == "texts" {
            let special = run(
                session,
                &format!("SELECT JSON_UNQUOTE(JSON_EXTRACT({quoted}, '$[6].value'))"),
            )
            .await;
            assert_eq!(special.rows[0][0], source.rows[6][2], "{image}: {json}");
        }
    }
}

fn odd() -> TableRef {
    TableRef {
        database: "noila_awkward".to_owned(),
        name: "odd".to_owned(),
    }
}

fn key(hex: &str) -> Vec<ColumnValue> {
    vec![ColumnValue {
        column: "a`key".to_owned(),
        value: EditValue::Hex(hex.to_owned()),
    }]
}

async fn whole_value(session: &mut MySqlSession, image: ServerImage) {
    let description = ok(session.describe_table(&odd()).await, "describing odd");
    let sql = ok(
        cell_value_sql(&MySqlDialect, &odd(), &description, &key("00ff27"), "big"),
        "the SELECT of the value",
    );
    let read = run(session, &sql).await;
    assert_eq!(
        read.rows,
        [vec![DbValue::Bytes(
            [0x00, 0xff, 0x27, 0x5c].repeat(25_000)
        )]],
        "{image}"
    );
    let place = ok(
        cell_value_sql(&MySqlDialect, &odd(), &description, &key("00ff27"), "place"),
        "the SELECT of the geometry",
    );
    match run(session, &place).await.rows.as_slice() {
        [row] => assert!(
            matches!(row.as_slice(), [DbValue::Geometry { srid: 4326, wkb }] if wkb.len() == 21),
            "{image}: {row:?}"
        ),
        rows => panic!("{image}: {rows:?}"),
    }
}

async fn fraction_digits(session: &mut MySqlSession, image: ServerImage) {
    let read = read(session, "noila_awkward", "odd").await;
    let digits: Vec<Option<u8>> = read
        .columns
        .iter()
        .map(|column| column.fraction_digits)
        .collect();
    assert_eq!(
        digits,
        [None, None, None, None, Some(3), Some(6), None, None],
        "{image}"
    );
}

/// The bytes and the bits that the cell viewer stages, with the values as they were read as the originals.
async fn edits(session: &mut MySqlSession, image: ServerImage) {
    let description = ok(session.describe_table(&odd()).await, "describing odd");
    let change = |original: &str| RowEdit::Update {
        key: key("00ff27"),
        changes: vec![
            Change {
                column: "big".to_owned(),
                original: EditValue::Hex("00ff275c".repeat(25_000)),
                value: EditValue::Hex("0027".to_owned()),
            },
            Change {
                column: "flags".to_owned(),
                original: EditValue::Number(original.to_owned()),
                value: EditValue::Number("4095".to_owned()),
            },
        ],
    };
    // The stored bits are 100000000101, which is 2053: another original changes nothing.
    for (original, applied) in [("5", false), ("2053", true)] {
        let plan = ok(
            plan_edits(&MySqlDialect, &odd(), &description, &[change(original)]),
            &format!("{image}: planning the edits"),
        );
        match apply_plan(session, &plan, ApplyIn::OwnTransaction).await {
            Ok(ApplyOutcome::Applied { .. }) if applied => {}
            Ok(ApplyOutcome::RolledBack { .. }) if !applied => {}
            outcome => panic!("{image}: with the original {original}: {outcome:?}"),
        }
    }
    let read = run(
        session,
        "SELECT big, flags FROM noila_awkward.odd WHERE `a``key` = X'00FF27'",
    )
    .await;
    assert_eq!(
        read.rows,
        [vec![
            DbValue::Bytes(vec![0x00, 0x27]),
            DbValue::Bit {
                bits: 4095,
                width: 12
            }
        ]],
        "{image}"
    );
}
