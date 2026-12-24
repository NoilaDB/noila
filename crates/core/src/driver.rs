//! The traits that every database driver implements (§7.1, ADR-0017).

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;

use crate::{
    ConnectionConfig, DatabaseInfo, DbError, DbValue, ExecOptions, ExecSummary, ObjectInfo,
    ObjectKind, ObjectRef, ResultColumn, Scope, SecretBundle, ServerInfo, StatementStatus,
    TableDescription, TableRef, TxMode,
};

/// A database engine: MySQL and MariaDB share one driver, PostgreSQL gets its own (Phase 7).
#[async_trait]
pub trait DbDriver: Send + Sync {
    /// The engine's SQL syntax.
    fn dialect(&self) -> &dyn SqlDialect;

    /// Opens a session. The driver connects to `config.dial`, sets up TLS for `config.server_host`, signs in
    /// with `secrets`, and reads the [`ServerInfo`]. It keeps no copy of `secrets`.
    async fn connect(
        &self,
        config: &ConnectionConfig,
        secrets: &SecretBundle,
    ) -> Result<Box<dyn DbSession>, DbError>;
}

/// One connection to a server, used by one owner at a time: the metadata session of a connection or the
/// session of one tab (§7.2). Transaction state belongs to the session.
///
/// Rules for every implementation (ADR-0004, ADR-0017):
/// - a method's future is never dropped while it runs a command: the session manager runs each session on
///   its own task and stops a statement only through [`cancel_handle`](DbSession::cancel_handle);
/// - after an error for which [`DbError::ends_session`] is true, the session is closed, and further calls
///   return [`DbError::SessionClosed`];
/// - an operation whose roadmap task has not come yet returns [`DbError::NotSupportedYet`].
#[async_trait]
pub trait DbSession: Send {
    /// The server's flavor, version and session time zone.
    async fn server_info(&mut self) -> Result<ServerInfo, DbError>;

    /// The databases the user can see.
    async fn list_databases(&mut self) -> Result<Vec<DatabaseInfo>, DbError>;

    /// The objects of one kind in `scope`.
    async fn list_objects(
        &mut self,
        scope: &Scope,
        kind: ObjectKind,
    ) -> Result<Vec<ObjectInfo>, DbError>;

    /// The columns, indexes and foreign keys of a table.
    async fn describe_table(&mut self, table: &TableRef) -> Result<TableDescription, DbError>;

    /// The statement that creates `object`, as the server writes it.
    async fn get_ddl(&mut self, object: &ObjectRef) -> Result<String, DbError>;

    /// Runs `sql`, which may hold several statements, and passes each result to `sink` as it arrives, in
    /// chunks of at most `options.chunk_rows` rows. For each statement in order: [`ResultSink::begin_result`]
    /// if it returns rows, then [`ResultSink::rows`] for each chunk, then [`ResultSink::end_statement`].
    /// The first failing statement ends the call with its error. A cancelled statement ends it with
    /// [`DbError::Cancelled`], whatever the server returned.
    async fn execute_stream(
        &mut self,
        sql: &str,
        options: ExecOptions,
        sink: &mut dyn ResultSink,
    ) -> Result<ExecSummary, DbError>;

    /// Begins a transaction.
    async fn begin(&mut self, mode: TxMode) -> Result<(), DbError>;

    /// Commits the open transaction.
    async fn commit(&mut self) -> Result<(), DbError>;

    /// Rolls back the open transaction.
    async fn rollback(&mut self) -> Result<(), DbError>;

    /// Whether a transaction is open, as the server says: a server can end one by itself, as MySQL does for the
    /// victim of a deadlock (T3.5, ADR-0033).
    async fn in_transaction(&mut self) -> Result<bool, DbError>;

    /// Marks a point in the open transaction for [`rollback_to_savepoint`](DbSession::rollback_to_savepoint). A
    /// later call replaces the point (T3.5, ADR-0033).
    async fn savepoint(&mut self) -> Result<(), DbError>;

    /// Undoes what the open transaction did since [`savepoint`](DbSession::savepoint). The transaction stays open.
    async fn rollback_to_savepoint(&mut self) -> Result<(), DbError>;

    /// A handle that cancels the statement this session is running, from another task (§7.4). Take it
    /// before the statement starts, because the session is borrowed while it runs.
    fn cancel_handle(&self) -> CancelHandle;

    /// Closes the connection cleanly.
    async fn close(self: Box<Self>) -> Result<(), DbError>;
}

/// Receives the results of [`DbSession::execute_stream`]. Each method may wait, for example until the UI has
/// taken the previous chunk: that is how memory stays bounded while a large result streams (§7.3). An error
/// stops the execution and becomes its result.
#[async_trait]
pub trait ResultSink: Send {
    /// A statement returned a result set with these columns. Its rows follow.
    async fn begin_result(&mut self, columns: &[ResultColumn]) -> Result<(), DbError>;

    /// The next rows of the current result set, each with one value per column.
    async fn rows(&mut self, rows: Vec<Vec<DbValue>>) -> Result<(), DbError>;

    /// A statement ended, with or without a result set.
    async fn end_statement(&mut self, status: &StatementStatus) -> Result<(), DbError>;
}

/// The engine-specific way to stop a running statement: on MySQL and MariaDB, `KILL QUERY` from a side
/// connection; on PostgreSQL, its cancel request (§7.4).
#[async_trait]
pub trait CancelQuery: Send + Sync {
    /// Asks the server to stop the statement that the session is running, if any. It returns once the
    /// request is done; the running [`DbSession::execute_stream`] then returns [`DbError::Cancelled`].
    async fn cancel(&self) -> Result<(), DbError>;
}

/// Cancels the running statement of one session. It can be cloned and used from any task.
#[derive(Clone)]
pub struct CancelHandle(Arc<dyn CancelQuery>);

impl CancelHandle {
    /// Wraps the driver's way to cancel.
    pub fn new(canceller: impl CancelQuery + 'static) -> Self {
        Self(Arc::new(canceller))
    }

    /// Asks the server to stop the session's running statement, if any.
    pub async fn cancel(&self) -> Result<(), DbError> {
        self.0.cancel().await
    }
}

impl fmt::Debug for CancelHandle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("CancelHandle")
    }
}

/// The SQL syntax of an engine. The app layer and the AI tools build SQL only through it, never by writing
/// engine syntax themselves (§7.1). Each method comes with the task that first needs it (ADR-0017): statement
/// splitting, DDL generation and the `sqlparser` dialect are added later.
pub trait SqlDialect: Send + Sync {
    /// `name` as a quoted identifier, with any quote character inside it escaped, so that it is always read
    /// as one name.
    fn quote_identifier(&self, name: &str) -> String;

    /// `value` as a string literal that the server reads as exactly `value`, whatever the session's settings
    /// (T3.3, ADR-0031).
    fn quote_string(&self, value: &str) -> String;

    /// `bytes` as a binary string literal.
    fn quote_bytes(&self, bytes: &[u8]) -> String;

    /// `bits`, which holds only `0` and `1`, as a literal of a BIT value (T3.6, ADR-0034).
    fn quote_bits(&self, bits: &str) -> String;

    /// The spatial value `wkb`, as the driver read it, with its spatial reference system, as an expression that a
    /// spatial column takes (T3.6, ADR-0034).
    fn quote_geometry(&self, srid: u32, wkb: &[u8]) -> String;

    /// The clause that returns at most `limit` rows after skipping `offset` (T3.3).
    fn pagination(&self, limit: u64, offset: u64) -> String;

    /// Checks that `condition`, SQL that the user wrote for a `WHERE` clause, is one expression that cannot end
    /// the statement, comment out its rest, or reach outside the parentheses that it is put in (T3.3, ADR-0031).
    /// It may still refer to columns that do not exist, or be otherwise wrong: the server says so.
    ///
    /// # Errors
    ///
    /// The first problem found, with where it is.
    fn check_condition(&self, condition: &str) -> Result<(), crate::ConditionError>;

    /// A condition that is true when `left` and `right` are equal or both NULL, such as MySQL's `left <=> right`
    /// (T3.4, ADR-0032).
    fn not_distinct(&self, left: &str, right: &str) -> String;

    /// Whether a value of a column of `data_type`, as [`ColumnDescription::data_type`](crate::ColumnDescription)
    /// writes it, equals the literal of the value that the driver read: false for a FLOAT, whose value the server
    /// compares as a DOUBLE, and for types such as JSON or geometry that the server does not compare as their text
    /// (T3.4, ADR-0032).
    fn compares_exactly(&self, data_type: &str) -> bool;
}
