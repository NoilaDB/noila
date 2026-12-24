//! Integration tests of streamed execution (T3.1a, ADR-0028) on every server of the matrix: every data type of
//! `noila_fixture` as the sink receives it, chunks and the row limit, each statement's status in a batch, errors in
//! a batch, a failing sink, and a session whose call was dropped. Where MySQL and MariaDB differ, the expected values
//! are written per flavor.
//!
//! They need Docker and the four images, so `pnpm check` compiles and ignores them; `pnpm check:int` runs them.

use std::time::Duration;

use noila_core::{
    Date, DateTime, DbError, DbSession, DbValue, ExecOptions, ExecSummary, ResultColumn,
    ResultSink, ServerFlavor, StatementStatus, Time, async_trait,
};
use noila_driver_mysql::{MySqlDriver, MySqlSession};
use noila_test_support::{ServerImage, TestServer};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_0_streams() {
    streams(ServerImage::MySql80).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_4_streams() {
    streams(ServerImage::MySql84).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_10_11_streams() {
    streams(ServerImage::MariaDb1011).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_11_8_streams() {
    streams(ServerImage::MariaDb118).await;
}

/// The rows of `noila_fixture.big_rows` in these tests: enough for three chunks of 1,000.
const ROWS: u64 = 2_500;

async fn streams(image: ServerImage) {
    let server = ok(
        TestServer::start(image).await,
        &format!("{image} did not start"),
    );
    ok(server.generate_rows(ROWS).await, "generating big_rows");
    ok(
        server
            .query("CREATE DATABASE noila_stream; CREATE TABLE noila_stream.t (id INT AUTO_INCREMENT PRIMARY KEY, v INT)")
            .await,
        "creating noila_stream",
    );
    let driver = MySqlDriver::new();
    let config = ok(server.connection_config().await, "the connection settings");
    let mut session = ok(
        driver.open(&config, &server.secrets()).await,
        "opening a session",
    );

    all_types(&mut session, image).await;
    if image.flavor() == ServerFlavor::MariaDb {
        mariadb_types(&mut session, image).await;
    }
    texts(&mut session, image).await;
    zero_dates(&mut session, image).await;
    no_primary_key(&mut session, image).await;
    chunks_and_limits(&mut session, image).await;
    statuses(&mut session, image).await;
    errors(&mut session, image).await;
    failing_sink(&mut session, image).await;
    timeouts_come_later(&mut session, image).await;
    ok(Box::new(session).close().await, "closing the session");

    dropped_call(&driver, &server, image).await;
    ok(server.stop().await, &format!("{image} did not stop"));
}

/// The value of `result`; an error fails the test with `what` and the error.
#[track_caller]
fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what}: {error}"),
    }
}

/// What a sink received, in order.
#[derive(Debug, Clone, PartialEq)]
enum Event {
    Begin(Vec<ResultColumn>),
    Rows(Vec<Vec<DbValue>>),
    End(StatementStatus),
}

/// A sink that keeps every event. It fails on the chunk numbered `fail_at`, counted from 0, if set.
#[derive(Default)]
struct Collect {
    events: Vec<Event>,
    chunks: usize,
    fail_at: Option<usize>,
}

#[async_trait]
impl ResultSink for Collect {
    async fn begin_result(&mut self, columns: &[ResultColumn]) -> Result<(), DbError> {
        self.events.push(Event::Begin(columns.to_vec()));
        Ok(())
    }

    async fn rows(&mut self, rows: Vec<Vec<DbValue>>) -> Result<(), DbError> {
        if self.fail_at == Some(self.chunks) {
            return Err(DbError::ResultDelivery {
                message: "the test's sink stopped taking rows".to_owned(),
            });
        }
        self.chunks += 1;
        self.events.push(Event::Rows(rows));
        Ok(())
    }

    async fn end_statement(&mut self, status: &StatementStatus) -> Result<(), DbError> {
        self.events.push(Event::End(status.clone()));
        Ok(())
    }
}

/// One statement's result as a sink received it.
#[derive(Debug, Default, PartialEq)]
struct Statement {
    columns: Option<Vec<ResultColumn>>,
    chunks: Vec<usize>,
    rows: Vec<Vec<DbValue>>,
    status: Option<StatementStatus>,
}

/// The events grouped by statement, after checking that they come in the order of the contract.
fn statements(events: &[Event]) -> Vec<Statement> {
    let mut done = Vec::new();
    let mut current = Statement::default();
    for event in events {
        match event {
            Event::Begin(columns) => {
                assert!(
                    current.columns.is_none() && current.chunks.is_empty(),
                    "{events:?}"
                );
                current.columns = Some(columns.clone());
            }
            Event::Rows(rows) => {
                assert!(
                    current.columns.is_some(),
                    "rows before their columns: {events:?}"
                );
                assert!(!rows.is_empty(), "an empty chunk: {events:?}");
                current.chunks.push(rows.len());
                current.rows.extend(rows.iter().cloned());
            }
            Event::End(status) => {
                current.status = Some(status.clone());
                done.push(std::mem::take(&mut current));
            }
        }
    }
    assert_eq!(
        current,
        Statement::default(),
        "events after the last end: {events:?}"
    );
    done
}

async fn run(
    session: &mut MySqlSession,
    sql: &str,
    options: ExecOptions,
) -> (Result<ExecSummary, DbError>, Vec<Event>) {
    let mut sink = Collect::default();
    let result = session.execute_stream(sql, options, &mut sink).await;
    (result, sink.events)
}

/// The statements of `sql`, which must succeed, with all rows and the default chunk size.
async fn all(session: &mut MySqlSession, sql: &str, image: ServerImage) -> Vec<Statement> {
    let options = ExecOptions {
        row_limit: None,
        ..ExecOptions::default()
    };
    let (result, events) = run(session, sql, options).await;
    let summary = ok(result, &format!("{image}: {sql}"));
    let statements = statements(&events);
    assert_eq!(
        summary.statements as usize,
        statements.len(),
        "{image}: {sql}"
    );
    statements
}

/// The only result set of `sql`.
async fn query(
    session: &mut MySqlSession,
    sql: &str,
    image: ServerImage,
) -> (Vec<ResultColumn>, Vec<Vec<DbValue>>) {
    let mut statements = all(session, sql, image).await;
    assert_eq!(statements.len(), 1, "{image}: {sql}");
    let statement = statements.remove(0);
    (statement.columns.unwrap_or_default(), statement.rows)
}

/// A column as the driver describes it. A time type of `all_types` holds six fraction digits, the others none.
fn column(name: &str, type_name: &str) -> ResultColumn {
    let time = matches!(type_name, "TIME" | "DATETIME" | "TIMESTAMP");
    ResultColumn {
        name: name.to_owned(),
        type_name: type_name.to_owned(),
        fraction_digits: time.then_some(6),
    }
}

/// A column of a time type without a fraction of a second.
fn whole_seconds(name: &str, type_name: &str) -> ResultColumn {
    ResultColumn {
        fraction_digits: Some(0),
        ..column(name, type_name)
    }
}

fn text(value: &str) -> DbValue {
    DbValue::Text(value.to_owned())
}

fn decimal(value: &str) -> DbValue {
    DbValue::Decimal(value.to_owned())
}

fn bytes(value: &[u8]) -> DbValue {
    DbValue::Bytes(value.to_vec())
}

fn date(year: u16, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

fn at(day: Date, hour: u8, minute: u8, second: u8, microseconds: u32) -> DbValue {
    DbValue::DateTime(DateTime {
        date: day,
        hour,
        minute,
        second,
        microseconds,
    })
}

fn time(negative: bool, hours: u16, minutes: u8, seconds: u8, microseconds: u32) -> DbValue {
    DbValue::Time(Time {
        negative,
        hours,
        minutes,
        seconds,
        microseconds,
    })
}

/// The spatial columns of `all_types`.
const SPATIAL: [&str; 8] = [
    "c_geometry",
    "c_point",
    "c_linestring",
    "c_polygon",
    "c_multipoint",
    "c_multilinestring",
    "c_multipolygon",
    "c_geometrycollection",
];

/// Every column of `noila_fixture.all_types`: one row of the largest values, one of the smallest and empty ones, one
/// of NULLs. MySQL keeps JSON in its own format and writes it back normalized; on MariaDB JSON is LONGTEXT, so its
/// value is the text as written and its result type is TEXT (ADR-0024, ADR-0028).
async fn all_types(session: &mut MySqlSession, image: ServerImage) {
    let (columns, rows) = query(
        session,
        "SELECT * FROM noila_fixture.all_types ORDER BY id",
        image,
    )
    .await;
    let mysql = image.flavor() == ServerFlavor::MySql;
    let json_type = if mysql { "JSON" } else { "TEXT" };
    let mut expected_columns = vec![
        column("id", "INT"),
        column("c_tinyint", "TINYINT"),
        column("c_tinyint_unsigned", "TINYINT UNSIGNED"),
        column("c_bool", "TINYINT"),
        column("c_smallint", "SMALLINT"),
        column("c_smallint_unsigned", "SMALLINT UNSIGNED"),
        column("c_mediumint", "MEDIUMINT"),
        column("c_mediumint_unsigned", "MEDIUMINT UNSIGNED"),
        column("c_int", "INT"),
        column("c_int_unsigned", "INT UNSIGNED"),
        column("c_bigint", "BIGINT"),
        column("c_bigint_unsigned", "BIGINT UNSIGNED"),
        column("c_decimal", "DECIMAL"),
        column("c_money", "DECIMAL"),
        column("c_float", "FLOAT"),
        column("c_double", "DOUBLE"),
        column("c_bit1", "BIT"),
        column("c_bit64", "BIT"),
        column("c_date", "DATE"),
        column("c_time", "TIME"),
        column("c_datetime", "DATETIME"),
        column("c_timestamp", "TIMESTAMP"),
        column("c_year", "YEAR"),
        column("c_char", "CHAR"),
        column("c_varchar", "VARCHAR"),
        column("c_varchar_bin", "VARCHAR"),
        column("c_latin1", "VARCHAR"),
        column("c_tinytext", "TEXT"),
        column("c_text", "TEXT"),
        column("c_mediumtext", "TEXT"),
        column("c_longtext", "TEXT"),
        column("c_binary", "BINARY"),
        column("c_varbinary", "VARBINARY"),
        column("c_tinyblob", "BLOB"),
        column("c_blob", "BLOB"),
        column("c_mediumblob", "BLOB"),
        column("c_longblob", "BLOB"),
        column("c_enum", "ENUM"),
        column("c_set", "SET"),
        column("c_json", json_type),
    ];
    expected_columns.extend(SPATIAL.iter().map(|name| column(name, "GEOMETRY")));
    assert_eq!(columns, expected_columns, "{image}");

    let json = |mysql_text: &str, mariadb_text: &str| {
        if mysql {
            DbValue::Json(mysql_text.to_owned())
        } else {
            text(mariadb_text)
        }
    };
    let first = vec![
        DbValue::Int(1),
        DbValue::Int(-1),
        DbValue::UInt(200),
        DbValue::Int(1),
        DbValue::Int(-300),
        DbValue::UInt(60_000),
        DbValue::Int(-8_000_000),
        DbValue::UInt(16_000_000),
        DbValue::Int(-2_000_000_000),
        DbValue::UInt(4_000_000_000),
        DbValue::Int(-9_000_000_000_000_000_000),
        DbValue::UInt(18_000_000_000_000_000_000),
        decimal("12345.678901234567890123456789012345"),
        decimal("19.99"),
        DbValue::Float(3.25),
        // The fixture stores e, written as 2.718281828459045.
        DbValue::Double(std::f64::consts::E),
        DbValue::Bit { bits: 1, width: 1 },
        DbValue::Bit {
            bits: 0xAAAA_AAAA_AAAA_AAAA,
            width: 64,
        },
        DbValue::Date(date(2026, 12, 12)),
        time(false, 13, 45, 30, 123_456),
        at(date(2026, 12, 12), 13, 45, 30, 123_456),
        at(date(2026, 12, 12), 13, 45, 30, 123_456),
        DbValue::Year(2026),
        text("char"),
        text("Oʻzbekiston, Ўзбекистон, 😀"),
        text("Binary Collation"),
        text("café"),
        text("tiny text"),
        text("text"),
        text("medium text"),
        text("long text"),
        bytes(&[
            0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD,
            0xEE, 0xFF,
        ]),
        bytes(&[0xDE, 0xAD, 0xBE, 0xEF]),
        bytes(&[0x01]),
        bytes(&[0x01, 0x02]),
        bytes(&[0x01, 0x02, 0x03]),
        bytes(&[0x01, 0x02, 0x03, 0x04]),
        DbValue::Enum("medium".to_owned()),
        DbValue::Set(vec!["red".to_owned(), "blue".to_owned()]),
        json(
            r#"{"n": 1, "name": "Noila", "tags": ["a", "b"]}"#,
            r#"{"name": "Noila", "tags": ["a", "b"], "n": 1}"#,
        ),
    ];
    let second = vec![
        DbValue::Int(2),
        DbValue::Int(-128),
        DbValue::UInt(255),
        DbValue::Int(0),
        DbValue::Int(-32_768),
        DbValue::UInt(65_535),
        DbValue::Int(-8_388_608),
        DbValue::UInt(16_777_215),
        DbValue::Int(-2_147_483_648),
        DbValue::UInt(4_294_967_295),
        DbValue::Int(i64::MIN),
        DbValue::UInt(u64::MAX),
        decimal("99999999999999999999999999999999999.999999999999999999999999999999"),
        decimal("-99999999.99"),
        DbValue::Float(0.0),
        DbValue::Double(f64::MAX),
        DbValue::Bit { bits: 0, width: 1 },
        DbValue::Bit {
            bits: u64::MAX,
            width: 64,
        },
        DbValue::Date(date(1000, 1, 1)),
        time(true, 838, 59, 59, 0),
        at(date(9999, 12, 31), 23, 59, 59, 999_999),
        at(date(1970, 1, 1), 0, 0, 1, 0),
        DbValue::Year(2155),
        text(""),
        text(""),
        text(""),
        text(""),
        text(""),
        text(""),
        text(""),
        text(""),
        bytes(&[0; 16]),
        bytes(&[]),
        bytes(&[]),
        bytes(&[]),
        bytes(&[]),
        bytes(&[]),
        DbValue::Enum("large".to_owned()),
        DbValue::Set(Vec::new()),
        json("[]", "[]"),
    ];
    assert_eq!(rows.len(), 3, "{image}");
    let spatial_from = first.len();
    for (index, expected) in [first, second].into_iter().enumerate() {
        let row = &rows[index];
        assert_eq!(row.len(), columns.len(), "{image}: row {index}");
        for (position, value) in expected.iter().enumerate() {
            assert_eq!(
                &row[position], value,
                "{image}: row {index}, column {}",
                columns[position].name
            );
        }
    }
    assert!(
        rows[2][1..].iter().all(|value| *value == DbValue::Null),
        "{image}: {:?}",
        rows[2]
    );

    // Each spatial value is its SRID and the server's own WKB of it.
    let wkb_columns = SPATIAL
        .iter()
        .map(|name| format!("ST_SRID({name}), ST_AsBinary({name})"))
        .collect::<Vec<_>>()
        .join(", ");
    let (_, reference) = query(
        session,
        &format!("SELECT {wkb_columns} FROM noila_fixture.all_types WHERE id < 3 ORDER BY id"),
        image,
    )
    .await;
    for (index, row) in reference.iter().enumerate() {
        for position in 0..SPATIAL.len() {
            let srid = match &row[2 * position] {
                DbValue::Int(srid) => u32::try_from(*srid).unwrap_or(u32::MAX),
                DbValue::UInt(srid) => u32::try_from(*srid).unwrap_or(u32::MAX),
                other => panic!("{image}: ST_SRID returned {other:?}"),
            };
            let DbValue::Bytes(wkb) = &row[2 * position + 1] else {
                panic!("{image}: ST_AsBinary returned {:?}", row[2 * position + 1]);
            };
            assert_eq!(
                rows[index][spatial_from + position],
                DbValue::Geometry {
                    srid,
                    wkb: wkb.clone()
                },
                "{image}: row {index}, {}",
                SPATIAL[position]
            );
        }
    }
    // POINT(1 2) by hand: little-endian, type 1, then x and y.
    let mut point = vec![0x01, 0x01, 0x00, 0x00, 0x00];
    point.extend_from_slice(&1.0_f64.to_le_bytes());
    point.extend_from_slice(&2.0_f64.to_le_bytes());
    assert_eq!(
        rows[0][spatial_from],
        DbValue::Geometry {
            srid: 0,
            wkb: point
        },
        "{image}"
    );
}

/// The types that only MariaDB has. They arrive as the server's text, with the type of the column they are made of.
async fn mariadb_types(session: &mut MySqlSession, image: ServerImage) {
    let (columns, rows) = query(
        session,
        "SELECT id, c_inet6, c_uuid FROM noila_fixture.mariadb_types ORDER BY id",
        image,
    )
    .await;
    assert_eq!(
        columns,
        vec![
            column("id", "INT"),
            column("c_inet6", "CHAR"),
            column("c_uuid", "CHAR")
        ],
        "{image}"
    );
    assert_eq!(
        rows,
        vec![
            vec![
                DbValue::Int(1),
                text("2001:db8::1"),
                text("123e4567-e89b-12d3-a456-426614174000"),
            ],
            vec![DbValue::Int(2), DbValue::Null, DbValue::Null],
        ],
        "{image}"
    );
    if image == ServerImage::MariaDb118 {
        let (columns, rows) = query(
            session,
            "SELECT c_inet4, c_vector FROM noila_fixture.mariadb_types WHERE id = 1",
            image,
        )
        .await;
        assert_eq!(
            columns,
            vec![column("c_inet4", "CHAR"), column("c_vector", "VARBINARY")],
            "{image}"
        );
        let vector: Vec<u8> = [1.0_f32, 2.0, 3.0]
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        assert_eq!(
            rows,
            vec![vec![text("192.0.2.1"), DbValue::Bytes(vector)]],
            "{image}"
        );
    }
}

async fn texts(session: &mut MySqlSession, image: ServerImage) {
    let (_, rows) = query(
        session,
        "SELECT label, value FROM noila_fixture.texts ORDER BY id",
        image,
    )
    .await;
    let expected = [
        (
            "uzbek_latin",
            Some("Oʻzbekiston Respublikasi, gʻalaba, maʼno"),
        ),
        (
            "uzbek_cyrillic",
            Some("Ўзбекистон Республикаси, ғалаба, ҳаёт"),
        ),
        ("russian", Some("Привет, мир! Ёлка и щука.")),
        ("emoji", Some("😀 🚀 👨‍👩‍👧 🇺🇿")),
        ("empty", Some("")),
        ("null", None),
        (
            "special",
            Some("tab\there, newline\nhere, quote ' and backslash \\"),
        ),
        ("mixed", Some("Noila: Oʻzbek, Русский, English 😀")),
    ];
    let expected: Vec<Vec<DbValue>> = expected
        .iter()
        .map(|(label, value)| vec![text(label), value.map_or(DbValue::Null, text)])
        .collect();
    assert_eq!(rows, expected, "{image}");
}

async fn zero_dates(session: &mut MySqlSession, image: ServerImage) {
    let (columns, rows) = query(
        session,
        "SELECT c_date, c_datetime, c_timestamp, c_year, c_time FROM noila_fixture.zero_dates ORDER BY id",
        image,
    )
    .await;
    assert_eq!(
        columns,
        vec![
            column("c_date", "DATE"),
            whole_seconds("c_datetime", "DATETIME"),
            whole_seconds("c_timestamp", "TIMESTAMP"),
            column("c_year", "YEAR"),
            whole_seconds("c_time", "TIME"),
        ],
        "{image}"
    );
    let zero = date(0, 0, 0);
    assert_eq!(
        rows,
        vec![
            vec![
                DbValue::Date(zero),
                at(zero, 0, 0, 0, 0),
                at(zero, 0, 0, 0, 0),
                DbValue::Year(0),
                time(false, 0, 0, 0, 0),
            ],
            vec![
                DbValue::Date(date(2026, 0, 0)),
                at(date(2026, 12, 0), 10, 0, 0, 0),
                DbValue::Null,
                DbValue::Null,
                time(false, 838, 59, 59, 0),
            ],
            vec![DbValue::Null; 5],
        ],
        "{image}"
    );
}

async fn no_primary_key(session: &mut MySqlSession, image: ServerImage) {
    let (_, rows) = query(
        session,
        "SELECT a, b FROM noila_fixture.no_primary_key ORDER BY a IS NULL, a, b IS NULL",
        image,
    )
    .await;
    assert_eq!(
        rows,
        vec![
            vec![DbValue::Int(1), text("same")],
            vec![DbValue::Int(1), text("same")],
            vec![DbValue::Int(2), DbValue::Null],
            vec![DbValue::Null, DbValue::Null],
        ],
        "{image}"
    );
}

/// Chunks of `chunk_rows`, the row limit per result set, and a batch that goes on after a cut result.
async fn chunks_and_limits(session: &mut MySqlSession, image: ServerImage) {
    let ids = "SELECT id FROM noila_fixture.big_rows ORDER BY id";
    let id = |n: u64| vec![DbValue::UInt(n)];

    let (result, events) = run(
        session,
        ids,
        ExecOptions {
            row_limit: None,
            ..ExecOptions::default()
        },
    )
    .await;
    ok(result, &format!("{image}: all rows"));
    let all = statements(&events);
    assert_eq!(all.len(), 1, "{image}");
    assert_eq!(all[0].chunks, vec![1_000, 1_000, 500], "{image}");
    assert_eq!(
        all[0].rows,
        (1..=ROWS).map(id).collect::<Vec<_>>(),
        "{image}"
    );
    let status = all[0].status.clone().unwrap_or_default();
    assert_eq!((status.rows, status.truncated), (ROWS, false), "{image}");

    // The default: 1,000 rows, then the rest is read and dropped, and the next statement still runs.
    let (result, events) = run(
        session,
        &format!("{ids}; SELECT COUNT(*) AS n FROM noila_fixture.big_rows"),
        ExecOptions::default(),
    )
    .await;
    let summary = ok(result, &format!("{image}: the default limit"));
    assert_eq!(summary.statements, 2, "{image}");
    let limited = statements(&events);
    assert_eq!(limited[0].chunks, vec![1_000], "{image}");
    assert_eq!(
        limited[0].rows,
        (1..=1_000).map(id).collect::<Vec<_>>(),
        "{image}"
    );
    let status = limited[0].status.clone().unwrap_or_default();
    assert_eq!((status.rows, status.truncated), (1_000, true), "{image}");
    assert_eq!(limited[1].rows, vec![vec![DbValue::Int(2_500)]], "{image}");
    assert!(
        !limited[1].status.clone().unwrap_or_default().truncated,
        "{image}"
    );

    // Chunks that do not divide the limit, a limit of exactly the row count, and a limit of 0.
    let options = |row_limit, chunk_rows| ExecOptions {
        row_limit: Some(row_limit),
        chunk_rows,
        timeout: None,
    };
    let (result, events) = run(session, ids, options(1_200, 7)).await;
    ok(result, &format!("{image}: chunks of 7"));
    let small = statements(&events);
    let mut expected_chunks = vec![7; 171];
    expected_chunks.push(3);
    assert_eq!(small[0].chunks, expected_chunks, "{image}");
    assert_eq!(small[0].rows.last(), Some(&id(1_200)), "{image}");
    assert!(
        small[0].status.clone().unwrap_or_default().truncated,
        "{image}"
    );

    let (result, events) = run(session, ids, options(ROWS, 1_000)).await;
    ok(result, &format!("{image}: a limit of the row count"));
    let exact = statements(&events);
    let status = exact[0].status.clone().unwrap_or_default();
    assert_eq!((status.rows, status.truncated), (ROWS, false), "{image}");

    let (result, events) = run(session, ids, options(0, 1_000)).await;
    ok(result, &format!("{image}: a limit of 0"));
    let none = statements(&events);
    assert_eq!(
        none[0].columns,
        Some(vec![column("id", "BIGINT UNSIGNED")]),
        "{image}"
    );
    assert!(none[0].chunks.is_empty(), "{image}");
    let status = none[0].status.clone().unwrap_or_default();
    assert_eq!((status.rows, status.truncated), (0, true), "{image}");

    // An empty result set has its columns and no chunk.
    let (columns, rows) = query(
        session,
        "SELECT id, label FROM noila_fixture.big_rows WHERE id = 0",
        image,
    )
    .await;
    assert_eq!(
        columns,
        vec![column("id", "BIGINT UNSIGNED"), column("label", "VARCHAR")],
        "{image}"
    );
    assert!(rows.is_empty(), "{image}");
}

/// Each statement's status is its own (ADR-0004 point 5): affected rows, the generated ID and the info of each
/// statement without rows, and the warnings of each result set, unless a statement without rows follows it.
async fn statuses(session: &mut MySqlSession, image: ServerImage) {
    let statements = all(
        session,
        "INSERT INTO noila_stream.t (v) VALUES (1), (2), (3); \
         SELECT 1/0 AS d; \
         SELECT v FROM noila_stream.t ORDER BY id; \
         UPDATE noila_stream.t SET v = v + 10 WHERE v >= 2; \
         SELECT 1/0 AS d; \
         DO 1",
        image,
    )
    .await;
    assert_eq!(statements.len(), 6, "{image}");
    let status = |index: usize| statements[index].status.clone().unwrap_or_default();
    assert_eq!(
        status(0),
        StatementStatus {
            affected_rows: 3,
            last_insert_id: Some(1),
            warnings: Some(0),
            info: Some("Records: 3  Duplicates: 0  Warnings: 0".to_owned()),
            rows: 0,
            truncated: false,
        },
        "{image}"
    );
    // A result set before a result set: its own warning, the division by zero.
    assert_eq!(statements[1].rows, vec![vec![DbValue::Null]], "{image}");
    assert_eq!(
        status(1),
        StatementStatus {
            warnings: Some(1),
            rows: 1,
            ..StatementStatus::default()
        },
        "{image}"
    );
    // A result set before a statement without rows: its warnings cannot be read.
    assert_eq!(
        status(2),
        StatementStatus {
            warnings: None,
            rows: 3,
            ..StatementStatus::default()
        },
        "{image}"
    );
    assert_eq!(
        status(3),
        StatementStatus {
            affected_rows: 2,
            last_insert_id: None,
            warnings: Some(0),
            info: Some("Rows matched: 2  Changed: 2  Warnings: 0".to_owned()),
            rows: 0,
            truncated: false,
        },
        "{image}"
    );
    assert_eq!(status(4).warnings, None, "{image}");
    assert_eq!(
        status(5),
        StatementStatus {
            warnings: Some(0),
            ..StatementStatus::default()
        },
        "{image}"
    );
    // The last result set of a batch keeps its warning.
    let last = all(session, "DO 1; SELECT 1/0 AS d", image).await;
    assert_eq!(
        last[1].status.clone().unwrap_or_default().warnings,
        Some(1),
        "{image}"
    );
}

/// An error ends the call with the failing statement's error, after the statements before it; the next call is not
/// affected by it (ADR-0004 point 5).
async fn errors(session: &mut MySqlSession, image: ServerImage) {
    let (result, events) = run(
        session,
        "SELECT 1 AS a; SELECT * FROM noila_fixture.missing; SELECT 2 AS b",
        ExecOptions::default(),
    )
    .await;
    match result {
        Err(DbError::Server(error)) => assert_eq!(error.code, "1146", "{image}: {error:?}"),
        other => panic!("{image}: {other:?}"),
    }
    // The first result set's rows arrived. Its end may not: the error was read right after its last row.
    assert!(
        matches!(events.first(), Some(Event::Begin(columns)) if columns.len() == 1 && columns[0].name == "a"),
        "{image}: {events:?}"
    );
    assert_eq!(
        events.get(1),
        Some(&Event::Rows(vec![vec![DbValue::Int(1)]])),
        "{image}"
    );
    assert!(events.len() <= 3, "{image}: {events:?}");

    let (_, after) = query(session, "SELECT 3 AS c", image).await;
    assert_eq!(after, vec![vec![DbValue::Int(3)]], "{image}");

    let (result, events) = run(session, "SELEC 1", ExecOptions::default()).await;
    match result {
        Err(DbError::Server(error)) => assert_eq!(error.code, "1064", "{image}: {error:?}"),
        other => panic!("{image}: {other:?}"),
    }
    assert!(events.is_empty(), "{image}: {events:?}");
    let (_, after) = query(session, "SELECT 4 AS d", image).await;
    assert_eq!(after, vec![vec![DbValue::Int(4)]], "{image}");
}

/// A sink that fails ends the call with its error. The rest of the batch is read, and still runs on the server
/// (ADR-0028); the session stays open, and the error of a later statement in that batch is not reported for the next
/// call (ADR-0004 point 5).
async fn failing_sink(session: &mut MySqlSession, image: ServerImage) {
    let mut sink = Collect {
        fail_at: Some(1),
        ..Collect::default()
    };
    let result = session
        .execute_stream(
            "SELECT id FROM noila_fixture.big_rows ORDER BY id; INSERT INTO noila_stream.t (v) VALUES (99); \
             SELECT * FROM noila_fixture.missing",
            ExecOptions { row_limit: None, ..ExecOptions::default() },
            &mut sink,
        )
        .await;
    assert!(
        matches!(result, Err(DbError::ResultDelivery { .. })),
        "{image}: {result:?}"
    );
    // The columns and the first chunk arrived, and no end: the call stopped at the second chunk.
    assert_eq!(sink.events.len(), 2, "{image}: {:?}", sink.events);
    assert!(
        matches!(&sink.events[1], Event::Rows(rows) if rows.len() == 1_000),
        "{image}"
    );
    assert_eq!(sink.chunks, 1, "{image}");
    let (_, after) = query(
        session,
        "SELECT COUNT(*) AS n FROM noila_stream.t WHERE v = 99",
        image,
    )
    .await;
    assert_eq!(after, vec![vec![DbValue::Int(1)]], "{image}");
}

async fn timeouts_come_later(session: &mut MySqlSession, image: ServerImage) {
    let options = ExecOptions {
        timeout: Some(Duration::from_secs(5)),
        ..ExecOptions::default()
    };
    let (result, events) = run(session, "SELECT 1", options).await;
    assert!(
        matches!(result, Err(DbError::NotSupportedYet { .. })),
        "{image}: {result:?}"
    );
    assert!(events.is_empty(), "{image}");
    let (_, after) = query(session, "SELECT 5 AS e", image).await;
    assert_eq!(after, vec![vec![DbValue::Int(5)]], "{image}");
}

/// A sink that never takes the first chunk.
struct Stuck;

#[async_trait]
impl ResultSink for Stuck {
    async fn begin_result(&mut self, _columns: &[ResultColumn]) -> Result<(), DbError> {
        Ok(())
    }

    async fn rows(&mut self, _rows: Vec<Vec<DbValue>>) -> Result<(), DbError> {
        std::future::pending().await
    }

    async fn end_statement(&mut self, _status: &StatementStatus) -> Result<(), DbError> {
        Ok(())
    }
}

/// A call whose future is dropped while rows are on their way leaves the connection in the middle of a reply, so
/// the session is closed and never used again (ADR-0004 point 5).
async fn dropped_call(driver: &MySqlDriver, server: &TestServer, image: ServerImage) {
    let config = ok(server.connection_config().await, "the connection settings");
    let mut session = ok(
        driver.open(&config, &server.secrets()).await,
        "opening a session",
    );
    let options = ExecOptions {
        row_limit: None,
        ..ExecOptions::default()
    };
    let mut stuck = Stuck;
    let call = session.execute_stream("SELECT id FROM noila_fixture.big_rows", options, &mut stuck);
    assert!(
        tokio::time::timeout(Duration::from_millis(500), call)
            .await
            .is_err(),
        "{image}: the stuck call finished"
    );
    let (result, events) = run(&mut session, "SELECT 1", ExecOptions::default()).await;
    assert!(
        matches!(result, Err(DbError::SessionClosed)),
        "{image}: {result:?}"
    );
    assert!(events.is_empty(), "{image}");
    assert!(!session.is_open(), "{image}");
    ok(
        Box::new(session).close().await,
        "closing the dropped session",
    );
}
