//! Running SQL on a tab session and streaming its results to the webview (MASTER.md §3.2, §7.3, T3.1b, ADR-0029).
//!
//! The webview calls `execute` with a `Channel`. Over it come, in order: `started`, which names the execution; for
//! each statement, `resultStarted` and `rows` if it returns rows, then `statementEnded`; and last `finished` or
//! `failed`. The command itself fails only when Tauri cannot deliver to the channel.
//!
//! Backpressure: at most [`ROWS_IN_FLIGHT`] chunks of rows are on their way to the webview. The webview calls
//! `acknowledge_rows` when it has taken a chunk, and the next chunk is sent only then; meanwhile the driver reads
//! nothing more from the server (ADR-0028). A webview that takes no chunk for [`ACK_TIMEOUT`] ends the execution with
//! `DB_RESULT_DELIVERY_FAILED`, and the driver reads the rest of the batch and drops it.
//!
//! "Load more" (ADR-0029): the webview runs the same SQL again with `skipRows`, the rows that it holds, and the
//! command sends only the rows after them. It is for SELECT statements that the app writes and may run again.
//!
//! `browse_table` shows a table's or view's rows in the data tab (T3.2, ADR-0030), one page at a time, filtered and
//! sorted (T3.3, ADR-0031). Rust builds its SELECT through the engine's dialect (§7.1); the webview sends only what
//! it asks for, and the user's own condition, which the dialect checks. Without a sort, and after it, the rows are
//! ordered by the table's key, read on the same session, so that each row is on exactly one page.

mod browse;
pub mod cells;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use noila_core::{
    CheckedBrowse, DEFAULT_CHUNK_ROWS, DbError, DbValue, ExecOptions, ResultColumn, ResultSink,
    SqlDialect, StatementStatus, TableRef, async_trait,
};
use noila_driver_mysql::MySqlDialect;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tauri::Manager;
use tauri::ipc::Channel;
use tokio::sync::Semaphore;

pub use browse::BrowseRequest;
use cells::Cell;

use crate::error::CommandError;
use crate::sessions::{Sessions, Target};

/// The chunks of rows that may be on their way to the webview before it acknowledges one.
pub const ROWS_IN_FLIGHT: usize = 2;

/// How long the webview may take to acknowledge a chunk before the execution ends. Shorter than the server's
/// default `net_write_timeout`, 60 seconds, after which the server would drop a connection that it cannot write to.
pub const ACK_TIMEOUT: Duration = Duration::from_secs(30);

/// How to run SQL, as the webview asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteOptions {
    /// The most rows of each result set to send, after the skipped ones. A result set with more rows is marked
    /// `truncated`.
    pub row_limit: u32,
    /// The rows at the start of each result set that are read but not sent, because the webview holds them from an
    /// earlier run of the same SQL ("load more").
    #[serde(default)]
    pub skip_rows: u32,
}

impl ExecuteOptions {
    fn driver_options(self) -> ExecOptions {
        ExecOptions {
            row_limit: Some(u64::from(self.row_limit) + u64::from(self.skip_rows)),
            chunk_rows: DEFAULT_CHUNK_ROWS,
            timeout: None,
        }
    }
}

/// A column of a result set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ResultColumnItem {
    pub name: String,
    /// The type as the driver names it, such as `TIMESTAMP` or `BIGINT UNSIGNED`.
    pub type_name: String,
}

impl From<&ResultColumn> for ResultColumnItem {
    fn from(column: &ResultColumn) -> Self {
        Self {
            name: column.name.clone(),
            type_name: column.type_name.clone(),
        }
    }
}

/// The outcome of one statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct StatementStatusItem {
    /// The rows that the statement changed. A count of rows stays below 2^53, so it is a number; `u32` is the
    /// stand-in that specta exports as `number` (ADR-0007 point 6).
    #[specta(type = u32)]
    pub affected_rows: u64,
    /// The value that the statement generated for an AUTO_INCREMENT column, as text: a BIGINT UNSIGNED can pass
    /// 2^53.
    pub last_insert_id: Option<String>,
    /// The server's warnings, or `null` when the driver could not read the count (ADR-0028).
    pub warnings: Option<u32>,
    /// The server's information message, such as "Rows matched: 1  Changed: 1  Warnings: 0".
    pub info: Option<String>,
    /// The rows of the statement's result set that this execution sent, after the skipped ones: at most
    /// `rowLimit`, a `u32`.
    #[specta(type = u32)]
    pub rows: u64,
    /// Whether the result set has more rows after the sent ones.
    pub truncated: bool,
}

/// What comes over the channel of `execute`.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ExecEvent {
    /// The execution began. The webview acknowledges its chunks of rows with this ID.
    Started {
        #[serde(rename = "executionId")]
        execution_id: String,
    },
    /// A statement returned a result set with these columns. Its rows follow.
    ResultStarted { columns: Vec<ResultColumnItem> },
    /// The next rows of the current result set, each with one cell per column. The webview acknowledges each chunk
    /// with `acknowledge_rows` once it has taken it.
    Rows { rows: Vec<Vec<Cell>> },
    /// A statement ended, with or without a result set.
    StatementEnded { status: StatementStatusItem },
    /// Every statement ran. The last event.
    Finished {
        statements: u32,
        /// From sending the SQL to the end of the last result.
        #[serde(rename = "elapsedMs")]
        elapsed_ms: u32,
    },
    /// A statement failed, or the execution could not begin: the session is not open or was lost. The statements
    /// before it ran, and their events came. The last event.
    Failed { error: CommandError },
}

/// The chunks of an execution that are on their way to the webview, at most [`ROWS_IN_FLIGHT`].
struct Credits {
    /// One permit for each chunk that may still be sent.
    available: Semaphore,
    /// The chunks sent and not yet acknowledged. An acknowledgement gives a permit back only for one of these, so
    /// that one that comes twice, or for a chunk never sent, adds nothing.
    unacknowledged: Mutex<usize>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Credits {
    fn new() -> Self {
        Self {
            available: Semaphore::new(ROWS_IN_FLIGHT),
            unacknowledged: Mutex::new(0),
        }
    }

    /// Takes a permit for the next chunk, waiting up to `timeout` for the webview to acknowledge one.
    async fn take(&self, timeout: Duration) -> Result<(), DbError> {
        match tokio::time::timeout(timeout, self.available.acquire()).await {
            Ok(Ok(permit)) => {
                let mut unacknowledged = lock(&self.unacknowledged);
                permit.forget();
                *unacknowledged += 1;
                Ok(())
            }
            Ok(Err(_)) => Err(DbError::ResultDelivery {
                message: "the execution ended".to_owned(),
            }),
            Err(_) => Err(DbError::ResultDelivery {
                message: format!("the window took no rows for {} seconds", timeout.as_secs()),
            }),
        }
    }

    /// The webview took a chunk: the permit of one unacknowledged chunk comes back.
    fn give(&self) {
        let mut unacknowledged = lock(&self.unacknowledged);
        if *unacknowledged > 0 {
            *unacknowledged -= 1;
            self.available.add_permits(1);
        }
    }
}

/// The running executions, by ID, managed as Tauri state.
#[derive(Default)]
pub struct Executions {
    running: Mutex<HashMap<String, Arc<Credits>>>,
    next: AtomicU64,
}

/// An execution's place in [`Executions`], removed when it is dropped.
struct Registered<'a> {
    executions: &'a Executions,
    id: String,
    credits: Arc<Credits>,
}

impl Drop for Registered<'_> {
    fn drop(&mut self) {
        lock(&self.executions.running).remove(&self.id);
        self.credits.available.close();
    }
}

impl Executions {
    fn register(&self) -> Registered<'_> {
        let id = format!(
            "execution-{}",
            self.next.fetch_add(1, Ordering::Relaxed) + 1
        );
        let credits = Arc::new(Credits::new());
        lock(&self.running).insert(id.clone(), Arc::clone(&credits));
        Registered {
            executions: self,
            id,
            credits,
        }
    }

    /// The webview took a chunk of the execution `id`. An execution that has ended is not an error: its last
    /// acknowledgements may come after it.
    pub fn acknowledge(&self, id: &str) {
        let credits = lock(&self.running).get(id).cloned();
        if let Some(credits) = credits {
            credits.give();
        }
    }
}

/// Sends an event, or says why Tauri could not.
fn send(channel: &Channel<ExecEvent>, event: ExecEvent) -> Result<(), DbError> {
    channel
        .send(event)
        .map_err(|error| DbError::ResultDelivery {
            message: error.to_string(),
        })
}

/// The driver's results, as events on the channel.
struct ChannelSink {
    channel: Channel<ExecEvent>,
    credits: Arc<Credits>,
    ack_timeout: Duration,
    skip_rows: u64,
    /// The rows of the current result set that were skipped, and that were sent.
    skipped: u64,
    sent: u64,
    /// The fraction digits of the current result set's columns.
    fraction_digits: Vec<Option<u8>>,
}

#[async_trait]
impl ResultSink for ChannelSink {
    async fn begin_result(&mut self, columns: &[ResultColumn]) -> Result<(), DbError> {
        self.skipped = 0;
        self.sent = 0;
        self.fraction_digits = columns
            .iter()
            .map(|column| column.fraction_digits)
            .collect();
        send(
            &self.channel,
            ExecEvent::ResultStarted {
                columns: columns.iter().map(ResultColumnItem::from).collect(),
            },
        )
    }

    async fn rows(&mut self, rows: Vec<Vec<DbValue>>) -> Result<(), DbError> {
        let count = u64::try_from(rows.len()).unwrap_or(u64::MAX);
        let skip = (self.skip_rows - self.skipped).min(count);
        self.skipped += skip;
        if skip == count {
            return Ok(());
        }
        let rows: Vec<Vec<Cell>> = rows
            .into_iter()
            .skip(usize::try_from(skip).unwrap_or(usize::MAX))
            .map(|row| {
                row.into_iter()
                    .enumerate()
                    .map(|(at, value)| {
                        Cell::new(value, self.fraction_digits.get(at).copied().flatten())
                    })
                    .collect()
            })
            .collect();
        self.credits.take(self.ack_timeout).await?;
        self.sent += count - skip;
        send(&self.channel, ExecEvent::Rows { rows })
    }

    async fn end_statement(&mut self, status: &StatementStatus) -> Result<(), DbError> {
        let item = StatementStatusItem {
            affected_rows: status.affected_rows,
            last_insert_id: status.last_insert_id.map(|id| id.to_string()),
            warnings: status.warnings,
            info: status.info.clone(),
            rows: self.sent,
            truncated: status.truncated,
        };
        self.skipped = 0;
        self.sent = 0;
        send(&self.channel, ExecEvent::StatementEnded { status: item })
    }
}

/// What [`run`] runs.
pub enum Query {
    /// SQL as it is.
    Sql(String),
    /// The rows of `table`, as `browse` asks, in SQL that `dialect` writes once the table's key is read.
    Browse {
        dialect: &'static dyn SqlDialect,
        table: TableRef,
        browse: CheckedBrowse,
    },
}

impl Query {
    /// The SQL, after reading the table's key on `session` for a browse. A table whose key cannot be read is
    /// browsed without it, unless the failure ends the session.
    async fn sql(self, session: &mut dyn noila_core::DbSession) -> Result<String, DbError> {
        match self {
            Self::Sql(sql) => Ok(sql),
            Self::Browse {
                dialect,
                table,
                browse,
            } => {
                let key = match session.describe_table(&table).await {
                    Ok(description) => description.row_key().unwrap_or_default(),
                    Err(error) if !error.ends_session() => {
                        tracing::debug!("the key of a browsed table could not be read: {error}");
                        Vec::new()
                    }
                    Err(error) => return Err(error),
                };
                Ok(browse.sql(dialect, &table, &key))
            }
        }
    }
}

/// Runs `query` on the tab session `session_id` and sends its results to `channel`, waiting up to `ack_timeout`
/// for each acknowledgement. Errors are sent as the `failed` event; only a failure to send the last event is
/// returned.
pub async fn run(
    sessions: &Sessions,
    executions: &Executions,
    session_id: &str,
    query: Query,
    options: ExecuteOptions,
    channel: Channel<ExecEvent>,
    ack_timeout: Duration,
) -> Result<(), CommandError> {
    let execution = executions.register();
    let delivery_failed =
        |error: DbError| CommandError::new("DB_RESULT_DELIVERY_FAILED", error.to_string());
    send(
        &channel,
        ExecEvent::Started {
            execution_id: execution.id.clone(),
        },
    )
    .map_err(delivery_failed)?;
    let mut sink = ChannelSink {
        channel: channel.clone(),
        credits: Arc::clone(&execution.credits),
        ack_timeout,
        skip_rows: u64::from(options.skip_rows),
        skipped: 0,
        sent: 0,
        fraction_digits: Vec::new(),
    };
    let started = Instant::now();
    let outcome = sessions
        .run_sql(Target::Tab(session_id), move |session| {
            Box::pin(async move {
                let sql = query.sql(&mut *session).await?;
                session
                    .execute_stream(&sql, options.driver_options(), &mut sink)
                    .await
            })
        })
        .await;
    drop(execution);
    let last = match outcome {
        Ok(summary) => ExecEvent::Finished {
            statements: summary.statements,
            elapsed_ms: u32::try_from(summary.elapsed.as_millis()).unwrap_or(u32::MAX),
        },
        Err(error) => {
            tracing::debug!(
                "an execution on the tab session {session_id} failed after {:?}",
                started.elapsed()
            );
            ExecEvent::Failed { error }
        }
    };
    send(&channel, last).map_err(delivery_failed)
}

/// Runs `sql`, which may hold several statements, on the tab session `session_id`, and streams the results over
/// `on_event`: `started`, then for each statement `resultStarted` and `rows` if it returns rows, and
/// `statementEnded`, then `finished` or `failed`. Acknowledge each `rows` event with `acknowledge_rows`.
#[tauri::command]
#[specta::specta]
pub async fn execute(
    app: AppHandle,
    session_id: String,
    sql: String,
    options: ExecuteOptions,
    on_event: Channel<ExecEvent>,
) -> Result<(), CommandError> {
    run(
        &app.state::<Sessions>(),
        &app.state::<Executions>(),
        &session_id,
        Query::Sql(sql),
        options,
        on_event,
        ACK_TIMEOUT,
    )
    .await
}

/// Streams one page of the rows of the table or view `name` in `database` on the tab session `session_id`, filtered
/// and sorted as `request` asks, as `execute` streams a result. The result is marked truncated when another page
/// follows. A request that cannot become SQL fails the command, before anything runs.
#[tauri::command]
#[specta::specta]
pub async fn browse_table(
    app: AppHandle,
    session_id: String,
    database: String,
    name: String,
    request: BrowseRequest,
    on_event: Channel<ExecEvent>,
) -> Result<(), CommandError> {
    // Every connection is MySQL or MariaDB until the PostgreSQL driver comes (Phase 7).
    let dialect: &'static dyn SqlDialect = &MySqlDialect;
    let (browse, page_size) = request.check(dialect)?;
    let query = Query::Browse {
        dialect,
        table: TableRef { database, name },
        browse,
    };
    let options = ExecuteOptions {
        row_limit: page_size,
        skip_rows: 0,
    };
    run(
        &app.state::<Sessions>(),
        &app.state::<Executions>(),
        &session_id,
        query,
        options,
        on_event,
        ACK_TIMEOUT,
    )
    .await
}

/// Says that the webview has taken a chunk of rows of the execution `execution_id`, so that the next can come.
#[tauri::command]
#[specta::specta]
pub async fn acknowledge_rows(app: AppHandle, execution_id: String) -> Result<(), CommandError> {
    // An acknowledgement that comes after its execution ended changes nothing; it is not an error.
    app.state::<Executions>().acknowledge(&execution_id);
    Ok(())
}

#[cfg(test)]
mod tests;
