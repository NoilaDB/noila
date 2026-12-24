//! Noila's domain types and the traits that every database driver implements (MASTER.md §7.1, ADR-0017).
//!
//! The app layer reaches a database only through these traits, so it contains no engine-specific SQL:
//!
//! - [`DbDriver`] opens sessions from a [`ConnectionConfig`] and a [`SecretBundle`];
//! - [`DbSession`] is one connection to the server: metadata, streamed execution into a [`ResultSink`],
//!   transactions, and a [`CancelHandle`] that stops the running statement from outside;
//! - [`SqlDialect`] owns the engine's SQL syntax, such as identifier quoting and literals;
//! - [`Browse`] builds the data tab's SELECT through a dialect, with its filters, sort and page;
//! - [`plan_edits`] writes the data tab's staged edits as SQL through a dialect, and [`apply_plan`] runs them in
//!   one transaction;
//! - [`copy_text`] writes rows as CSV, TSV, JSON or SQL, and [`cell_value_sql`] reads one whole value;
//! - [`DbError`] is every failure, with a stable [`code`](DbError::code) for the IPC error shape (§7.6);
//! - [`DbValue`] is a cell value as the server sent it, without lossy conversion (§7.5);
//! - [`ServerInfo`] carries the flavor and version, by which drivers detect features (§7.1).
//!
//! Dependency rules (ADR-0017): this crate depends on no other workspace crate, and a driver crate depends on
//! no workspace crate except this one. A driver never knows about SSH: the app layer opens the tunnel and
//! passes its local end as [`ConnectionConfig::dial`].

#![deny(missing_docs)]

mod browse;
mod config;
mod copy;
mod driver;
mod edit;
mod error;
mod exec;
mod meta;
mod server;
mod value;

#[cfg(test)]
mod tests;

/// The attribute for implementing this crate's async traits, re-exported so that every driver uses the
/// same version: `#[noila_core::async_trait]` on each `impl` of [`DbDriver`], [`DbSession`],
/// [`ResultSink`] and [`CancelQuery`].
pub use async_trait::async_trait;

pub use browse::{
    Browse, BrowseError, CheckedBrowse, ConditionError, ConditionProblem, Filter, FilterOperator,
    FilterValue, SortDirection, SortKey, hex_bytes,
};
pub use config::{ConnectionConfig, Endpoint, Secret, SecretBundle, TlsConfig, TlsMode};
pub use copy::{CopyError, CopyFormat, CopyRows, CopyValue, copy_text};
pub use driver::{CancelHandle, CancelQuery, DbDriver, DbSession, ResultSink, SqlDialect};
pub use edit::{
    ApplyError, ApplyIn, ApplyOutcome, Change, ColumnValue, EditError, EditKind, EditPlan,
    EditProblem, EditStatement, EditValue, Expect, NotEditable, RollbackReason, RowEdit,
    apply_plan, cell_value_sql, plan_edits,
};
pub use error::{DbError, ServerError, SqlPosition};
pub use exec::{
    DEFAULT_CHUNK_ROWS, DEFAULT_ROW_LIMIT, ExecOptions, ExecSummary, ResultColumn, StatementStatus,
    TxMode,
};
pub use meta::{
    ColumnDefault, ColumnDescription, DatabaseInfo, ForeignKeyDescription, IndexDescription,
    IndexPart, ObjectInfo, ObjectKind, ObjectRef, Scope, TableDescription, TableRef,
};
pub use server::{ServerFlavor, ServerInfo, ServerVersion};
pub use value::{Date, DateTime, DbValue, Time};
