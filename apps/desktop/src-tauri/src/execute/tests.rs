use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use noila_core::{
    CancelHandle, CancelQuery, DatabaseInfo, Date, DateTime, DbError, DbSession, DbValue,
    ExecOptions, ExecSummary, ObjectInfo, ObjectKind, ObjectRef, ResultColumn, ResultSink, Scope,
    ServerError, ServerFlavor, ServerInfo, ServerVersion, StatementStatus, TableDescription,
    TableRef, Time, TxMode,
};
use serde_json::{Value, json};
use tauri::ipc::{Channel, InvokeResponseBody};
use tokio::sync::mpsc;

use super::browse::{
    BrowseRequest, FilterItem, FilterOperatorItem, FilterValueItem, MAX_PAGE_ROWS, SortItem,
};
use super::cells::{Cell, MAX_SAFE_INTEGER, PREVIEW_BYTES};
use super::{
    ACK_TIMEOUT, Credits, ExecEvent, ExecuteOptions, Executions, Query, ROWS_IN_FLIGHT, run,
};
use crate::sessions::{ConnectResult, Connected, ServerSummary, Sessions};
use crate::test_support::{CapturedLog, log_on_this_thread};

// The transport rules (MASTER.md §7.3).

fn wire(value: DbValue) -> Value {
    serde_json::to_value(Cell::new(value, None)).unwrap()
}

fn wire_text(value: DbValue) -> String {
    serde_json::to_string(&Cell::new(value, None)).unwrap()
}

#[test]
fn null_is_null_and_empty_text_is_text() {
    assert_eq!(wire(DbValue::Null), Value::Null);
    assert_eq!(wire(DbValue::Text(String::new())), json!(""));
    assert_eq!(
        wire(DbValue::Text("ünïcödé 😀".to_owned())),
        json!("ünïcödé 😀")
    );
}

#[test]
fn integers_beyond_2_53_travel_as_text() {
    assert_eq!(wire(DbValue::Int(0)), json!(0));
    assert_eq!(wire(DbValue::Int(-128)), json!(-128));
    assert_eq!(
        wire(DbValue::Int(MAX_SAFE_INTEGER)),
        json!(9_007_199_254_740_991_i64)
    );
    assert_eq!(
        wire(DbValue::Int(-MAX_SAFE_INTEGER)),
        json!(-9_007_199_254_740_991_i64)
    );
    assert_eq!(
        wire(DbValue::Int(MAX_SAFE_INTEGER + 1)),
        json!("9007199254740992")
    );
    assert_eq!(
        wire(DbValue::Int(-MAX_SAFE_INTEGER - 1)),
        json!("-9007199254740992")
    );
    assert_eq!(wire(DbValue::Int(i64::MIN)), json!("-9223372036854775808"));
    assert_eq!(
        wire(DbValue::UInt(9_007_199_254_740_991)),
        json!(9_007_199_254_740_991_u64)
    );
    assert_eq!(
        wire(DbValue::UInt(9_007_199_254_740_992)),
        json!("9007199254740992")
    );
    assert_eq!(wire(DbValue::UInt(u64::MAX)), json!("18446744073709551615"));
}

#[test]
fn decimals_travel_as_their_text() {
    assert_eq!(
        wire(DbValue::Decimal(
            "12345678901234567890.1234567890".to_owned()
        )),
        json!("12345678901234567890.1234567890")
    );
    assert_eq!(wire(DbValue::Decimal("-0.00".to_owned())), json!("-0.00"));
}

#[test]
fn floats_keep_their_shortest_digits() {
    assert_eq!(wire_text(DbValue::Float(0.3)), "0.3");
    assert_eq!(wire_text(DbValue::Float(-1.5e-7)), "-1.5e-7");
    assert_eq!(wire_text(DbValue::Double(0.1)), "0.1");
    assert_eq!(
        wire_text(DbValue::Double(std::f64::consts::E)),
        "2.718281828459045"
    );
    assert_eq!(wire_text(DbValue::Double(1e300)), "1e+300");
    // serde would write these as null, which is SQL NULL here; they travel as text.
    assert_eq!(wire(DbValue::Float(f32::NAN)), json!("NaN"));
    assert_eq!(wire(DbValue::Double(f64::INFINITY)), json!("inf"));
    assert_eq!(wire(DbValue::Double(f64::NEG_INFINITY)), json!("-inf"));
}

#[test]
fn binary_values_travel_as_their_length_and_a_preview() {
    assert_eq!(
        wire(DbValue::Bytes(vec![0x00, 0x01, 0xab, 0xff])),
        json!({ "byteLength": 4, "preview": "0001abff" })
    );
    assert_eq!(
        wire(DbValue::Bytes(Vec::new())),
        json!({ "byteLength": 0, "preview": "" })
    );
    let large: Vec<u8> = (0..=255).cycle().take(100_000).collect();
    let cell = wire(DbValue::Bytes(large));
    assert_eq!(cell["byteLength"], json!(100_000));
    let preview = cell["preview"].as_str().unwrap();
    assert_eq!(preview.len(), PREVIEW_BYTES * 2);
    assert!(preview.starts_with("000102030405"));
}

#[test]
fn geometry_travels_with_its_srid_and_a_preview_of_its_wkb() {
    // POINT(1 2): little-endian, type 1, then two doubles.
    let mut wkb = vec![0x01, 0x01, 0x00, 0x00, 0x00];
    wkb.extend_from_slice(&1.0_f64.to_le_bytes());
    wkb.extend_from_slice(&2.0_f64.to_le_bytes());
    assert_eq!(
        wire(DbValue::Geometry { srid: 4326, wkb }),
        json!({
            "srid": 4326,
            "byteLength": 21,
            "preview": "0101000000000000000000f03f0000000000000040",
        })
    );
}

#[test]
fn bits_travel_as_their_digits() {
    assert_eq!(
        wire(DbValue::Bit {
            bits: 0b101,
            width: 3
        }),
        json!("101")
    );
    assert_eq!(
        wire(DbValue::Bit {
            bits: 0b101,
            width: 8
        }),
        json!("00000101")
    );
    assert_eq!(wire(DbValue::Bit { bits: 0, width: 1 }), json!("0"));
    assert_eq!(wire(DbValue::Bit { bits: 1, width: 1 }), json!("1"));
    assert_eq!(
        wire(DbValue::Bit {
            bits: u64::MAX,
            width: 64
        }),
        json!("1".repeat(64))
    );
}

#[test]
fn dates_and_times_keep_their_zero_parts() {
    let zero = Date {
        year: 0,
        month: 0,
        day: 0,
    };
    assert_eq!(wire(DbValue::Date(zero)), json!("0000-00-00"));
    assert_eq!(
        wire(DbValue::Date(Date {
            year: 2024,
            month: 0,
            day: 0
        })),
        json!("2024-00-00")
    );
    assert_eq!(wire(DbValue::Year(2024)), json!(2024));
    assert_eq!(wire(DbValue::Year(0)), json!(0));
    assert_eq!(
        wire(DbValue::Time(Time {
            negative: true,
            hours: 838,
            minutes: 59,
            seconds: 59,
            microseconds: 0
        })),
        json!("-838:59:59")
    );
    assert_eq!(
        wire(DbValue::Time(Time {
            negative: false,
            hours: 5,
            minutes: 4,
            seconds: 3,
            microseconds: 500_000
        })),
        json!("05:04:03.500000")
    );
    assert_eq!(
        wire(DbValue::DateTime(DateTime {
            date: zero,
            hour: 0,
            minute: 0,
            second: 0,
            microseconds: 0
        })),
        json!("0000-00-00 00:00:00")
    );
    assert_eq!(
        wire(DbValue::DateTime(DateTime {
            date: Date {
                year: 2038,
                month: 1,
                day: 19
            },
            hour: 3,
            minute: 14,
            second: 7,
            microseconds: 1
        })),
        json!("2038-01-19 03:14:07.000001")
    );
}

#[test]
fn fractions_of_a_second_have_the_columns_digits() {
    let time = |microseconds, digits| {
        let value = DbValue::Time(Time {
            negative: false,
            hours: 12,
            minutes: 0,
            seconds: 0,
            microseconds,
        });
        serde_json::to_value(Cell::new(value, digits)).unwrap()
    };
    assert_eq!(time(500_000, Some(3)), json!("12:00:00.500"));
    assert_eq!(time(0, Some(3)), json!("12:00:00.000"));
    assert_eq!(time(0, Some(0)), json!("12:00:00"));
    assert_eq!(time(1, Some(6)), json!("12:00:00.000001"));
    // Digits that cannot hold the value never cut it.
    assert_eq!(time(123_456, Some(3)), json!("12:00:00.123456"));
    assert_eq!(time(1, Some(0)), json!("12:00:00.000001"));
    let date_time = DbValue::DateTime(DateTime {
        date: Date {
            year: 2026,
            month: 12,
            day: 24,
        },
        hour: 1,
        minute: 2,
        second: 3,
        microseconds: 0,
    });
    assert_eq!(
        serde_json::to_value(Cell::new(date_time, Some(6))).unwrap(),
        json!("2026-12-24 01:02:03.000000")
    );
}

#[test]
fn json_enum_and_set_values() {
    assert_eq!(
        wire(DbValue::Json(r#"{"a": [1, 2]}"#.to_owned())),
        json!(r#"{"a": [1, 2]}"#)
    );
    assert_eq!(wire(DbValue::Enum("medium".to_owned())), json!("medium"));
    assert_eq!(wire(DbValue::Set(Vec::new())), json!([]));
    assert_eq!(
        wire(DbValue::Set(vec!["read".to_owned(), "write".to_owned()])),
        json!(["read", "write"])
    );
}

// The execution and its events.

/// One statement of a fake batch.
enum Step {
    /// A result set: these columns and rows, cut at the row limit and passed in chunks as the driver does.
    Rows(Vec<ResultColumn>, Vec<Vec<DbValue>>),
    /// A statement without a result set.
    Done(StatementStatus),
    /// A failing statement.
    Fail(DbError),
    /// Waits this long on the server, then goes on.
    Wait(Duration),
}

/// What a test sees of the fake session.
#[derive(Default)]
struct Probe {
    steps: Mutex<Vec<Step>>,
    /// The SQL and options of each call.
    calls: Mutex<Vec<(String, ExecOptions)>>,
    /// The chunks that the sink has taken.
    chunks_taken: AtomicUsize,
    /// What `describe_table` returns, once; without it, it is not supported.
    description: Mutex<Option<Result<TableDescription, DbError>>>,
    /// The tables that `describe_table` was asked for.
    described: Mutex<Vec<TableRef>>,
}

impl Probe {
    fn script(&self, steps: Vec<Step>) {
        *self.steps.lock().unwrap() = steps;
    }
}

struct FakeSession(Arc<Probe>);

struct NoCancel;

#[async_trait]
impl CancelQuery for NoCancel {
    async fn cancel(&self) -> Result<(), DbError> {
        unsupported()
    }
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
        self.0.described.lock().unwrap().push(table.clone());
        self.0
            .description
            .lock()
            .unwrap()
            .take()
            .unwrap_or_else(unsupported)
    }

    async fn get_ddl(&mut self, _object: &ObjectRef) -> Result<String, DbError> {
        unsupported()
    }

    async fn execute_stream(
        &mut self,
        sql: &str,
        options: ExecOptions,
        sink: &mut dyn ResultSink,
    ) -> Result<ExecSummary, DbError> {
        self.0.calls.lock().unwrap().push((sql.to_owned(), options));
        let steps = std::mem::take(&mut *self.0.steps.lock().unwrap());
        let mut statements = 0;
        for step in steps {
            match step {
                Step::Rows(columns, rows) => {
                    sink.begin_result(&columns).await?;
                    let limit = usize::try_from(options.row_limit.unwrap()).unwrap();
                    let truncated = rows.len() > limit;
                    let kept: Vec<Vec<DbValue>> = rows.into_iter().take(limit).collect();
                    let count = kept.len() as u64;
                    let chunk_rows = usize::try_from(options.chunk_rows).unwrap();
                    let mut kept = kept.into_iter().peekable();
                    while kept.peek().is_some() {
                        let chunk: Vec<Vec<DbValue>> = kept.by_ref().take(chunk_rows).collect();
                        sink.rows(chunk).await?;
                        self.0.chunks_taken.fetch_add(1, Ordering::SeqCst);
                    }
                    sink.end_statement(&StatementStatus {
                        rows: count,
                        truncated,
                        warnings: Some(0),
                        ..StatementStatus::default()
                    })
                    .await?;
                }
                Step::Done(status) => sink.end_statement(&status).await?,
                Step::Fail(error) => return Err(error),
                Step::Wait(duration) => {
                    tokio::time::sleep(duration).await;
                    continue;
                }
            }
            statements += 1;
        }
        Ok(ExecSummary {
            statements,
            elapsed: Duration::from_millis(7),
        })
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

    async fn in_transaction(&mut self) -> Result<bool, DbError> {
        unsupported()
    }

    async fn savepoint(&mut self) -> Result<(), DbError> {
        unsupported()
    }

    async fn rollback_to_savepoint(&mut self) -> Result<(), DbError> {
        unsupported()
    }

    fn cancel_handle(&self) -> CancelHandle {
        CancelHandle::new(NoCancel)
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

/// The app's state with one open connection and a tab session on it, for `probe`.
struct App {
    sessions: Sessions,
    executions: Executions,
    tab: String,
    probe: Arc<Probe>,
}

async fn app() -> Arc<App> {
    let sessions = Sessions::default();
    let probe = Arc::new(Probe::default());
    sessions
        .open("c1", |_| async { connected(&probe) })
        .await
        .unwrap();
    let (tab, _) = sessions
        .open_tab("c1", |_| async { connected(&probe) })
        .await
        .unwrap()
        .unwrap();
    Arc::new(App {
        sessions,
        executions: Executions::default(),
        tab,
        probe,
    })
}

/// The webview's side of a channel: each event, as JSON, in a queue.
fn webview() -> (Channel<ExecEvent>, mpsc::UnboundedReceiver<Value>) {
    let (sender, receiver) = mpsc::unbounded_channel();
    let channel = Channel::new(move |body| {
        let InvokeResponseBody::Json(text) = body else {
            panic!("a channel message that is not JSON");
        };
        let _ = sender.send(serde_json::from_str(&text).unwrap());
        Ok(())
    });
    (channel, receiver)
}

fn options(row_limit: u32, skip_rows: u32) -> ExecuteOptions {
    ExecuteOptions {
        row_limit,
        skip_rows,
    }
}

fn column(name: &str, type_name: &str) -> ResultColumn {
    ResultColumn {
        name: name.to_owned(),
        type_name: type_name.to_owned(),
        fraction_digits: None,
    }
}

/// `count` rows of one INT column, numbered from 0.
fn numbered(count: i64) -> Step {
    Step::Rows(
        vec![column("n", "INT")],
        (0..count).map(|n| vec![DbValue::Int(n)]).collect(),
    )
}

/// Runs `sql` to its end on the app's tab session, acknowledging every chunk, and returns the events.
async fn run_to_end(app: &Arc<App>, sql: &str, options: ExecuteOptions) -> Vec<Value> {
    run_query_to_end(app, Query::Sql(sql.to_owned()), options).await
}

/// Runs `query` as [`run_to_end`] runs SQL.
async fn run_query_to_end(app: &Arc<App>, query: Query, options: ExecuteOptions) -> Vec<Value> {
    let (channel, mut events) = webview();
    let task = {
        let app = Arc::clone(app);
        tokio::spawn(async move {
            run(
                &app.sessions,
                &app.executions,
                &app.tab,
                query,
                options,
                channel,
                ACK_TIMEOUT,
            )
            .await
        })
    };
    let mut received = Vec::new();
    let mut execution = String::new();
    while let Some(event) = events.recv().await {
        match event["kind"].as_str().unwrap() {
            "started" => execution = event["executionId"].as_str().unwrap().to_owned(),
            "rows" => app.executions.acknowledge(&execution),
            _ => {}
        }
        let last = matches!(event["kind"].as_str(), Some("finished" | "failed"));
        received.push(event);
        if last {
            break;
        }
    }
    task.await.unwrap().unwrap();
    received
}

fn kinds(events: &[Value]) -> Vec<&str> {
    events
        .iter()
        .map(|event| event["kind"].as_str().unwrap())
        .collect()
}

/// The first cells of the rows events, in order.
fn first_cells(events: &[Value]) -> Vec<i64> {
    events
        .iter()
        .filter(|event| event["kind"] == "rows")
        .flat_map(|event| event["rows"].as_array().unwrap().clone())
        .map(|row| row[0].as_i64().unwrap())
        .collect()
}

#[tokio::test]
async fn a_batch_streams_its_events_in_order() {
    let app = app().await;
    app.probe.script(vec![
        Step::Rows(
            vec![column("id", "BIGINT UNSIGNED"), column("label", "VARCHAR")],
            vec![
                vec![DbValue::UInt(u64::MAX), DbValue::Text("max".to_owned())],
                vec![DbValue::UInt(1), DbValue::Null],
            ],
        ),
        Step::Done(StatementStatus {
            affected_rows: 2,
            last_insert_id: Some(u64::MAX),
            warnings: None,
            info: Some("Records: 2  Duplicates: 0  Warnings: 0".to_owned()),
            rows: 0,
            truncated: false,
        }),
    ]);
    let events = run_to_end(&app, "SELECT ...; INSERT ...", options(1_000, 0)).await;
    let execution = events[0]["executionId"].as_str().unwrap();
    assert!(execution.starts_with("execution-"), "{execution}");
    assert_eq!(
        events[1..],
        [
            json!({
                "kind": "resultStarted",
                "columns": [
                    { "name": "id", "typeName": "BIGINT UNSIGNED" },
                    { "name": "label", "typeName": "VARCHAR" },
                ],
            }),
            json!({ "kind": "rows", "rows": [["18446744073709551615", "max"], [1, null]] }),
            json!({
                "kind": "statementEnded",
                "status": {
                    "affectedRows": 0,
                    "lastInsertId": null,
                    "warnings": 0,
                    "info": null,
                    "rows": 2,
                    "truncated": false,
                },
            }),
            json!({
                "kind": "statementEnded",
                "status": {
                    "affectedRows": 2,
                    "lastInsertId": "18446744073709551615",
                    "warnings": null,
                    "info": "Records: 2  Duplicates: 0  Warnings: 0",
                    "rows": 0,
                    "truncated": false,
                },
            }),
            json!({ "kind": "finished", "statements": 2, "elapsedMs": 7 }),
        ]
    );
    let calls = app.probe.calls.lock().unwrap().clone();
    assert_eq!(
        calls,
        [(
            "SELECT ...; INSERT ...".to_owned(),
            ExecOptions {
                row_limit: Some(1_000),
                chunk_rows: 1_000,
                timeout: None,
            }
        )]
    );
    assert!(app.executions.running.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_row_limit_cuts_each_result_set() {
    let app = app().await;
    app.probe.script(vec![numbered(2_500), numbered(10)]);
    let events = run_to_end(&app, "SELECT", options(1_000, 0)).await;
    assert_eq!(
        kinds(&events),
        [
            "started",
            "resultStarted",
            "rows",
            "statementEnded",
            "resultStarted",
            "rows",
            "statementEnded",
            "finished"
        ]
    );
    assert_eq!(events[3]["status"]["rows"], 1_000);
    assert_eq!(events[3]["status"]["truncated"], true);
    assert_eq!(events[6]["status"]["rows"], 10);
    assert_eq!(events[6]["status"]["truncated"], false);
    assert_eq!(first_cells(&events)[..3], [0, 1, 2]);
}

#[tokio::test]
async fn load_more_sends_only_the_rows_after_the_skipped_ones() {
    let app = app().await;
    // The next 1,000 after the first 1,000: the driver reads 2,000 and the first chunk is not sent.
    app.probe.script(vec![numbered(2_500)]);
    let events = run_to_end(&app, "SELECT", options(1_000, 1_000)).await;
    assert_eq!(app.probe.calls.lock().unwrap()[0].1.row_limit, Some(2_000));
    assert_eq!(
        kinds(&events),
        [
            "started",
            "resultStarted",
            "rows",
            "statementEnded",
            "finished"
        ]
    );
    assert_eq!(first_cells(&events), (1_000..2_000).collect::<Vec<_>>());
    assert_eq!(events[3]["status"]["rows"], 1_000);
    assert_eq!(events[3]["status"]["truncated"], true);

    // A skip in the middle of a chunk, and a result that ends before the limit.
    app.probe.script(vec![numbered(1_700)]);
    let events = run_to_end(&app, "SELECT", options(300, 1_500)).await;
    assert_eq!(first_cells(&events), (1_500..1_700).collect::<Vec<_>>());
    assert_eq!(events[3]["status"]["rows"], 200);
    assert_eq!(events[3]["status"]["truncated"], false);

    // Fewer rows than were skipped, as when rows were deleted between the runs.
    app.probe.script(vec![numbered(500)]);
    let events = run_to_end(&app, "SELECT", options(1_000, 1_000)).await;
    assert_eq!(
        kinds(&events),
        ["started", "resultStarted", "statementEnded", "finished"]
    );
    assert_eq!(events[2]["status"]["rows"], 0);
    assert_eq!(events[2]["status"]["truncated"], false);
}

/// Starts `sql` on the app's tab session without acknowledging anything, waiting `ack_timeout` for each
/// acknowledgement.
fn start(
    app: &Arc<App>,
    ack_timeout: Duration,
) -> (
    tokio::task::JoinHandle<Result<(), crate::error::CommandError>>,
    mpsc::UnboundedReceiver<Value>,
) {
    let (channel, events) = webview();
    let app = Arc::clone(app);
    let task = tokio::spawn(async move {
        run(
            &app.sessions,
            &app.executions,
            &app.tab,
            Query::Sql("SELECT".to_owned()),
            options(10_000, 0),
            channel,
            ack_timeout,
        )
        .await
    });
    (task, events)
}

/// The next event, or `None` if none comes within a second.
async fn next(events: &mut mpsc::UnboundedReceiver<Value>) -> Option<Value> {
    tokio::time::timeout(Duration::from_secs(1), events.recv())
        .await
        .ok()
        .flatten()
}

#[tokio::test(start_paused = true)]
async fn no_more_rows_come_until_the_webview_takes_a_chunk() {
    let app = app().await;
    app.probe.script(vec![numbered(10_000)]);
    let (task, mut events) = start(&app, ACK_TIMEOUT);
    let started = next(&mut events).await.unwrap();
    let execution = started["executionId"].as_str().unwrap().to_owned();
    assert_eq!(next(&mut events).await.unwrap()["kind"], "resultStarted");
    for _ in 0..ROWS_IN_FLIGHT {
        assert_eq!(next(&mut events).await.unwrap()["kind"], "rows");
    }
    // The third chunk waits for an acknowledgement, and the driver reads nothing after it.
    assert_eq!(next(&mut events).await, None);
    assert_eq!(
        app.probe.chunks_taken.load(Ordering::SeqCst),
        ROWS_IN_FLIGHT
    );
    app.executions.acknowledge(&execution);
    assert_eq!(next(&mut events).await.unwrap()["kind"], "rows");
    assert_eq!(next(&mut events).await, None);
    assert_eq!(
        app.probe.chunks_taken.load(Ordering::SeqCst),
        ROWS_IN_FLIGHT + 1
    );

    // Acknowledgements for more chunks than are on their way add nothing: ROWS_IN_FLIGHT chunks are unacknowledged,
    // so ROWS_IN_FLIGHT more come.
    for _ in 0..5 {
        app.executions.acknowledge(&execution);
    }
    for _ in 0..ROWS_IN_FLIGHT {
        assert_eq!(next(&mut events).await.unwrap()["kind"], "rows");
    }
    assert_eq!(next(&mut events).await, None);
    assert_eq!(
        app.probe.chunks_taken.load(Ordering::SeqCst),
        ROWS_IN_FLIGHT * 2 + 1
    );

    // Then everything, one acknowledgement per chunk.
    let mut chunks = ROWS_IN_FLIGHT * 2 + 1;
    loop {
        app.executions.acknowledge(&execution);
        let event = next(&mut events).await.unwrap();
        match event["kind"].as_str().unwrap() {
            "rows" => chunks += 1,
            "statementEnded" => {}
            "finished" => break,
            other => panic!("unexpected {other}"),
        }
    }
    assert_eq!(chunks, 10);
    task.await.unwrap().unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_webview_that_takes_no_rows_ends_the_execution() {
    let app = app().await;
    app.probe.script(vec![numbered(10_000)]);
    let began = tokio::time::Instant::now();
    let (task, mut events) = start(&app, Duration::from_secs(30));
    let mut received = Vec::new();
    while let Some(event) = events.recv().await {
        received.push(event);
    }
    task.await.unwrap().unwrap();
    assert_eq!(
        kinds(&received),
        ["started", "resultStarted", "rows", "rows", "failed"]
    );
    assert_eq!(
        received[4]["error"],
        json!({
            "code": "DB_RESULT_DELIVERY_FAILED",
            "message": "the result could not be delivered: the window took no rows for 30 seconds",
        })
    );
    assert!(began.elapsed() >= Duration::from_secs(30));
    assert!(app.executions.running.lock().unwrap().is_empty());

    // The session stays open.
    app.probe.script(vec![numbered(3)]);
    let events = run_to_end(&app, "SELECT", options(1_000, 0)).await;
    assert_eq!(events.last().unwrap()["kind"], "finished");
}

#[tokio::test]
async fn credits_never_pass_the_window() {
    let credits = Credits::new();
    for _ in 0..10 {
        credits.give();
    }
    assert_eq!(credits.available.available_permits(), ROWS_IN_FLIGHT);
    credits.take(ACK_TIMEOUT).await.unwrap();
    credits.give();
    credits.give();
    assert_eq!(credits.available.available_permits(), ROWS_IN_FLIGHT);
    // Acknowledging an execution that has ended, or never ran, is not an error.
    Executions::default().acknowledge("execution-99");
}

#[tokio::test]
async fn a_failing_statement_ends_with_its_error() {
    let app = app().await;
    app.probe.script(vec![
        Step::Done(StatementStatus::default()),
        Step::Fail(DbError::Server(ServerError {
            code: "1146".to_owned(),
            sql_state: Some("42S02".to_owned()),
            message: "Table 'noila_fixture.missing' doesn't exist".to_owned(),
            position: Some(noila_core::SqlPosition::Line(2)),
        })),
    ]);
    let events = run_to_end(&app, "DO 1; SELECT * FROM missing", options(1_000, 0)).await;
    assert_eq!(kinds(&events), ["started", "statementEnded", "failed"]);
    assert_eq!(
        events[2]["error"],
        json!({
            "code": "DB_SERVER_ERROR",
            "message": "Table 'noila_fixture.missing' doesn't exist",
            "serverCode": "1146",
            "position": { "kind": "line", "line": 2 },
        })
    );
}

#[tokio::test]
async fn a_session_that_is_not_open_or_was_lost_fails() {
    let app = app().await;
    let (channel, mut events) = webview();
    run(
        &app.sessions,
        &app.executions,
        "tab-99",
        Query::Sql("SELECT 1".to_owned()),
        options(1_000, 0),
        channel,
        ACK_TIMEOUT,
    )
    .await
    .unwrap();
    assert_eq!(events.recv().await.unwrap()["kind"], "started");
    assert_eq!(
        events.recv().await.unwrap()["error"]["code"],
        "SESSION_NOT_OPEN"
    );

    app.probe.script(vec![Step::Fail(DbError::ConnectionLost {
        message: "the server closed the connection".to_owned(),
    })]);
    let events = run_to_end(&app, "SELECT 1", options(1_000, 0)).await;
    assert_eq!(events[1]["error"]["code"], "CONNECTION_LOST");
    let events = run_to_end(&app, "SELECT 1", options(1_000, 0)).await;
    assert_eq!(events[1]["error"]["code"], "CONNECTION_LOST");
    assert_eq!(
        app.probe.calls.lock().unwrap().len(),
        1,
        "a lost session ran SQL"
    );
}

#[tokio::test(start_paused = true)]
async fn sql_may_run_longer_than_the_command_timeout() {
    let app = app().await;
    // Three times the session manager's command timeout, 60 seconds.
    app.probe
        .script(vec![Step::Wait(Duration::from_secs(180)), numbered(1)]);
    let events = run_to_end(&app, "SELECT SLEEP(180), 0", options(1_000, 0)).await;
    assert_eq!(events.last().unwrap()["kind"], "finished");
}

#[tokio::test]
async fn a_window_that_is_gone_ends_the_execution() {
    let app = app().await;
    app.probe.script(vec![numbered(3)]);
    // The window takes the first two events, then is gone.
    let sent = Arc::new(AtomicUsize::new(0));
    let channel = {
        let sent = Arc::clone(&sent);
        Channel::new(move |_| {
            if sent.fetch_add(1, Ordering::SeqCst) < 2 {
                Ok(())
            } else {
                Err(tauri::Error::Io(std::io::Error::other(
                    "the window is gone",
                )))
            }
        })
    };
    let error = run(
        &app.sessions,
        &app.executions,
        &app.tab,
        Query::Sql("SELECT".to_owned()),
        options(1_000, 0),
        channel,
        ACK_TIMEOUT,
    )
    .await
    .unwrap_err();
    assert_eq!(error.code, "DB_RESULT_DELIVERY_FAILED");
    // started, resultStarted, the refused rows, and the refused failed event.
    assert_eq!(sent.load(Ordering::SeqCst), 4);
    assert!(app.executions.running.lock().unwrap().is_empty());
}

#[tokio::test]
async fn each_execution_has_its_own_id() {
    let app = app().await;
    let first = run_to_end(&app, "DO 1", options(1, 0)).await;
    let second = run_to_end(&app, "DO 1", options(1, 0)).await;
    assert_ne!(first[0]["executionId"], second[0]["executionId"]);
}

#[tokio::test]
async fn the_message_of_a_failing_statement_is_logged_only_at_debug_level() {
    let log = Arc::new(CapturedLog::default());
    let _guard = log_on_this_thread(log.clone());
    let app = app().await;
    // Server errors quote the SQL near the error, which may hold a password that no SQL rule recognizes there.
    app.probe.script(vec![Step::Fail(DbError::Server(ServerError {
        code: "1064".to_owned(),
        sql_state: Some("42000".to_owned()),
        message: "You have an error in your SQL syntax; check the manual that corresponds to your MySQL server \
                  version for the right syntax to use near 'BYY 'hunter2'' at line 1"
            .to_owned(),
        position: None,
    }))]);
    let events = run_to_end(
        &app,
        "CREATE USER u IDENTIFIED BYY 'hunter2'",
        options(1_000, 0),
    )
    .await;
    assert_eq!(events[1]["error"]["serverCode"], "1064");
    let lines = log.lines();
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("INFO") && line.contains("failed with DB_SERVER_ERROR")),
        "{lines:#?}"
    );
    for line in lines
        .iter()
        .filter(|line| !line.starts_with("DEBUG") && !line.starts_with("TRACE"))
    {
        assert!(
            !line.contains("hunter2"),
            "logged above debug level: {line}"
        );
    }
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("DEBUG") && line.contains("near 'BYY")),
        "{lines:#?}"
    );
}

// The data tab's browse (T3.3, ADR-0031).

fn request(value: Value) -> BrowseRequest {
    serde_json::from_value(value).unwrap()
}

fn plain_request() -> BrowseRequest {
    BrowseRequest {
        filters: Vec::new(),
        match_any: false,
        condition: None,
        order: Vec::new(),
        page_size: 100,
        offset: 0,
    }
}

fn browse_query(request: BrowseRequest) -> (Query, u32) {
    let dialect: &'static dyn noila_core::SqlDialect = &noila_driver_mysql::MySqlDialect;
    let (browse, page_size) = request.check(dialect).unwrap();
    let query = Query::Browse {
        dialect,
        table: TableRef {
            database: "noila_fixture".to_owned(),
            name: "te`xts".to_owned(),
        },
        browse,
    };
    (query, page_size)
}

fn keyed_table() -> TableDescription {
    let column = |name: &str| noila_core::ColumnDescription {
        name: name.to_owned(),
        data_type: "int".to_owned(),
        nullable: false,
        default: None,
        auto_increment: false,
        generated: false,
    };
    TableDescription {
        columns: vec![column("id"), column("label")],
        indexes: vec![noila_core::IndexDescription {
            name: "PRIMARY".to_owned(),
            parts: vec![noila_core::IndexPart::Column {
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

#[test]
fn a_browse_request_comes_as_the_webview_writes_it() {
    let parsed = request(json!({
        "filters": [
            { "column": "label", "operator": "startsWith", "value": { "kind": "text", "text": "uz" } },
            { "column": "id", "operator": "greaterOrEqual", "value": { "kind": "number", "text": "2" } },
            { "column": "payload", "operator": "equal", "value": { "kind": "hex", "text": "0x00ff" } },
            { "column": "value", "operator": "isNull", "value": null }
        ],
        "matchAny": true,
        "condition": "id < 8",
        "order": [{ "column": "label", "descending": true }],
        "pageSize": 500,
        "offset": 1000
    }));
    assert_eq!(
        parsed,
        BrowseRequest {
            filters: vec![
                FilterItem {
                    column: "label".to_owned(),
                    operator: FilterOperatorItem::StartsWith,
                    value: Some(FilterValueItem::Text("uz".to_owned())),
                },
                FilterItem {
                    column: "id".to_owned(),
                    operator: FilterOperatorItem::GreaterOrEqual,
                    value: Some(FilterValueItem::Number("2".to_owned())),
                },
                FilterItem {
                    column: "payload".to_owned(),
                    operator: FilterOperatorItem::Equal,
                    value: Some(FilterValueItem::Hex("0x00ff".to_owned())),
                },
                FilterItem {
                    column: "value".to_owned(),
                    operator: FilterOperatorItem::IsNull,
                    value: None,
                },
            ],
            match_any: true,
            condition: Some("id < 8".to_owned()),
            order: vec![SortItem {
                column: "label".to_owned(),
                descending: true,
            }],
            page_size: 500,
            offset: 1_000,
        }
    );
}

#[test]
fn a_request_that_cannot_become_sql_is_refused_with_its_code() {
    let dialect = &noila_driver_mysql::MySqlDialect;
    for page_size in [0, MAX_PAGE_ROWS + 1] {
        let error = BrowseRequest {
            page_size,
            ..plain_request()
        }
        .check(dialect)
        .unwrap_err();
        assert_eq!(error.code, "PAGE_SIZE_INVALID", "{page_size}");
    }
    assert!(
        BrowseRequest {
            page_size: MAX_PAGE_ROWS,
            ..plain_request()
        }
        .check(dialect)
        .is_ok()
    );

    let error = BrowseRequest {
        filters: vec![FilterItem {
            column: "id".to_owned(),
            operator: FilterOperatorItem::Equal,
            value: Some(FilterValueItem::Number("1 OR 1=1".to_owned())),
        }],
        ..plain_request()
    }
    .check(dialect)
    .unwrap_err();
    assert_eq!(error.code, "FILTER_INVALID");
    assert!(
        error.message.contains("filter 1 is not a number"),
        "{}",
        error.message
    );

    let error = BrowseRequest {
        condition: Some("id = 1; DROP TABLE texts".to_owned()),
        ..plain_request()
    }
    .check(dialect)
    .unwrap_err();
    assert_eq!(error.code, "CONDITION_INVALID");
    assert_eq!(
        serde_json::to_value(&error).unwrap()["position"],
        json!({ "kind": "offset", "offset": 7 })
    );
}

#[tokio::test]
async fn a_browse_reads_the_table_key_and_asks_for_one_row_more_than_the_page() {
    let app = app().await;
    *app.probe.description.lock().unwrap() = Some(Ok(keyed_table()));
    app.probe.script(vec![numbered(4)]);
    let (query, page_size) = browse_query(BrowseRequest {
        filters: vec![FilterItem {
            column: "label".to_owned(),
            operator: FilterOperatorItem::Contains,
            value: Some(FilterValueItem::Text("50%".to_owned())),
        }],
        order: vec![SortItem {
            column: "label".to_owned(),
            descending: true,
        }],
        page_size: 3,
        offset: 6,
        ..plain_request()
    });
    let events = run_query_to_end(&app, query, options(page_size, 0)).await;

    assert_eq!(
        app.probe.described.lock().unwrap().as_slice(),
        [TableRef {
            database: "noila_fixture".to_owned(),
            name: "te`xts".to_owned(),
        }]
    );
    let calls = app.probe.calls.lock().unwrap();
    assert_eq!(
        calls[0].0,
        "SELECT * FROM `noila_fixture`.`te``xts` WHERE (`label` LIKE '%50!%%' ESCAPE '!') ORDER BY `label` DESC, `id` LIMIT 4 OFFSET 6"
    );
    assert_eq!(calls[0].1.row_limit, Some(3));
    // The fourth row says that another page follows, and is not sent.
    let ended = events
        .iter()
        .find(|event| event["kind"] == "statementEnded")
        .unwrap();
    assert_eq!(ended["status"]["rows"], 3);
    assert_eq!(ended["status"]["truncated"], true);
    assert_eq!(kinds(&events).last(), Some(&"finished"));
}

#[tokio::test]
async fn a_table_whose_key_cannot_be_read_is_browsed_without_it() {
    let app = app().await;
    app.probe.script(vec![numbered(2)]);
    let (query, page_size) = browse_query(plain_request());
    let events = run_query_to_end(&app, query, options(page_size, 0)).await;
    assert_eq!(
        app.probe.calls.lock().unwrap()[0].0,
        "SELECT * FROM `noila_fixture`.`te``xts` LIMIT 101 OFFSET 0"
    );
    assert_eq!(kinds(&events).last(), Some(&"finished"));
}

#[tokio::test]
async fn a_lost_session_while_reading_the_key_runs_nothing() {
    let app = app().await;
    *app.probe.description.lock().unwrap() = Some(Err(DbError::ConnectionLost {
        message: "the server went away".to_owned(),
    }));
    let (query, page_size) = browse_query(plain_request());
    let events = run_query_to_end(&app, query, options(page_size, 0)).await;
    assert!(app.probe.calls.lock().unwrap().is_empty());
    let failed = events.last().unwrap();
    assert_eq!(failed["kind"], "failed");
    assert_eq!(failed["error"]["code"], "CONNECTION_LOST");
}
