//! The memory test of streamed execution (T3.1a, ADR-0028): 1,000,000 rows of `noila_fixture.big_rows` stream
//! through a sink that drops each chunk and pauses on one, on MySQL 8.4 and MariaDB 11.8, and the process's memory
//! is measured at every chunk. It also times the default row limit on that table, whose cut rows are read and
//! dropped. The numbers are in `docs/perf.md`; `--nocapture` prints them.
//!
//! It is a test target of its own, so that no other test shares the process whose memory it measures. It needs
//! Docker, so `pnpm check` compiles and ignores it; `pnpm check:int` runs it.

use std::time::{Duration, Instant};

use noila_core::{
    DbError, DbSession, DbValue, ExecOptions, ResultColumn, ResultSink, StatementStatus,
    async_trait,
};
use noila_driver_mysql::MySqlDriver;
use noila_test_support::{ServerImage, TestServer};

/// The rows of the large-result table (MASTER.md §11.2).
const ROWS: u64 = 1_000_000;

/// The most the process may grow while the rows stream. Kept, the rows would take hundreds of MiB.
const BOUND: u64 = 32 * 1024 * 1024;

/// The chunk after which the sink pauses, and for how long. A driver that read ahead would grow meanwhile.
const PAUSE_AT: u64 = 100;
const PAUSE: Duration = Duration::from_secs(2);

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn streaming_a_million_rows_keeps_memory_bounded() {
    for image in [ServerImage::MySql84, ServerImage::MariaDb118] {
        measure(image).await;
    }
}

/// The value of `result`; an error fails the test with `what` and the error.
#[track_caller]
fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what}: {error}"),
    }
}

/// The process's physical memory: the resident set on Linux and macOS, the working set on Windows.
fn memory() -> u64 {
    let stats = memory_stats::memory_stats();
    let bytes = stats.map_or(0, |stats| stats.physical_mem);
    assert!(bytes > 0, "the process's memory cannot be read");
    u64::try_from(bytes).unwrap_or(u64::MAX)
}

/// A sink that checks the rows, drops them, and keeps the highest memory it saw.
struct Measure {
    rows: u64,
    chunks: u64,
    /// The bytes of the values that went through it, as a measure of what keeping them would cost.
    value_bytes: u64,
    peak: u64,
    before_pause: u64,
    after_pause: u64,
}

impl Measure {
    fn new() -> Self {
        Self {
            rows: 0,
            chunks: 0,
            value_bytes: 0,
            peak: 0,
            before_pause: 0,
            after_pause: 0,
        }
    }
}

fn value_bytes(value: &DbValue) -> u64 {
    let heap = match value {
        DbValue::Text(text) | DbValue::Decimal(text) => text.len(),
        _ => 0,
    };
    u64::try_from(size_of::<DbValue>() + heap).unwrap_or(u64::MAX)
}

#[async_trait]
impl ResultSink for Measure {
    async fn begin_result(&mut self, columns: &[ResultColumn]) -> Result<(), DbError> {
        assert_eq!(columns.len(), 6, "{columns:?}");
        Ok(())
    }

    async fn rows(&mut self, rows: Vec<Vec<DbValue>>) -> Result<(), DbError> {
        for row in &rows {
            self.rows += 1;
            // Every row arrives once, in order.
            assert_eq!(row.first(), Some(&DbValue::UInt(self.rows)));
            self.value_bytes += row.iter().map(value_bytes).sum::<u64>();
        }
        self.chunks += 1;
        drop(rows);
        let now = memory();
        self.peak = self.peak.max(now);
        if self.chunks == PAUSE_AT {
            self.before_pause = now;
            tokio::time::sleep(PAUSE).await;
            self.after_pause = memory();
            self.peak = self.peak.max(self.after_pause);
        }
        Ok(())
    }

    async fn end_statement(&mut self, status: &StatementStatus) -> Result<(), DbError> {
        assert_eq!((status.rows, status.truncated), (ROWS, false), "{status:?}");
        Ok(())
    }
}

/// A sink that only counts.
struct Count(u64);

#[async_trait]
impl ResultSink for Count {
    async fn begin_result(&mut self, _columns: &[ResultColumn]) -> Result<(), DbError> {
        Ok(())
    }

    async fn rows(&mut self, rows: Vec<Vec<DbValue>>) -> Result<(), DbError> {
        self.0 += u64::try_from(rows.len()).unwrap_or(u64::MAX);
        Ok(())
    }

    async fn end_statement(&mut self, status: &StatementStatus) -> Result<(), DbError> {
        assert!(status.truncated, "{status:?}");
        Ok(())
    }
}

fn mib(bytes: u64) -> String {
    // Display only: the values are far below 2^52.
    #[expect(clippy::cast_precision_loss, reason = "a byte count shown in MiB")]
    let value = bytes as f64 / (1024.0 * 1024.0);
    format!("{value:.1} MiB")
}

#[expect(
    clippy::print_stderr,
    reason = "the measured numbers are the evidence that docs/perf.md records"
)]
fn report(text: &str) {
    eprintln!("{text}");
}

async fn measure(image: ServerImage) {
    let server = ok(
        TestServer::start(image).await,
        &format!("{image} did not start"),
    );
    let generating = Instant::now();
    ok(server.generate_rows(ROWS).await, "generating big_rows");
    let generated = generating.elapsed();
    let driver = MySqlDriver::new();
    let config = ok(server.connection_config().await, "the connection settings");
    let mut session = ok(
        driver.open(&config, &server.secrets()).await,
        "opening a session",
    );

    let options = ExecOptions {
        row_limit: None,
        ..ExecOptions::default()
    };
    let mut sink = Measure::new();
    let baseline = memory();
    let started = Instant::now();
    let summary = ok(
        session
            .execute_stream(
                "SELECT * FROM noila_fixture.big_rows ORDER BY id",
                options,
                &mut sink,
            )
            .await,
        &format!("{image}: streaming {ROWS} rows"),
    );
    let streamed = started.elapsed();
    assert_eq!(
        (summary.statements, sink.rows, sink.chunks),
        (1, ROWS, 1_000),
        "{image}"
    );
    let growth = sink.peak.saturating_sub(baseline);
    let pause_growth = sink.after_pause.saturating_sub(sink.before_pause);
    report(&format!(
        "{image}: generated {ROWS} rows in {generated:.1?}; streamed them in {streamed:.1?} (with a pause of \
         {PAUSE:?}); values {}; memory at the start {}, highest {}, growth {}; during the pause {} -> {}",
        mib(sink.value_bytes),
        mib(baseline),
        mib(sink.peak),
        mib(growth),
        mib(sink.before_pause),
        mib(sink.after_pause),
    ));
    assert!(
        sink.value_bytes > 4 * BOUND,
        "{image}: the result is too small to show a bound"
    );
    assert!(
        growth < BOUND,
        "{image}: the process grew by {} while streaming",
        mib(growth)
    );
    assert!(
        pause_growth < BOUND / 4,
        "{image}: the process grew by {} during the pause",
        mib(pause_growth)
    );

    // The default row limit on the same table: 1,000 rows, then the rest is read and dropped (ADR-0028).
    let mut count = Count(0);
    let started = Instant::now();
    ok(
        session
            .execute_stream(
                "SELECT * FROM noila_fixture.big_rows ORDER BY id",
                ExecOptions::default(),
                &mut count,
            )
            .await,
        &format!("{image}: the default limit"),
    );
    let limited = started.elapsed();
    assert_eq!(count.0, 1_000, "{image}");
    report(&format!(
        "{image}: the default limit of 1,000 rows took {limited:.1?}, reading and dropping the rest"
    ));

    ok(Box::new(session).close().await, "closing the session");
    ok(server.stop().await, &format!("{image} did not stop"));
}
