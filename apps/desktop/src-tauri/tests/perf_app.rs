//! Measures the release build of the app against the budgets of MASTER.md §11.5 (T3.7): how long it takes to start,
//! the memory of the app and its webview, how smoothly a page of a table with 1,000,000 rows scrolls, and how long
//! pages take to load, up to the last. `pnpm perf` builds the app and runs this; `docs/perf.md` records the numbers.
//!
//! It drives the app as `int_smoke.rs` does, with its own data directory and as a user without a password. Its name
//! does not start with `int_`, so `pnpm check:int` does not run it: it takes minutes, and its numbers mean something
//! only on a computer that does nothing else. It fails when the app does something wrong, not when it is slow;
//! frame times are refused when the window does not draw at the display's rate even without scrolling, because
//! another window covers it.
//!
//! Windows only: the memory of the webview's processes is read from Windows' own counters.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use noila_storage::{ConnectionFields, Storage};
use noila_test_support::{
    AppSession, Element, ServerImage, TauriDriver, TestServer, WebDriverTools, program,
    webdriver_dir,
};
use serde_json::{Value, json};

/// The account of the test, without a password: it may read `noila_fixture`, nothing else.
const USER: &str = "noila_smoke";

/// The connection's name in the tree.
const CONNECTION: &str = "Performance";

/// The setting that turns the automatic update check off (apps/desktop/src-tauri/src/updater.rs).
const CHECK_AUTOMATICALLY_KEY: &str = "updater.check_automatically";

/// The rows of the large table (MASTER.md §11.2), and the largest page that the data tab offers.
const ROWS: u64 = 1_000_000;
const PAGE: u64 = 5_000;

/// The starts that are measured after the first one, which makes a new webview profile.
const STARTS: usize = 5;

/// The rows of the table with large texts, and the bytes of each text (KI-47).
const TEXTS: u64 = 1_000;
const TEXT_BYTES: u64 = 65_536;

/// A row's height in the grid (src/results/DataGrid.tsx).
const ROW_HEIGHT: u32 = 30;

#[track_caller]
fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what}: {error}"),
    }
}

#[expect(clippy::print_stderr, reason = "the numbers for docs/perf.md")]
fn report(line: &str) {
    eprintln!("{line}");
}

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
        name: CONNECTION.to_owned(),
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

fn powershell(script: &str) -> String {
    let output = ok(
        Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .output(),
        "PowerShell",
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// The app's process that runs `application`: its ID, and when Windows started it, in Unix milliseconds.
fn app_process(application: &Path) -> (u32, f64) {
    let path = ok(std::fs::canonicalize(application), "the app's path");
    let path = path.to_string_lossy();
    let path = path
        .strip_prefix(r"\\?\")
        .unwrap_or(&path)
        .replace('\'', "''");
    let found = powershell(&format!(
        "Get-Process -Name noila -ErrorAction SilentlyContinue | Where-Object {{ $_.Path -ieq '{path}' }} | \
         ForEach-Object {{ \"$($_.Id) $(([DateTimeOffset]$_.StartTime).ToUnixTimeMilliseconds())\" }}"
    ));
    let mut fields = found.split_whitespace();
    match (fields.next(), fields.next(), fields.next()) {
        (Some(pid), Some(started), None) => (
            ok(pid.parse(), "the app's process ID"),
            ok(started.parse(), "the app's start"),
        ),
        _ => panic!("not one process of the app: {found:?}"),
    }
}

/// The memory of the app and of every process that it started, which are its webview's, in bytes.
#[derive(Clone, Copy, Default)]
struct Memory {
    /// Memory in RAM that no other process shares, which Task Manager shows as "Memory".
    private_working_set: u64,
    /// Memory in RAM, with what the processes share counted once for each of them.
    working_set: u64,
    /// The private working set of the app's own process, where the Rust side runs.
    app: u64,
    /// The private working set of the page's process.
    page: u64,
}

fn memory(pid: u32) -> Memory {
    // The counters name processes by an instance; IDProcess joins them with the process list.
    let text = powershell(&format!(
        "$all = Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,WorkingSetSize,CommandLine; \
         $ids = @({pid}); \
         do {{ $count = $ids.Count; \
           $ids += @($all | Where-Object {{ $ids -contains $_.ParentProcessId -and $ids -notcontains $_.ProcessId }} | \
             ForEach-Object {{ $_.ProcessId }}) }} while ($ids.Count -gt $count); \
         $private = @{{}}; \
         Get-CimInstance Win32_PerfRawData_PerfProc_Process -Property IDProcess,WorkingSetPrivate | \
           ForEach-Object {{ $private[[uint32]$_.IDProcess] = $_.WorkingSetPrivate }}; \
         $all | Where-Object {{ $ids -contains $_.ProcessId }} | ForEach-Object {{ \
           $kind = if ($_.CommandLine -match '--type=([a-z-]+)') {{ $Matches[1] }} else {{ 'main' }}; \
           \"$($_.ProcessId) $kind $($_.WorkingSetSize) $($private[[uint32]$_.ProcessId])\" }}"
    ));
    let mut memory = Memory::default();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [id, kind, working_set, private] = fields.as_slice() else {
            // A process that ended between the two lists has no counter.
            continue;
        };
        let private: u64 = ok(private.parse(), line);
        memory.private_working_set += private;
        memory.working_set += ok(working_set.parse::<u64>(), line);
        if *id == pid.to_string() {
            memory.app = private;
        }
        if *kind == "renderer" {
            memory.page += private;
        }
    }
    assert!(
        memory.app > 0 && memory.page > 0,
        "the app's processes: {text}"
    );
    memory
}

fn mb(bytes: u64) -> String {
    format!("{:.0} MB", bytes as f64 / 1e6)
}

fn describe(memory: Memory) -> String {
    format!(
        "{} private working set (app {}, page {}, the webview's other processes {}); {} working set",
        mb(memory.private_working_set),
        mb(memory.app),
        mb(memory.page),
        mb(memory.private_working_set - memory.app - memory.page),
        mb(memory.working_set),
    )
}

/// Reads the memory again and again while `work` runs, and returns the highest private working set of all processes.
async fn highest<T>(pid: u32, work: impl Future<Output = T>) -> (T, u64) {
    let sampling = Arc::new(AtomicBool::new(true));
    let sampler = {
        let sampling = Arc::clone(&sampling);
        std::thread::spawn(move || {
            let mut highest = 0;
            while sampling.load(Ordering::SeqCst) {
                highest = highest.max(memory(pid).private_working_set);
            }
            highest
        })
    };
    let result = work.await;
    sampling.store(false, Ordering::SeqCst);
    let sampled = ok(sampler.join().map_err(|_| "it panicked"), "the sampler");
    (result, sampled.max(memory(pid).private_working_set))
}

/// When the page showed its first content and its largest, in Unix milliseconds.
const PAINT_SCRIPT: &str = r#"
return new Promise((resolve) => {
  const look = () => {
    const first = performance.getEntriesByName('first-contentful-paint')[0];
    if (first === undefined) {
      setTimeout(look, 20);
      return;
    }
    new PerformanceObserver((list) => {
      const largest = list.getEntries().at(-1).startTime;
      resolve([performance.timeOrigin + first.startTime, performance.timeOrigin + largest]);
    }).observe({ type: 'largest-contentful-paint', buffered: true });
  };
  look();
});
"#;

/// Does something to the shown tab or the tree, waits until the tab's status line says `expected` and the page has
/// drawn, and returns how many milliseconds that took, or null after 25 s.
const DO_SCRIPT: &str = r#"
const [action, value, expected] = arguments;
const panel = () => document.querySelector('[role=tabpanel]:not([hidden])');
const started = performance.now();
if (action === 'open') {
  value.dispatchEvent(new MouseEvent('dblclick', { bubbles: true, cancelable: true, detail: 2 }));
} else if (action === 'size') {
  const select = panel().querySelector('select');
  Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(select, value);
  select.dispatchEvent(new Event('change', { bubbles: true }));
} else {
  panel().querySelector(`button[aria-label="${value}"]`).click();
}
return new Promise((resolve) => {
  const look = () => {
    const shown = [...(panel()?.querySelectorAll('[role=status]') ?? [])];
    if (shown.some((status) => status.textContent === expected)) {
      requestAnimationFrame(() => requestAnimationFrame(() => resolve(performance.now() - started)));
    } else if (performance.now() - started > 25000) {
      resolve(null);
    } else {
      setTimeout(look, 2);
    }
  };
  look();
});
"#;

/// Moves the shown grid by a number of pixels in each frame for 3 s, back and forth, and returns the frames' times.
const SCROLL_SCRIPT: &str = r#"
const [step] = arguments;
const scroller = document.querySelector('[role=tabpanel]:not([hidden]) .dvn-scroller');
const bottom = scroller.scrollHeight - scroller.clientHeight;
scroller.scrollTop = 0;
const times = [];
let longTasks = 0;
const observer = new PerformanceObserver((list) => { longTasks += list.getEntries().length; });
observer.observe({ type: 'longtask' });
return new Promise((resolve) => {
  let direction = 1;
  let distance = 0;
  let previous = null;
  let first = null;
  const frame = (now) => {
    if (previous !== null) {
      times.push(now - previous);
    }
    previous = now;
    first ??= now;
    if (now - first >= 3000) {
      observer.disconnect();
      const sorted = times.toSorted((a, b) => a - b);
      resolve({
        fps: times.length / ((now - first) / 1000),
        p95: sorted[Math.floor(sorted.length * 0.95)],
        worst: sorted.at(-1),
        over33: times.filter((time) => time > 33).length,
        longTasks, distance, bottom,
      });
      return;
    }
    const before = scroller.scrollTop;
    if (before + direction * step > bottom || before + direction * step < 0) {
      direction = -direction;
    }
    scroller.scrollTop = before + direction * step;
    distance += Math.abs(scroller.scrollTop - before);
    requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
});
"#;

/// Scrolls the shown grid to its end, and returns the last row of its table for screen readers, once it is there.
const BOTTOM_SCRIPT: &str = r#"
const scroller = document.querySelector('[role=tabpanel]:not([hidden]) .dvn-scroller');
scroller.scrollTop = scroller.scrollHeight;
return new Promise((resolve) => setTimeout(() => {
  const rows = document.querySelectorAll('[role=tabpanel]:not([hidden]) [role=grid] tr');
  resolve([...rows[rows.length - 1].querySelectorAll('td')].map((cell) => cell.textContent).join('|'));
}, 1000));
"#;

async fn find(app: &AppSession<'_>, xpath: &str) -> Element {
    ok(app.find(xpath).await, xpath)
}

fn tree_row(level: u8, text: &str) -> String {
    format!(
        "//*[@role='treeitem' and @aria-level='{level}' and starts-with(normalize-space(string(.)), '{text}')]"
    )
}

/// Runs [`DO_SCRIPT`] and returns its milliseconds.
async fn act(app: &AppSession<'_>, action: &str, value: Value, expected: &str) -> f64 {
    let took = ok(
        app.execute(DO_SCRIPT, json!([action, value, expected]))
            .await,
        &format!("{action} {value}"),
    );
    took.as_f64()
        .unwrap_or_else(|| panic!("{action} {value}: the tab did not say {expected:?}"))
}

/// `1234567` as the app writes it: `1,234,567`.
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

fn range(first: u64, size: u64) -> String {
    format!("Rows {}–{}", grouped(first), grouped(first + size - 1))
}

fn median(times: &[f64]) -> f64 {
    let mut sorted = times.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted[sorted.len() / 2]
}

async fn scroll(app: &AppSession<'_>, what: &str, rows_per_frame: u32) -> f64 {
    let frames = ok(
        app.execute(SCROLL_SCRIPT, json!([rows_per_frame * ROW_HEIGHT]))
            .await,
        "scrolling",
    );
    let number = |name: &str| frames[name].as_f64().unwrap_or(f64::NAN);
    assert!(
        rows_per_frame == 0 || number("distance") > 0.0,
        "nothing scrolled: {frames}"
    );
    report(&format!(
        "Frames, {what}: {:.0} fps, p95 {:.1} ms, slowest {:.1} ms, {} over 33 ms, {} long tasks",
        number("fps"),
        number("p95"),
        number("worst"),
        frames["over33"],
        frames["longTasks"],
    ));
    number("fps")
}

/// Starts the app and returns its session, its process, and the milliseconds from the process's start to the page's
/// first and largest content.
async fn start<'a>(driver: &'a TauriDriver, application: &Path) -> (AppSession<'a>, u32, f64, f64) {
    let app = ok(driver.launch(application).await, "starting the app");
    let (pid, started) = app_process(application);
    let paint = ok(
        app.execute(PAINT_SCRIPT, json!([])).await,
        "the page's first paint",
    );
    let after = |index: usize| paint[index].as_f64().unwrap_or(f64::NAN) - started;
    // The connection is in the tree, so what was drawn is the app and not an empty window.
    find(&app, &tree_row(1, CONNECTION)).await;
    (app, pid, after(0), after(1))
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a benchmark, which needs Docker, the WebDriver tools and a release build: run with pnpm perf"]
async fn the_release_build_against_the_budgets() {
    #[expect(
        deprecated,
        reason = "ring stays the provider until ADR-0006 is revised"
    )]
    let provider = rustls::crypto::ring::default_provider();
    let _ = provider.install_default();
    let directory: PathBuf = webdriver_dir();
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
    ok(server.generate_rows(ROWS).await, "generating big_rows");
    ok(
        server
            .query(&format!(
                "CREATE TABLE noila_fixture.large_texts (id INT NOT NULL PRIMARY KEY, body LONGTEXT NOT NULL); \
                 INSERT INTO noila_fixture.large_texts \
                   SELECT id, REPEAT('x', {TEXT_BYTES}) FROM noila_fixture.big_rows WHERE id <= {TEXTS}; \
                 CREATE USER '{USER}'@'%' IDENTIFIED BY ''; \
                 GRANT SELECT, SHOW VIEW ON noila_fixture.* TO '{USER}'@'%'"
            ))
            .await,
        "creating the table of large texts and the test's user",
    );
    seed(&directory.join("noila-data"), config.dial.port);
    let driver = ok(TauriDriver::start(&tools).await, "starting tauri-driver");

    // Starting.
    let (first, _, content, largest) = start(&driver, &application).await;
    report(&format!(
        "First start, with a new webview profile: first content after {content:.0} ms, largest after {largest:.0} ms"
    ));
    ok(first.close().await, "closing the app");
    let mut starts = Vec::new();
    for _ in 0..STARTS {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let (app, _, content, largest) = start(&driver, &application).await;
        starts.push((content, largest));
        ok(app.close().await, "closing the app");
    }
    let times = |pick: fn(&(f64, f64)) -> f64| starts.iter().map(pick).collect::<Vec<f64>>();
    let list = |times: &[f64]| {
        times
            .iter()
            .map(|time| format!("{time:.0}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let (contents, largests) = (times(|start| start.0), times(|start| start.1));
    report(&format!(
        "Next {STARTS} starts: first content after a median of {:.0} ms ({}), largest after {:.0} ms ({})",
        median(&contents),
        list(&contents),
        median(&largests),
        list(&largests),
    ));

    // Idle, with nothing open.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let (app, pid, _, _) = start(&driver, &application).await;
    tokio::time::sleep(Duration::from_secs(20)).await;
    report(&format!("Idle after a start: {}", describe(memory(pid))));

    // The table of 1,000,000 rows.
    let connection = find(&app, &tree_row(1, CONNECTION)).await;
    ok(
        app.double_click(&connection).await,
        "opening the connection",
    );
    for row in [tree_row(2, "noila_fixture"), tree_row(3, "Tables")] {
        let row = find(&app, &row).await;
        ok(app.click(&row).await, "expanding the tree");
    }
    let table = find(&app, &tree_row(4, "big_rows")).await;
    let took = act(&app, "open", table.reference(), &range(1, 1_000)).await;
    report(&format!(
        "Opening the table of {} rows, with a new session: {took:.0} ms to its first 1,000 rows",
        grouped(ROWS)
    ));
    let took = act(&app, "size", json!(PAGE.to_string()), &range(1, PAGE)).await;
    report(&format!("A page of {PAGE} rows: {took:.0} ms"));

    let idle = scroll(&app, "without scrolling", 0).await;
    assert!(
        idle > 50.0,
        "the window draws {idle:.0} frames a second without scrolling: another window may cover it"
    );
    scroll(&app, "scrolling 1 row a frame", 1).await;
    scroll(&app, "scrolling 10 rows a frame", 10).await;
    scroll(&app, "scrolling 100 rows a frame", 100).await;
    let last = ok(app.execute(BOTTOM_SCRIPT, json!([])).await, "the end");
    assert!(
        last.as_str().unwrap_or_default().starts_with("5000|"),
        "the last row shown is {last}"
    );
    report(&format!("After scrolling: {}", describe(memory(pid))));

    // Every page of the table, one after another.
    let pages = ROWS / PAGE;
    let mut loads = Vec::new();
    let walk = Instant::now();
    for page in 1..pages {
        let expected = range(page * PAGE + 1, PAGE);
        loads.push(act(&app, "press", json!("Next page"), &expected).await);
        if (page + 1).is_multiple_of(50) {
            report(&format!(
                "After page {}: {}",
                page + 1,
                describe(memory(pid))
            ));
        }
    }
    let ends = |times: &[f64]| (median(times), times.iter().copied().fold(0.0, f64::max));
    let (early, early_worst) = ends(&loads[..20]);
    let (late, late_worst) = ends(&loads[loads.len() - 20..]);
    report(&format!(
        "All {pages} pages of {PAGE} rows with \"Next page\": {:.0} s; median {early:.0} ms (slowest {early_worst:.0}) \
         for the first 20, {late:.0} ms (slowest {late_worst:.0}) for the last 20",
        walk.elapsed().as_secs_f64()
    ));
    // Back to the start and to the end again: if the first page is fast now, the last ones were slow because of their
    // place in the table, and not because of what the app had shown before.
    let first = act(&app, "press", json!("First page"), &range(1, PAGE)).await;
    let second = act(&app, "press", json!("Next page"), &range(PAGE + 1, PAGE)).await;
    report(&format!(
        "Then the first page again: {first:.0} ms, and the second: {second:.0} ms"
    ));
    tokio::time::sleep(Duration::from_secs(20)).await;
    report(&format!("20 s later: {}", describe(memory(pid))));

    // Large texts, which travel whole and in one chunk (KI-47).
    let table = find(&app, &tree_row(4, "large_texts")).await;
    let before = memory(pid);
    let expected = format!("{} rows", grouped(TEXTS));
    let (took, highest) = highest(pid, act(&app, "open", table.reference(), &expected)).await;
    report(&format!(
        "Opening {TEXTS} rows with a text of {TEXT_BYTES} bytes each ({} of text): {took:.0} ms; the private working \
         set was {} before, {} at the highest reading",
        mb(TEXTS * TEXT_BYTES),
        mb(before.private_working_set),
        mb(highest),
    ));
    tokio::time::sleep(Duration::from_secs(20)).await;
    report(&format!("20 s later: {}", describe(memory(pid))));

    drop(app);
    drop(driver);
    ok(server.stop().await, "removing the container");
}
