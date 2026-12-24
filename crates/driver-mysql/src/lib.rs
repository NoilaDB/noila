//! Noila's MySQL and MariaDB driver (MASTER.md §7.1, ADR-0004, ADR-0019).
//!
//! [`MySqlDriver`] implements [`noila_core::DbDriver`] on top of `mysql_async`. This version connects: TCP to
//! [`ConnectionConfig::dial`](noila_core::ConnectionConfig::dial), the five TLS modes with a CA file and a client
//! certificate, sign-in, the `utf8mb4` character set, and [`noila_core::DbSession::server_info`]. It reads
//! metadata: databases, objects of each kind, table descriptions and DDL, in one form for MySQL and MariaDB
//! (ADR-0024). It runs SQL text and streams each statement's rows to a sink, in chunks, with each statement's status
//! (ADR-0028). The other session operations come with their roadmap tasks and return
//! [`noila_core::DbError::NotSupportedYet`] until then.
//!
//! Rules (ADR-0004 point 5, ADR-0019):
//! - the modes that verify the server's certificate trust the operating system's roots and the connection's CA
//!   file, never the root list that `mysql_async` compiles in;
//! - a session whose command was interrupted, because the caller dropped its future, is closed and never used
//!   again;
//! - the connection's character set is set to `utf8mb4` explicitly, and no other session setting is changed;
//! - error messages never contain the password or the private key.
#![deny(missing_docs)]

mod dialect;
mod driver;
mod error;
mod execute;
mod metadata;
mod session;
mod tls;
mod values;

#[cfg(test)]
mod tests;

pub use dialect::MySqlDialect;
pub use driver::MySqlDriver;
pub use session::{MySqlSession, SessionDetails};
