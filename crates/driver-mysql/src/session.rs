//! One connection to a MySQL or MariaDB server.

use std::fmt;
use std::time::Instant;

use mysql_async::consts::StatusFlags;
use mysql_async::prelude::Queryable;
use mysql_async::{Conn, Params, Row};
use noila_core::{
    CancelHandle, CancelQuery, DatabaseInfo, DbError, DbSession, ExecOptions, ExecSummary,
    ObjectInfo, ObjectKind, ObjectRef, ResultSink, Scope, ServerFlavor, ServerInfo, ServerVersion,
    TableDescription, TableRef, TxMode, async_trait,
};

use crate::error::session_error;
use crate::execute::{self, Failure};
use crate::metadata::{self, ColumnRow, ForeignKeyRow, IndexRow};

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
    /// The server's flavor and version, read when the session opened. Metadata queries depend on them (ADR-0024).
    server: Option<ServerInfo>,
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
            server: None,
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

    /// The server's information, as read when the session opened.
    async fn server(&mut self) -> Result<ServerInfo, DbError> {
        match &self.server {
            Some(server) => Ok(server.clone()),
            None => self.server_info().await,
        }
    }

    /// Runs a prepared statement with `params` and returns its rows.
    async fn rows(
        &mut self,
        sql: &str,
        params: impl Into<Params> + Send,
    ) -> Result<Vec<Row>, DbError> {
        let conn = self.begin_command()?;
        let result = conn.exec(sql, params).await;
        self.end_command(result)
    }

    /// Runs `sql` as text and returns its first row, if any.
    async fn first_row(&mut self, sql: &str) -> Result<Option<Row>, DbError> {
        let conn = self.begin_command()?;
        let result = conn.query_first(sql).await;
        self.end_command(result)
    }

    /// Runs `sql`, a statement without a result, as text.
    async fn simple(&mut self, sql: &str) -> Result<(), DbError> {
        let conn = self.begin_command()?;
        let result = conn.query_drop(sql).await;
        self.end_command(result)
    }

    /// Whether the user can see `database`.
    async fn database_exists(&mut self, database: &str) -> Result<bool, DbError> {
        let rows = self.rows(metadata::DATABASE_EXISTS, (database,)).await?;
        let mut counts = rows
            .into_iter()
            .map(|row| metadata::convert::<(u64,)>(row, "information_schema.SCHEMATA"));
        Ok(counts.next().transpose()?.is_some_and(|(count,)| count > 0))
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
        let info = server_info(version_text, session_time_zone)?;
        self.server = Some(info.clone());
        Ok(info)
    }

    async fn list_databases(&mut self) -> Result<Vec<DatabaseInfo>, DbError> {
        let conn = self.begin_command()?;
        let result = conn.query::<Row, _>(metadata::DATABASES).await;
        let mut databases = self
            .end_command(result)?
            .into_iter()
            .map(|row| {
                let (name,) = metadata::convert::<(String,)>(row, "information_schema.SCHEMATA")?;
                Ok(DatabaseInfo {
                    system: metadata::is_system_database(&name),
                    name,
                })
            })
            .collect::<Result<Vec<_>, DbError>>()?;
        metadata::sort_by_name(&mut databases, |database| &database.name);
        Ok(databases)
    }

    async fn list_objects(
        &mut self,
        scope: &Scope,
        kind: ObjectKind,
    ) -> Result<Vec<ObjectInfo>, DbError> {
        let database = scope.database.as_str();
        let names = match kind {
            ObjectKind::Table | ObjectKind::View => {
                let flavor = self.server().await?.flavor;
                let rows = self.rows(metadata::TABLES, (database,)).await?;
                let mut names = Vec::new();
                for row in rows {
                    let (name, table_type) =
                        metadata::convert::<(String, String)>(row, "information_schema.TABLES")?;
                    if metadata::table_kind(flavor, &table_type) == Some(kind) {
                        names.push(name);
                    }
                }
                names
            }
            ObjectKind::Procedure | ObjectKind::Function => {
                let routine_type = metadata::routine_type(kind).unwrap_or_default();
                let rows = self
                    .rows(metadata::ROUTINES, (database, routine_type))
                    .await?;
                names_of(rows, "information_schema.ROUTINES")?
            }
            ObjectKind::Trigger => {
                let rows = self.rows(metadata::TRIGGERS, (database,)).await?;
                names_of(rows, "information_schema.TRIGGERS")?
            }
            ObjectKind::Event => {
                let rows = self.rows(metadata::EVENTS, (database,)).await?;
                names_of(rows, "information_schema.EVENTS")?
            }
        };
        // An empty list is either an empty folder or a database that the user cannot see.
        if names.is_empty() && !self.database_exists(database).await? {
            return Err(DbError::ObjectNotFound {
                object: metadata::describe_database(database),
            });
        }
        let mut objects: Vec<ObjectInfo> = names
            .into_iter()
            .map(|name| ObjectInfo { name, kind })
            .collect();
        metadata::sort_by_name(&mut objects, |object| &object.name);
        Ok(objects)
    }

    async fn describe_table(&mut self, table: &TableRef) -> Result<TableDescription, DbError> {
        let server = self.server().await?;
        let names = (table.database.as_str(), table.name.as_str());
        let columns = self
            .rows(metadata::COLUMNS, names)
            .await?
            .into_iter()
            .map(|row| Ok(ColumnRow::from_row(row)?.describe(server.flavor)))
            .collect::<Result<Vec<_>, DbError>>()?;
        if columns.is_empty() {
            // Every table and view has a column, so it does not exist or the user cannot see it.
            return Err(DbError::ObjectNotFound {
                object: metadata::describe_object(ObjectKind::Table, &table.database, &table.name),
            });
        }
        let index_rows = self
            .rows(metadata::indexes_query(&server), names)
            .await?
            .into_iter()
            .map(IndexRow::from_row)
            .collect::<Result<Vec<_>, DbError>>()?;
        let key_rows = self
            .rows(metadata::FOREIGN_KEYS, names)
            .await?
            .into_iter()
            .map(ForeignKeyRow::from_row)
            .collect::<Result<Vec<_>, DbError>>()?;
        Ok(TableDescription {
            columns,
            indexes: metadata::indexes(index_rows)?,
            foreign_keys: metadata::foreign_keys(key_rows),
        })
    }

    async fn get_ddl(&mut self, object: &ObjectRef) -> Result<String, DbError> {
        let describe = || metadata::describe_object(object.kind, &object.database, &object.name);
        let (sql, column) = metadata::ddl_statement(object);
        let row = self
            .first_row(&sql)
            .await
            .map_err(|error| metadata::not_found(error, describe))?
            .ok_or_else(|| DbError::ObjectNotFound { object: describe() })?;
        metadata::ddl_from_row(row, column, object)
    }

    async fn execute_stream(
        &mut self,
        sql: &str,
        options: ExecOptions,
        sink: &mut dyn ResultSink,
    ) -> Result<ExecSummary, DbError> {
        // `max_execution_time` and `max_statement_time` come with T4.4 (§7.4).
        if options.timeout.is_some() {
            return Err(not_yet("statement timeouts"));
        }
        let started = Instant::now();
        let conn = self.begin_command()?;
        match execute::run(conn, sql, &options, sink)
            .await
            .map_err(|failure| *failure)
        {
            Ok(statements) => {
                self.in_command = false;
                Ok(ExecSummary {
                    statements,
                    elapsed: started.elapsed(),
                })
            }
            Err(Failure::Server(error)) => self.end_command(Err(error)),
            // The rest of the batch was read, so the session stays open unless that lost the connection.
            Err(Failure::Stopped { error, drained }) => match self.end_command(drained) {
                Err(lost) if lost.ends_session() => Err(lost),
                _ => Err(error),
            },
        }
    }

    async fn begin(&mut self, mode: TxMode) -> Result<(), DbError> {
        self.simple(match mode {
            TxMode::ReadWrite => "START TRANSACTION READ WRITE",
            TxMode::ReadOnly => "START TRANSACTION READ ONLY",
        })
        .await
    }

    async fn commit(&mut self) -> Result<(), DbError> {
        self.simple("COMMIT").await
    }

    async fn rollback(&mut self) -> Result<(), DbError> {
        self.simple("ROLLBACK").await
    }

    async fn in_transaction(&mut self) -> Result<bool, DbError> {
        // The reply of any statement says whether a transaction is open; `DO 0` does nothing else, and does not
        // depend on what the last statement's reply was.
        let conn = self.begin_command()?;
        let result = conn.query_drop("DO 0").await;
        let open = conn.last_ok_packet().is_some_and(|ok| {
            ok.status_flags()
                .contains(StatusFlags::SERVER_STATUS_IN_TRANS)
        });
        self.end_command(result)?;
        Ok(open)
    }

    async fn savepoint(&mut self) -> Result<(), DbError> {
        // A savepoint of the same name replaces the last one.
        self.simple("SAVEPOINT noila_apply").await
    }

    async fn rollback_to_savepoint(&mut self) -> Result<(), DbError> {
        self.simple("ROLLBACK TO SAVEPOINT noila_apply").await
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

/// The names in the first column of `rows`.
fn names_of(rows: Vec<Row>, what: &str) -> Result<Vec<String>, DbError> {
    rows.into_iter()
        .map(|row| metadata::convert::<(String,)>(row, what).map(|(name,)| name))
        .collect()
}

fn not_yet(operation: &'static str) -> DbError {
    DbError::NotSupportedYet { operation }
}

fn no_row(what: &str) -> DbError {
    DbError::Driver {
        message: format!("{what} returned no row"),
    }
}
