//! The app's streamed execution end to end (T3.1b, MASTER.md §7.3, ADR-0029): SQL runs on a tab session of the app
//! built for WebDriver, and its results reach the page over a Tauri `Channel`, which acknowledges each chunk.
//!
//! - Every column of `noila_fixture.all_types` arrives as the transport rules say, compared with what the driver
//!   reads from the same server, and with a few values written out.
//! - "Load more": the same SELECT with `skipRows` sends only the next rows.
//! - A failing statement ends with its error.
//! - 1,000,000 rows of `noila_fixture.big_rows` stream to the page, which checks their order and drops them. At one
//!   chunk it acknowledges nothing for 2 seconds, and at most one more chunk may come meanwhile. At a later chunk it
//!   is busy for 4 seconds and takes no message at all, as a page that renders a large grid might be: Rust must
//!   then send nothing, or the sent chunks would wait in the app's process. The memory of that process, where the
//!   Rust side runs, is read four times a second and must stay bounded. The numbers are in `docs/perf.md`;
//!   `--nocapture` prints them.
//!
//! The page calls the commands through `window.__TAURI_INTERNALS__`, as the app's own `Channel` class does, because
//! no UI runs SQL yet. Like `int_smoke.rs`, it drives the app that `pnpm check:int` builds into `target/webdriver`,
//! with its own data directory, as a user without a password and with the update check off. It needs Docker, the
//! drivers and a display, so `pnpm check` compiles and ignores it.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use noila_core::{
    DbDriver, DbError, DbValue, ExecOptions, ResultColumn, ResultSink, StatementStatus, async_trait,
};
use noila_driver_mysql::MySqlDriver;
use noila_storage::{ConnectionFields, Storage};
use noila_test_support::{
    AppSession, ServerImage, TauriDriver, TestServer, WebDriverTools, program, webdriver_dir,
};
use serde_json::{Value, json};

/// The account of the test, without a password: it may read `noila_fixture`, nothing else.
const USER: &str = "noila_smoke";

/// The setting that turns the automatic update check off (apps/desktop/src-tauri/src/updater.rs).
const CHECK_AUTOMATICALLY_KEY: &str = "updater.check_automatically";

/// The rows of the large-result table (MASTER.md §11.2).
const ROWS: u64 = 1_000_000;

/// The most the app's process may grow while the rows stream. Kept in the process, their JSON alone would take more
/// than three times as much.
const BOUND: u64 = 16 * 1024 * 1024;

/// The chunk from which the page holds back its acknowledgements, and for how long.
const HOLD_AT: u64 = 100;
const HOLD_MS: u64 = 2_000;

/// The chunk at which the page is busy, taking no message, and for how long. Without backpressure, Rust would send
/// about half a million rows meanwhile, 30 MiB of JSON that would wait in the app's process.
const BUSY_AT: u64 = 300;
const BUSY_MS: u64 = 4_000;

/// The bytes of a binary value's preview, as `src/execute/cells.rs` sends it.
const PREVIEW_BYTES: usize = 64;

#[track_caller]
fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what}: {error}"),
    }
}

/// Prints the app's log when the test fails, as `int_smoke.rs` does.
struct AppLogOnFailure(PathBuf);

impl Drop for AppLogOnFailure {
    #[expect(
        clippy::print_stderr,
        reason = "a failed test's output is where CI shows the app's log"
    )]
    fn drop(&mut self) {
        if std::thread::panicking() {
            match std::fs::read_to_string(&self.0) {
                Ok(log) => eprintln!("\nThe app's log, {}:\n{log}", self.0.display()),
                Err(error) => eprintln!(
                    "\nThe app's log, {}, could not be read: {error}",
                    self.0.display()
                ),
            }
        }
    }
}

/// Empties the app's data directory and saves the test's connection in a new app database.
fn seed(data: &Path, port: u16) {
    if data.exists() {
        ok(
            std::fs::remove_dir_all(data),
            "emptying the app's data directory",
        );
    }
    let storage = ok(Storage::open_in_dir(data), "creating the app database");
    ok(
        storage.set_setting(CHECK_AUTOMATICALLY_KEY, &false),
        "turning the update check off",
    );
    let fields = ConnectionFields {
        group_id: None,
        name: "Execute test".to_owned(),
        color: None,
        production: false,
        engine: "mysql".to_owned(),
        host: "127.0.0.1".to_owned(),
        port,
        user: USER.to_owned(),
        database: None,
        tls_mode: "preferred".to_owned(),
        tls_ca_file: None,
        tls_client_cert_file: None,
        password_secret: None,
        client_key_secret: None,
        ssh: None,
    };
    ok(storage.create_connection(&fields), "saving the connection");
}

/// Defines `window.__noilaRun(name, sessionId, sql, options, keepRows)` in the page. It runs `execute` with a channel
/// made as `@tauri-apps/api`'s `Channel` makes one, delivers its messages in their order, acknowledges each chunk of
/// rows, and keeps what it saw in `window.__noilaRuns[name]`. With `keepRows` it keeps the rows; without, it checks
/// that the first cells count up from 1 and drops the rows. From chunk `HOLD_AT` on it acknowledges nothing for
/// `HOLD_MS`, and counts the chunks that come meanwhile; at chunk `BUSY_AT` it runs for `BUSY_MS` without returning.
const PAGE_SCRIPT: &str = r#"
const [holdAt, holdMs, busyAt, busyMs] = arguments;
const internals = window.__TAURI_INTERNALS__;
window.__noilaRuns = {};
window.__noilaRun = (name, sessionId, sql, options, keepRows) => {
  const state = {
    events: [], rows: [], count: 0, chunks: 0, jsonBytes: 0, ordered: true, lastId: 0,
    held: false, chunksWhileHeld: 0, end: null, error: null,
  };
  window.__noilaRuns[name] = state;
  let executionId = null;
  const acknowledge = () => internals.invoke('acknowledge_rows', { executionId })
    .catch((error) => { state.error = 'acknowledge_rows: ' + JSON.stringify(error); });
  const deliver = (event) => {
    if (event.kind === 'started') {
      executionId = event.executionId;
    }
    if (event.kind !== 'rows') {
      state.events.push(event);
      if (event.kind === 'finished' || event.kind === 'failed') {
        state.end = event;
      }
      return;
    }
    state.chunks += 1;
    state.count += event.rows.length;
    if (state.held) {
      state.chunksWhileHeld += 1;
    }
    if (keepRows) {
      state.rows.push(...event.rows);
    } else {
      state.jsonBytes += JSON.stringify(event.rows).length;
      for (const row of event.rows) {
        if (row[0] !== state.lastId + 1) {
          state.ordered = false;
        }
        state.lastId = row[0];
      }
    }
    if (state.chunks === busyAt) {
      const until = performance.now() + busyMs;
      while (performance.now() < until) {
        // Busy: no other message is taken meanwhile.
      }
    }
    // From chunk holdAt on, for holdMs, the page acknowledges nothing; then it acknowledges every chunk that it
    // took meanwhile.
    if (state.chunks === holdAt) {
      state.held = true;
      setTimeout(() => {
        state.held = false;
        for (let chunk = 0; chunk <= state.chunksWhileHeld; chunk += 1) {
          acknowledge();
        }
      }, holdMs);
    } else if (!state.held) {
      acknowledge();
    }
  };
  let next = 0;
  const waiting = new Map();
  const id = internals.transformCallback((raw) => {
    if ('end' in raw) {
      return;
    }
    waiting.set(raw.index, raw.message);
    while (waiting.has(next)) {
      const message = waiting.get(next);
      waiting.delete(next);
      next += 1;
      deliver(message);
    }
  });
  internals.invoke('execute', { sessionId, sql, options, onEvent: '__CHANNEL__:' + id })
    .catch((error) => { state.error = 'execute: ' + JSON.stringify(error); });
  return null;
};
return null;
"#;

/// Calls a command from the page and returns its result.
async fn invoke(app: &AppSession<'_>, command: &str, args: Value) -> Value {
    let script = "return window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1])\
                  .then((value) => ({ ok: value }), (error) => ({ error }));";
    let answer = ok(
        app.execute(script, json!([command, args])).await,
        &format!("calling {command}"),
    );
    match answer.get("ok") {
        Some(value) => value.clone(),
        None => panic!("{command} failed: {answer}"),
    }
}

/// What the page saw of the run `name`, without its rows unless asked.
async fn run_state(app: &AppSession<'_>, name: &str, with_rows: bool) -> Value {
    let script = "const state = window.__noilaRuns[arguments[0]]; \
                  return JSON.stringify(arguments[1] ? state : { ...state, rows: [] });";
    let text = ok(
        app.execute(script, json!([name, with_rows])).await,
        "reading a run",
    );
    ok(
        serde_json::from_str(text.as_str().unwrap_or_default()),
        "parsing a run",
    )
}

/// Starts the run `name` of `sql` on the tab session `session`.
async fn start_run(
    app: &AppSession<'_>,
    name: &str,
    session: &str,
    sql: &str,
    options: Value,
    keep: bool,
) {
    ok(
        app.execute(
            "window.__noilaRun(...arguments); return null;",
            json!([name, session, sql, options, keep]),
        )
        .await,
        "starting a run",
    );
}

/// Runs `sql` to its end, keeping its rows, and returns what the page saw.
async fn run(app: &AppSession<'_>, name: &str, session: &str, sql: &str, options: Value) -> Value {
    start_run(app, name, session, sql, options, true).await;
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let state = run_state(app, name, false).await;
        assert!(state["error"].is_null(), "{name}: {}", state["error"]);
        if !state["end"].is_null() {
            return run_state(app, name, true).await;
        }
        assert!(Instant::now() < deadline, "{name} did not end: {state}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The page's events of a run, without `started`, and with the run's own ID removed.
fn events(state: &Value) -> Vec<Value> {
    let Some(events) = state["events"].as_array() else {
        panic!("no events in {state}");
    };
    events
        .iter()
        .filter(|event| event["kind"] != "started")
        .cloned()
        .collect()
}

/// The transport rule (§7.3) for one value, written again here from ADR-0029, independently of the app's code.
fn expected(value: &DbValue, column: &ResultColumn) -> Value {
    let safe = (1_i128 << 53) - 1;
    let integer = |value: i128| {
        if (-safe..=safe).contains(&value) {
            json!(ok(i64::try_from(value), "a safe integer"))
        } else {
            json!(value.to_string())
        }
    };
    let binary = |bytes: &[u8]| {
        let preview: String = bytes
            .iter()
            .take(PREVIEW_BYTES)
            .map(|byte| format!("{byte:02x}"))
            .collect();
        (bytes.len(), preview)
    };
    // A time has the digits of a second's fraction that its column holds, as the server writes it (KI-45).
    let fraction = |microseconds: u32| match usize::from(column.fraction_digits.unwrap_or(0)) {
        0 => String::new(),
        digits => format!(".{}", &format!("{microseconds:06}")[..digits]),
    };
    match value {
        DbValue::Null => Value::Null,
        DbValue::Int(int) => integer(i128::from(*int)),
        DbValue::UInt(int) => integer(i128::from(*int)),
        // The shortest text that reads back as the same FLOAT, which JavaScript reads as a double.
        DbValue::Float(float) => ok(serde_json::from_str(&float.to_string()), "a FLOAT's text"),
        DbValue::Double(double) => json!(double),
        DbValue::Decimal(text)
        | DbValue::Text(text)
        | DbValue::Json(text)
        | DbValue::Enum(text) => {
            json!(text)
        }
        DbValue::Bytes(bytes) => {
            let (length, preview) = binary(bytes);
            json!({ "byteLength": length, "preview": preview })
        }
        DbValue::Bit { bits, width } => json!(
            (0..*width)
                .rev()
                .map(|bit| if bits >> bit & 1 == 1 { '1' } else { '0' })
                .collect::<String>()
        ),
        DbValue::Year(year) => json!(year),
        DbValue::Date(date) => json!(format!(
            "{:04}-{:02}-{:02}",
            date.year, date.month, date.day
        )),
        DbValue::Time(time) => json!(format!(
            "{}{:02}:{:02}:{:02}{}",
            if time.negative { "-" } else { "" },
            time.hours,
            time.minutes,
            time.seconds,
            fraction(time.microseconds)
        )),
        DbValue::DateTime(at) => json!(format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}{}",
            at.date.year,
            at.date.month,
            at.date.day,
            at.hour,
            at.minute,
            at.second,
            fraction(at.microseconds)
        )),
        DbValue::Set(members) => json!(members),
        DbValue::Geometry { srid, wkb } => {
            let (length, preview) = binary(wkb);
            json!({ "srid": srid, "byteLength": length, "preview": preview })
        }
    }
}

/// A sink that keeps one result set.
#[derive(Default)]
struct Keep {
    columns: Vec<ResultColumn>,
    rows: Vec<Vec<DbValue>>,
}

#[async_trait]
impl ResultSink for Keep {
    async fn begin_result(&mut self, columns: &[ResultColumn]) -> Result<(), DbError> {
        self.columns = columns.to_vec();
        Ok(())
    }

    async fn rows(&mut self, rows: Vec<Vec<DbValue>>) -> Result<(), DbError> {
        self.rows.extend(rows);
        Ok(())
    }

    async fn end_statement(&mut self, _status: &StatementStatus) -> Result<(), DbError> {
        Ok(())
    }
}

/// What the driver reads for `sql` from the server, as root.
async fn driver_result(server: &TestServer, sql: &str) -> Keep {
    let config = ok(server.connection_config().await, "the connection settings");
    let mut session = ok(
        MySqlDriver::new().connect(&config, &server.secrets()).await,
        "the driver's session",
    );
    let mut keep = Keep::default();
    ok(
        session
            .execute_stream(sql, ExecOptions::default(), &mut keep)
            .await,
        "the driver's result",
    );
    ok(session.close().await, "closing the driver's session");
    keep
}

/// The app's process: its ID, found by the path of the program that the test started.
fn app_process(application: &Path) -> u32 {
    let path = ok(std::fs::canonicalize(application), "the app's path");
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(pid) = find_process(&path) {
            return pid;
        }
        assert!(
            Instant::now() < deadline,
            "no process runs {}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[cfg(windows)]
fn find_process(path: &Path) -> Option<u32> {
    let path = path.to_string_lossy();
    let path = path
        .strip_prefix(r"\\?\")
        .unwrap_or(&path)
        .replace('\'', "''");
    let output = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &format!(
                "Get-Process -Name noila -ErrorAction SilentlyContinue | \
                 Where-Object {{ $_.Path -ieq '{path}' }} | ForEach-Object {{ $_.Id }}"
            ),
        ])
        .output()
        .ok()?;
    let ids: Vec<u32> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect();
    match ids.as_slice() {
        [pid] => Some(*pid),
        _ => None,
    }
}

#[cfg(unix)]
fn find_process(path: &Path) -> Option<u32> {
    let ids: Vec<u32> = std::fs::read_dir("/proc")
        .ok()?
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
        .filter(|pid: &u32| {
            std::fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|exe| exe == path)
        })
        .collect();
    match ids.as_slice() {
        [pid] => Some(*pid),
        _ => None,
    }
}

/// The process's physical memory, as `memory-stats` reads it for the driver's test: the working set on Windows, the
/// resident set on Linux.
#[cfg(windows)]
fn memory(pid: u32) -> u64 {
    let output = ok(
        std::process::Command::new("tasklist.exe")
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .output(),
        "tasklist",
    );
    let text = String::from_utf8_lossy(&output.stdout);
    // "noila.exe","1234","Console","1","123,456 K": the last field, in KiB, with the locale's separators.
    let field = text.trim().rsplit("\",\"").next().unwrap_or_default();
    let kib: String = field.chars().filter(char::is_ascii_digit).collect();
    ok(kib.parse::<u64>(), &format!("the memory in {text:?}")) * 1024
}

#[cfg(unix)]
fn memory(pid: u32) -> u64 {
    let status = ok(
        std::fs::read_to_string(format!("/proc/{pid}/status")),
        "the process's status",
    );
    let line = status
        .lines()
        .find(|line| line.starts_with("VmRSS:"))
        .unwrap_or_else(|| panic!("no VmRSS in {status}"));
    let kib: String = line.chars().filter(char::is_ascii_digit).collect();
    ok(kib.parse::<u64>(), "VmRSS") * 1024
}

fn mib(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker, the WebDriver tools and the app built for them: run with pnpm check:int"]
async fn the_app_streams_results_to_the_page() {
    // The WebDriver client needs the TLS provider, as in int_smoke.rs.
    #[expect(
        deprecated,
        reason = "ring stays the provider until ADR-0006 is revised"
    )]
    let provider = rustls::crypto::ring::default_provider();
    let _ = provider.install_default();
    let directory = webdriver_dir();
    let tools = ok(
        WebDriverTools::installed_in(&directory),
        "the WebDriver tools",
    );
    let application = directory.join(program("noila"));

    let server = ok(
        TestServer::start(ServerImage::MySql84).await,
        "MySQL 8.4 did not start",
    );
    let config = ok(server.connection_config().await, "the connection settings");
    let generated = Instant::now();
    ok(server.generate_rows(ROWS).await, "generating big_rows");
    let generated = generated.elapsed();
    ok(
        server
            .query(&format!(
                "CREATE USER '{USER}'@'%' IDENTIFIED BY ''; \
                 GRANT SELECT, SHOW VIEW ON noila_fixture.* TO '{USER}'@'%'"
            ))
            .await,
        "creating the test's user",
    );
    seed(&directory.join("noila-data"), config.dial.port);

    let _log = AppLogOnFailure(directory.join("noila-data").join("logs").join("noila.log"));
    let driver = ok(TauriDriver::start(&tools).await, "starting tauri-driver");
    let app = ok(driver.launch(&application).await, "starting the app");
    let pid = app_process(&application);
    ok(
        app.execute(PAGE_SCRIPT, json!([HOLD_AT, HOLD_MS, BUSY_AT, BUSY_MS]))
            .await,
        "defining the page's runs",
    );

    let connections = invoke(&app, "list_connections", json!({})).await;
    let connection = connections["connections"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let opened = invoke(&app, "open_connection", json!({ "id": connection })).await;
    assert_eq!(opened["kind"], "opened", "{opened}");
    let tab = invoke(
        &app,
        "open_tab_session",
        json!({ "connectionId": connection }),
    )
    .await;
    assert_eq!(tab["kind"], "opened", "{tab}");
    let session = tab["sessionId"].as_str().unwrap().to_owned();

    // Every column of all_types, as the transport rules make the driver's values.
    let sql = "SELECT * FROM noila_fixture.all_types ORDER BY id";
    let state = run(
        &app,
        "all types",
        &session,
        sql,
        json!({ "rowLimit": 1000 }),
    )
    .await;
    let read = driver_result(&server, sql).await;
    let shown = events(&state);
    let columns: Vec<Value> = read
        .columns
        .iter()
        .map(|column| json!({ "name": column.name, "typeName": column.type_name }))
        .collect();
    assert_eq!(
        shown[0],
        json!({ "kind": "resultStarted", "columns": columns })
    );
    let expected_rows: Vec<Vec<Value>> = read
        .rows
        .iter()
        .map(|row| {
            row.iter()
                .zip(&read.columns)
                .map(|(value, column)| expected(value, column))
                .collect()
        })
        .collect();
    let rows: Vec<Vec<Value>> = ok(
        serde_json::from_value(state["rows"].clone()),
        "the page's rows",
    );
    assert_eq!(rows.len(), 3);
    for (index, (row, expected_row)) in rows.iter().zip(&expected_rows).enumerate() {
        for ((cell, expected_cell), column) in row.iter().zip(expected_row).zip(&read.columns) {
            assert_eq!(cell, expected_cell, "row {index}, column {}", column.name);
        }
        assert_eq!(row.len(), expected_row.len());
    }
    // A few written out, so that the rule above is not the only judge.
    let cell = |row: usize, name: &str| {
        let index = read
            .columns
            .iter()
            .position(|column| column.name == name)
            .unwrap();
        rows[row][index].clone()
    };
    assert_eq!(cell(0, "c_bigint_unsigned"), json!("18000000000000000000"));
    assert_eq!(cell(0, "c_bigint"), json!("-9000000000000000000"));
    assert_eq!(cell(0, "c_int_unsigned"), json!(4_000_000_000_u32));
    assert_eq!(
        cell(0, "c_decimal"),
        json!("12345.678901234567890123456789012345")
    );
    assert_eq!(cell(0, "c_float"), json!(3.25));
    assert_eq!(cell(0, "c_double"), json!(std::f64::consts::E));
    assert_eq!(cell(0, "c_bit64"), json!("1010".repeat(16)));
    assert_eq!(cell(0, "c_time"), json!("13:45:30.123456"));
    assert_eq!(cell(1, "c_time"), json!("-838:59:59.000000"));
    assert_eq!(cell(1, "c_timestamp"), json!("1970-01-01 00:00:01.000000"));
    assert_eq!(
        cell(0, "c_binary"),
        json!({ "byteLength": 16, "preview": "00112233445566778899aabbccddeeff" })
    );
    assert_eq!(cell(0, "c_set"), json!(["red", "blue"]));
    assert_eq!(cell(0, "c_varchar"), json!("Oʻzbekiston, Ўзбекистон, 😀"));
    assert_eq!(shown[1]["kind"], "statementEnded");
    assert_eq!(shown[1]["status"]["rows"], 3);
    assert_eq!(shown[2]["kind"], "finished");

    // Load more: the first 1,000 rows, then the next 1,000.
    let sql = "SELECT id FROM noila_fixture.big_rows ORDER BY id";
    let first = run(
        &app,
        "first page",
        &session,
        sql,
        json!({ "rowLimit": 1000 }),
    )
    .await;
    let more = run(
        &app,
        "next page",
        &session,
        sql,
        json!({ "rowLimit": 1000, "skipRows": 1000 }),
    )
    .await;
    let ids = |state: &Value| -> Vec<u64> {
        state["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row[0].as_u64().unwrap())
            .collect()
    };
    assert_eq!(ids(&first), (1..=1_000).collect::<Vec<_>>());
    assert_eq!(ids(&more), (1_001..=2_000).collect::<Vec<_>>());
    for state in [&first, &more] {
        let status = &events(state)[1]["status"];
        assert_eq!(status["rows"], 1_000, "{status}");
        assert_eq!(status["truncated"], true, "{status}");
    }

    // A failing statement ends the run with its error, after the statement before it.
    let failed = run(
        &app,
        "failing",
        &session,
        "DO 1; SELECT * FROM noila_fixture.missing",
        json!({ "rowLimit": 1000 }),
    )
    .await;
    let shown = events(&failed);
    assert_eq!(shown[0]["kind"], "statementEnded");
    assert_eq!(shown[1]["kind"], "failed");
    assert_eq!(shown[1]["error"]["code"], "DB_SERVER_ERROR");
    assert_eq!(shown[1]["error"]["serverCode"], "1146");

    // 1,000,000 rows, dropped by the page as they come, while another thread reads the app's memory.
    tokio::time::sleep(Duration::from_secs(1)).await;
    let before = memory(pid);
    let sampling = Arc::new(AtomicBool::new(true));
    let sampler = {
        let sampling = Arc::clone(&sampling);
        std::thread::spawn(move || {
            let mut peak = 0;
            while sampling.load(Ordering::SeqCst) {
                peak = peak.max(memory(pid));
                std::thread::sleep(Duration::from_millis(250));
            }
            peak
        })
    };
    let started = Instant::now();
    start_run(
        &app,
        "million",
        &session,
        "SELECT * FROM noila_fixture.big_rows ORDER BY id",
        json!({ "rowLimit": ROWS }),
        false,
    )
    .await;
    let state = loop {
        let state = run_state(&app, "million", false).await;
        assert!(state["error"].is_null(), "{}", state["error"]);
        if !state["end"].is_null() {
            break state;
        }
        assert!(
            started.elapsed() < Duration::from_secs(300),
            "the rows did not arrive within 300 s: {state}"
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    let streamed = started.elapsed();
    sampling.store(false, Ordering::SeqCst);
    let peak = ok(sampler.join().map_err(|_| "it panicked"), "the sampler").max(before);
    let after = memory(pid);
    assert_eq!(state["end"]["kind"], "finished", "{state}");
    assert_eq!(state["count"], ROWS);
    assert_eq!(state["lastId"], ROWS);
    assert_eq!(state["ordered"], true);
    assert_eq!(state["chunks"], ROWS / 1_000);
    let json_bytes = state["jsonBytes"].as_u64().unwrap_or_default();
    let held_chunks = state["chunksWhileHeld"].as_u64().unwrap_or_default();
    report(
        generated,
        streamed,
        json_bytes,
        before,
        peak,
        after,
        held_chunks,
    );
    assert!(
        json_bytes > 3 * BOUND,
        "the rows' JSON, {}, is too small to show a bound",
        mib(json_bytes)
    );
    assert!(
        held_chunks <= 1,
        "{held_chunks} chunks came while the page held back its acknowledgements"
    );
    assert!(
        peak - before < BOUND,
        "the app's process grew by {} while the rows streamed",
        mib(peak - before)
    );

    drop(app);
    drop(driver);
    ok(server.stop().await, "removing the container");
}

#[expect(
    clippy::print_stderr,
    reason = "the numbers for docs/perf.md, shown with --nocapture"
)]
fn report(
    generated: Duration,
    streamed: Duration,
    json_bytes: u64,
    before: u64,
    peak: u64,
    after: u64,
    held_chunks: u64,
) {
    eprintln!(
        "MySQL 8.4, through the app: generated {ROWS} rows in {:.1} s; streamed them to the page in {:.1} s, with \
         {HOLD_MS} ms held and {BUSY_MS} ms busy ({:.0} rows/s, {} of JSON); the app's process {} before, {} at the \
         peak (+{}), {} after; {held_chunks} chunk(s) came while the acknowledgements were held",
        generated.as_secs_f64(),
        streamed.as_secs_f64(),
        ROWS as f64 / streamed.as_secs_f64(),
        mib(json_bytes),
        mib(before),
        mib(peak),
        mib(peak - before),
        mib(after),
    );
}
