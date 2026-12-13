//! One connection to a MySQL or MariaDB server.

use std::fmt;

use mysql_async::Conn;
use mysql_async::prelude::Queryable;
use noila_core::{
    CancelHandle, CancelQuery, DatabaseInfo, DbError, DbSession, ExecOptions, ExecSummary,
    ObjectInfo, ObjectKind, ObjectRef, ResultSink, Scope, ServerFlavor, ServerInfo, ServerVersion,
    TableDescription, TableRef, TxMode, async_trait,
};

use crate::error::session_error;

/// The prefix that older MariaDB servers put before their version, so that old MySQL clients accept them.
const MARIADB_COMPATIBILITY_PREFIX: &str = "5.5.5-";

/// A session on a MySQL or MariaDB server. Open one with [`MySqlDriver`](crate::MySqlDriver).
///
/// If the future of a command is dropped before it finishes, the connection may be in the middle of a reply. The
/// next call then closes the connection and returns [`DbError::SessionClosed`], and so does every later call
/// (ADR-0004 point 5). The same happens after an error that ends the session ([`DbError::ends_session`]).
pub struct MySqlSession {
    /// `None` once the session is closed or dead.
    conn: Option<Conn>,
    /// Set while a command runs. Still set when the next call begins, it means the command's future was dropped.
    in_command: bool,
}

/// How a session talks to its server: its connection id, TLS, and character sets. The status bar and the connection
/// test of the UI can show it; the tests use it to see what the connection really does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionDetails {
    /// The server's id for this connection, as `CONNECTION_ID()` returns it. `KILL QUERY` uses it (§7.4).
    pub connection_id: u32,
    /// The TLS protocol version, such as `TLSv1.3`, or `None` without TLS.
    pub tls_version: Option<String>,
    /// The TLS cipher, such as `TLS_AES_256_GCM_SHA384`, or `None` without TLS.
    pub tls_cipher: Option<String>,
    /// `@@character_set_client`.
    pub character_set_client: Option<String>,
    /// `@@character_set_connection`.
    pub character_set_connection: Option<String>,
    /// `@@character_set_results`.
    pub character_set_results: Option<String>,
    /// `@@collation_connection`.
    pub collation_connection: Option<String>,
}

impl MySqlSession {
    pub(crate) fn new(conn: Conn) -> Self {
        Self {
            conn: Some(conn),
            in_command: false,
        }
    }

    /// The server's id for this connection, or `None` once the session is closed.
    pub fn connection_id(&self) -> Option<u32> {
        self.conn.as_ref().map(Conn::id)
    }

    /// Whether the session can still run commands.
    pub fn is_open(&self) -> bool {
        self.conn.is_some() && !self.in_command
    }

    /// Reads the session's TLS state and character sets from the server.
    ///
    /// # Errors
    ///
    /// [`DbError::SessionClosed`] if the session is closed, and the server's or the connection's error otherwise.
    pub async fn details(&mut self) -> Result<SessionDetails, DbError> {
        type CharacterSets = (
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
        );
        let conn = self.begin_command()?;
        let connection_id = conn.id();
        let result = async {
            let tls: Vec<(String, String)> = conn
                .query("SHOW SESSION STATUS WHERE Variable_name IN ('Ssl_version', 'Ssl_cipher')")
                .await?;
            let character_sets: Option<CharacterSets> = conn
                .query_first(
                    "SELECT @@character_set_client, @@character_set_connection, \
                     @@character_set_results, @@collation_connection",
                )
                .await?;
            Ok((tls, character_sets))
        }
        .await;
        let (tls, character_sets) = self.end_command(result)?;
        let status = |name: &str| {
            tls.iter()
                .find(|(variable, value)| variable.eq_ignore_ascii_case(name) && !value.is_empty())
                .map(|(_, value)| value.clone())
        };
        let (client, connection, results, collation) =
            character_sets.ok_or_else(|| no_row("the character set query"))?;
        Ok(SessionDetails {
            connection_id,
            tls_version: status("Ssl_version"),
            tls_cipher: status("Ssl_cipher"),
            character_set_client: client,
            character_set_connection: connection,
            character_set_results: results,
            collation_connection: collation,
        })
    }

    /// The connection for a new command, after checking that the last one finished.
    fn begin_command(&mut self) -> Result<&mut Conn, DbError> {
        if self.in_command {
            // The future of the last command was dropped while it ran: the connection may be in the middle of a
            // reply, so it is never used again (ADR-0004 point 5). Dropping it closes the socket.
            tracing::warn!("a MySQL session command was interrupted; the session is closed");
            self.conn = None;
            self.in_command = false;
        }
        let conn = self.conn.as_mut().ok_or(DbError::SessionClosed)?;
        self.in_command = true;
        Ok(conn)
    }

    /// Ends a command: maps its error, and closes the session if the error ends it.
    fn end_command<T>(&mut self, result: Result<T, mysql_async::Error>) -> Result<T, DbError> {
        self.in_command = false;
        result.map_err(|error| {
            let error = session_error(error);
            if error.ends_session() {
                self.conn = None;
            }
            error
        })
    }
}

impl fmt::Debug for MySqlSession {
    // Hand-written so that `mysql_async`'s options, which hold the password, are never printed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MySqlSession")
            .field("connection_id", &self.connection_id())
            .field("open", &self.is_open())
            .finish()
    }
}

#[async_trait]
impl DbSession for MySqlSession {
    async fn server_info(&mut self) -> Result<ServerInfo, DbError> {
        let conn = self.begin_command()?;
        let result = conn
            .query_first::<(String, String), _>("SELECT VERSION(), @@session.time_zone")
            .await;
        let (version_text, session_time_zone) = self
            .end_command(result)?
            .ok_or_else(|| no_row("SELECT VERSION()"))?;
        server_info(version_text, session_time_zone)
    }

    async fn list_databases(&mut self) -> Result<Vec<DatabaseInfo>, DbError> {
        Err(not_yet("listing databases"))
    }

    async fn list_objects(
        &mut self,
        _scope: &Scope,
        _kind: ObjectKind,
    ) -> Result<Vec<ObjectInfo>, DbError> {
        Err(not_yet("listing objects"))
    }

    async fn describe_table(&mut self, _table: &TableRef) -> Result<TableDescription, DbError> {
        Err(not_yet("describing a table"))
    }

    async fn get_ddl(&mut self, _object: &ObjectRef) -> Result<String, DbError> {
        Err(not_yet("reading DDL"))
    }

    async fn execute_stream(
        &mut self,
        _sql: &str,
        _options: ExecOptions,
        _sink: &mut dyn ResultSink,
    ) -> Result<ExecSummary, DbError> {
        Err(not_yet("running SQL"))
    }

    async fn begin(&mut self, _mode: TxMode) -> Result<(), DbError> {
        Err(not_yet("transactions"))
    }

    async fn commit(&mut self) -> Result<(), DbError> {
        Err(not_yet("transactions"))
    }

    async fn rollback(&mut self) -> Result<(), DbError> {
        Err(not_yet("transactions"))
    }

    fn cancel_handle(&self) -> CancelHandle {
        CancelHandle::new(NoCancelYet)
    }

    async fn close(mut self: Box<Self>) -> Result<(), DbError> {
        // A connection whose last command was interrupted is dropped, not sent a goodbye.
        let interrupted = self.in_command;
        match self.conn.take() {
            Some(conn) if !interrupted => conn.disconnect().await.map_err(session_error),
            _ => Ok(()),
        }
    }
}

/// `KILL QUERY` from a side connection comes with T4.4 (§7.4).
struct NoCancelYet;

#[async_trait]
impl CancelQuery for NoCancelYet {
    async fn cancel(&self) -> Result<(), DbError> {
        Err(not_yet("cancelling a statement"))
    }
}

/// The flavor and version from `VERSION()`: MariaDB says so in its version text, as in `11.8.10-MariaDB-ubu2404`.
pub(crate) fn server_info(
    version_text: String,
    session_time_zone: String,
) -> Result<ServerInfo, DbError> {
    let flavor = if version_text.to_ascii_lowercase().contains("mariadb") {
        ServerFlavor::MariaDb
    } else {
        ServerFlavor::MySql
    };
    let number = version_text
        .strip_prefix(MARIADB_COMPATIBILITY_PREFIX)
        .filter(|_| flavor == ServerFlavor::MariaDb)
        .unwrap_or(&version_text);
    let version = ServerVersion::parse_prefix(number).ok_or_else(|| DbError::Driver {
        message: format!("the server's version \"{version_text}\" cannot be read"),
    })?;
    Ok(ServerInfo {
        flavor,
        version,
        version_text,
        session_time_zone,
    })
}

fn not_yet(operation: &'static str) -> DbError {
    DbError::NotSupportedYet { operation }
}

fn no_row(what: &str) -> DbError {
    DbError::Driver {
        message: format!("{what} returned no row"),
    }
}
