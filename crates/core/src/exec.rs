//! Options and results of statement execution and transactions (§7.3, §7.4).

use std::time::Duration;

/// The rows a result returns unless the user asks for more (§7.3).
pub const DEFAULT_ROW_LIMIT: u64 = 1_000;

/// The rows in one chunk sent to a [`ResultSink`](crate::ResultSink) (§7.3).
pub const DEFAULT_CHUNK_ROWS: u32 = 1_000;

/// How to run statements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecOptions {
    /// The most rows to read from each result set, or `None` for all of them. A result cut at the limit is
    /// marked [`StatementStatus::truncated`].
    pub row_limit: Option<u64>,
    /// The most rows in one chunk passed to [`ResultSink::rows`](crate::ResultSink::rows); at least 1.
    pub chunk_rows: u32,
    /// The longest time a statement may run, or `None` for no limit. Drivers use the server's own timeout
    /// where it has one (§7.4) and return [`DbError::Timeout`](crate::DbError::Timeout) when it passes.
    pub timeout: Option<Duration>,
}

impl Default for ExecOptions {
    fn default() -> Self {
        Self {
            row_limit: Some(DEFAULT_ROW_LIMIT),
            chunk_rows: DEFAULT_CHUNK_ROWS,
            timeout: None,
        }
    }
}

/// A column of a result set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultColumn {
    /// The column's name or alias.
    pub name: String,
    /// The type as the driver names it, such as `"TIMESTAMP"` or `"BIGINT UNSIGNED"`.
    pub type_name: String,
    /// The digits of the fraction of a second that a time type holds, 0 to 6, or `None` for another type and when the
    /// server does not say.
    pub fraction_digits: Option<u8>,
}

/// The outcome of one statement, taken when that statement ends, so that a result never shows the next
/// statement's status (ADR-0004).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StatementStatus {
    /// The rows that the statement changed.
    pub affected_rows: u64,
    /// The value that the statement generated for an AUTO_INCREMENT column, if any.
    pub last_insert_id: Option<u64>,
    /// The number of warnings that the server reported, or `None` when the driver could not read the count for
    /// this statement. On MySQL and MariaDB that happens to a result set that is followed, in the same batch, by
    /// a statement without one, whose status replaces it before the driver can read it (ADR-0028).
    pub warnings: Option<u32>,
    /// The server's information message, such as "Rows matched: 1  Changed: 1  Warnings: 0".
    pub info: Option<String>,
    /// The rows passed to the sink, if the statement returned a result set.
    pub rows: u64,
    /// Whether the result set had more rows than [`ExecOptions::row_limit`].
    pub truncated: bool,
}

/// The outcome of a whole [`execute_stream`](crate::DbSession::execute_stream) call. The status of each
/// statement went to the sink as it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecSummary {
    /// The statements that ran.
    pub statements: u32,
    /// The time from sending the SQL to the end of the last result.
    pub elapsed: Duration,
}

/// The kind of transaction to begin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TxMode {
    /// A transaction that may read and write.
    ReadWrite,
    /// A transaction that may only read.
    ReadOnly,
}
