//! Streamed execution of SQL text: chunks, the row limit, and each statement's status (§7.3, ADR-0004, ADR-0028).
//!
//! The SQL goes to the server as one text query, which may hold several statements. Rows are read one at a time and
//! passed to the sink in chunks; the next row is read only after the sink has taken the chunk, so a sink that waits
//! slows the server down through TCP, and memory stays bounded. Rows past the row limit are read and dropped, so that
//! the statement ends at once and the next statement of the batch runs. After a sink error or a value that cannot be
//! read, the rest of the batch is read and dropped, so that the connection can run the next command.

use std::sync::Arc;

use mysql_async::prelude::Queryable;
use mysql_async::{Column, Conn, QueryResult, Row, TextProtocol, Value};
use noila_core::{DbError, DbValue, ExecOptions, ResultColumn, ResultSink, StatementStatus};

use crate::values::ColumnReader;

/// The most rows a chunk reserves room for before it fills, whatever `chunk_rows` says.
const MAX_RESERVED_ROWS: usize = 1_024;

/// How a batch failed.
#[derive(Debug)]
pub(crate) enum Failure {
    /// The server's or the connection's error, which ended the batch.
    Server(mysql_async::Error),
    /// The sink failed, or a value could not be read. `drained` is how reading the rest of the batch ended.
    Stopped {
        error: DbError,
        drained: Result<(), mysql_async::Error>,
    },
}

/// How one statement failed.
enum StepError {
    Server(mysql_async::Error),
    Stopped(DbError),
}

/// Runs `sql` on `conn` and passes each statement's result to `sink`. Returns the number of statements that ran.
pub(crate) async fn run(
    conn: &mut Conn,
    sql: &str,
    options: &ExecOptions,
    sink: &mut dyn ResultSink,
) -> Result<u32, Box<Failure>> {
    let server = |error| Box::new(Failure::Server(error));
    let mut result = conn.query_iter(sql).await.map_err(server)?;
    let mut statements: u32 = 0;
    while let Some(columns) = result.columns() {
        statements = statements.saturating_add(1);
        let step = if columns.is_empty() {
            without_rows(&mut result, sink).await
        } else {
            with_rows(&mut result, &columns, options, sink).await
        };
        match step {
            Ok(()) => {}
            Err(StepError::Server(error)) => return Err(server(error)),
            Err(StepError::Stopped(error)) => {
                let drained = result.drop_result().await;
                return Err(Box::new(Failure::Stopped { error, drained }));
            }
        }
    }
    // Nothing is left to read; this keeps the rule that every result is finished (ADR-0004 point 5).
    result.drop_result().await.map_err(server)?;
    Ok(statements)
}

/// A statement without a result set. Its OK packet is the connection's last one until the next statement's reply is
/// read, so the status is taken first.
async fn without_rows(
    result: &mut QueryResult<'_, 'static, TextProtocol>,
    sink: &mut dyn ResultSink,
) -> Result<(), StepError> {
    let status = StatementStatus {
        affected_rows: result.affected_rows(),
        last_insert_id: result.last_insert_id(),
        warnings: Some(u32::from(result.warnings())),
        info: info(result),
        rows: 0,
        truncated: false,
    };
    sink.end_statement(&status)
        .await
        .map_err(StepError::Stopped)?;
    // Moves past this statement to the next one; an error here is the next statement's.
    result.next().await.map_err(StepError::Server)?;
    Ok(())
}

/// A statement with a result set: its columns, its rows in chunks up to the row limit, then its status.
async fn with_rows(
    result: &mut QueryResult<'_, 'static, TextProtocol>,
    columns: &Arc<[Column]>,
    options: &ExecOptions,
    sink: &mut dyn ResultSink,
) -> Result<(), StepError> {
    let readers: Vec<ColumnReader> = columns.iter().map(ColumnReader::new).collect();
    let described: Vec<ResultColumn> = readers.iter().map(ColumnReader::result_column).collect();
    sink.begin_result(&described)
        .await
        .map_err(StepError::Stopped)?;
    let chunk_rows = usize::try_from(options.chunk_rows.max(1)).unwrap_or(usize::MAX);
    let reserve = chunk_rows.min(MAX_RESERVED_ROWS);
    let mut chunk = Vec::with_capacity(reserve);
    let mut delivered: u64 = 0;
    let mut truncated = false;
    // `next` returns `None` after the last row, once it has read the reply of the next statement, if any.
    while let Some(row) = result.next().await.map_err(StepError::Server)? {
        if options.row_limit.is_some_and(|limit| delivered >= limit) {
            truncated = true;
            continue;
        }
        chunk.push(read_row(&readers, row).map_err(StepError::Stopped)?);
        delivered += 1;
        if chunk.len() >= chunk_rows {
            let full = std::mem::replace(&mut chunk, Vec::with_capacity(reserve));
            sink.rows(full).await.map_err(StepError::Stopped)?;
        }
    }
    if !chunk.is_empty() {
        sink.rows(chunk).await.map_err(StepError::Stopped)?;
    }
    let status = status_after_rows(result, delivered, truncated);
    sink.end_statement(&status)
        .await
        .map_err(StepError::Stopped)?;
    Ok(())
}

/// The status of a result set that has just ended. Its end-of-rows packet carries its warnings, and it stays the
/// connection's last OK packet unless the next statement has no result set: then that statement's OK packet has
/// replaced it, and the count is unknown (ADR-0028).
fn status_after_rows(
    result: &QueryResult<'_, 'static, TextProtocol>,
    rows: u64,
    truncated: bool,
) -> StatementStatus {
    let replaced = result.columns().is_some_and(|next| next.is_empty());
    if replaced {
        return StatementStatus {
            rows,
            truncated,
            warnings: None,
            ..StatementStatus::default()
        };
    }
    StatementStatus {
        affected_rows: result.affected_rows(),
        last_insert_id: result.last_insert_id(),
        warnings: Some(u32::from(result.warnings())),
        info: info(result),
        rows,
        truncated,
    }
}

fn info(result: &QueryResult<'_, 'static, TextProtocol>) -> Option<String> {
    let info = result.info();
    (!info.is_empty()).then(|| info.into_owned())
}

/// The core's values of a row, one per column.
fn read_row(readers: &[ColumnReader], mut row: Row) -> Result<Vec<DbValue>, DbError> {
    readers
        .iter()
        .enumerate()
        .map(|(index, reader)| match row.take::<Value, usize>(index) {
            Some(value) => reader.value(value),
            None => Err(reader.unreadable()),
        })
        .collect()
}
