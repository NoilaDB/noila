//! The metadata session of each open connection, and the object tree's commands (MASTER.md §4.1, §7.2, T2.8,
//! ADR-0025).
//!
//! A connection is open while it has a metadata session. `open_connection` connects, directly or through the
//! connection's SSH tunnel, and the session stays until `close_connection`, or until the connection is edited or
//! deleted. The tunnel lives as long as its session (§7.9). The tree's commands run on that session one at a time per
//! connection; different connections run side by side. The user sessions of the tabs, reconnecting after a dropped
//! connection, and closing everything when the app quits come with the session manager in T2.9 (KI-33).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use noila_core::{
    ColumnDefault, ColumnDescription, DatabaseInfo, DbDriver, DbError, DbSession,
    ForeignKeyDescription, IndexDescription, IndexPart, ObjectKind, ObjectRef, Scope,
    TableDescription, TableRef,
};
use noila_driver_mysql::MySqlDriver;
use noila_ssh::Tunnel;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tokio::sync::{Mutex as AsyncMutex, OwnedMappedMutexGuard, OwnedMutexGuard};

use crate::connections::{self, ConnectInput, OpenedTunnel, db_error};
use crate::error::CommandError;
use crate::tunnel::{HostKeyPrompt, Tunnels, ssh_error};

/// The server of an open connection, as the tree shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ServerSummary {
    /// "MySQL" or "MariaDB".
    pub server: String,
    /// The version as the server reports it, such as "8.4.3".
    pub version: String,
}

/// What opening a connection ended with, when it did not fail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OpenOutcome {
    /// The connection is open; it may have been open already.
    Opened { server: ServerSummary },
    /// The SSH server's host key is in no `known_hosts` file. The user compares its fingerprint and trusts it with
    /// `trust_ssh_host_key`, then opens the connection again; nothing was sent to the server before this point.
    UnknownHostKey { prompt: HostKeyPrompt },
}

/// The kinds of objects that the tree lists, as the webview names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ObjectKindName {
    Table,
    View,
    Procedure,
    Function,
    Trigger,
    Event,
}

impl From<ObjectKindName> for ObjectKind {
    fn from(kind: ObjectKindName) -> Self {
        match kind {
            ObjectKindName::Table => Self::Table,
            ObjectKindName::View => Self::View,
            ObjectKindName::Procedure => Self::Procedure,
            ObjectKindName::Function => Self::Function,
            ObjectKindName::Trigger => Self::Trigger,
            ObjectKindName::Event => Self::Event,
        }
    }
}

/// A database of an open connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseItem {
    pub name: String,
    /// One of the server's own databases, such as `mysql` or `information_schema`.
    pub system: bool,
}

impl From<DatabaseInfo> for DatabaseItem {
    fn from(database: DatabaseInfo) -> Self {
        Self {
            name: database.name,
            system: database.system,
        }
    }
}

/// A column's default, in one form for MySQL and MariaDB (ADR-0024).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DefaultItem {
    /// The column defaults to NULL.
    Null,
    /// A constant, as text without quotes; binary values in `0x` notation.
    Value { text: String },
    /// An expression, as the server writes it, such as `CURRENT_TIMESTAMP`.
    Expression { sql: String },
}

impl From<ColumnDefault> for DefaultItem {
    fn from(default: ColumnDefault) -> Self {
        match default {
            ColumnDefault::Null => Self::Null,
            ColumnDefault::Value(text) => Self::Value { text },
            ColumnDefault::Expression(sql) => Self::Expression { sql },
        }
    }
}

/// A column of a table or view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ColumnItem {
    pub name: String,
    /// The type as the server writes it, such as `varchar(255)` or `int unsigned`.
    pub data_type: String,
    pub nullable: bool,
    /// The default, or `null` when the column has none.
    pub default: Option<DefaultItem>,
    pub auto_increment: bool,
    /// A generated column, computed from an expression.
    pub generated: bool,
}

impl From<ColumnDescription> for ColumnItem {
    fn from(column: ColumnDescription) -> Self {
        Self {
            name: column.name,
            data_type: column.data_type,
            nullable: column.nullable,
            default: column.default.map(DefaultItem::from),
            auto_increment: column.auto_increment,
            generated: column.generated,
        }
    }
}

/// A part of an index: a column, a column's first characters or bytes, or an expression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum IndexPartItem {
    Column {
        name: String,
        /// The length of a prefix index part, in characters or bytes. `rename_all` names only the variants.
        #[serde(rename = "prefixLength")]
        prefix_length: Option<u32>,
        descending: bool,
    },
    Expression {
        sql: String,
        descending: bool,
    },
}

impl From<IndexPart> for IndexPartItem {
    fn from(part: IndexPart) -> Self {
        match part {
            IndexPart::Column {
                name,
                prefix_length,
                descending,
            } => Self::Column {
                name,
                prefix_length,
                descending,
            },
            IndexPart::Expression { sql, descending } => Self::Expression { sql, descending },
        }
    }
}

/// An index of a table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct IndexItem {
    pub name: String,
    pub parts: Vec<IndexPartItem>,
    pub unique: bool,
    pub primary: bool,
}

impl From<IndexDescription> for IndexItem {
    fn from(index: IndexDescription) -> Self {
        Self {
            name: index.name,
            parts: index.parts.into_iter().map(IndexPartItem::from).collect(),
            unique: index.unique,
            primary: index.primary,
        }
    }
}

/// A foreign key of a table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ForeignKeyItem {
    pub name: String,
    pub columns: Vec<String>,
    pub referenced_database: String,
    pub referenced_table: String,
    pub referenced_columns: Vec<String>,
}

impl From<ForeignKeyDescription> for ForeignKeyItem {
    fn from(foreign_key: ForeignKeyDescription) -> Self {
        Self {
            name: foreign_key.name,
            columns: foreign_key.columns,
            referenced_database: foreign_key.referenced_table.database,
            referenced_table: foreign_key.referenced_table.name,
            referenced_columns: foreign_key.referenced_columns,
        }
    }
}

/// The columns, indexes and foreign keys of a table or view, in the driver's order (ADR-0024).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TableStructure {
    pub columns: Vec<ColumnItem>,
    pub indexes: Vec<IndexItem>,
    pub foreign_keys: Vec<ForeignKeyItem>,
}

impl From<TableDescription> for TableStructure {
    fn from(description: TableDescription) -> Self {
        Self {
            columns: description
                .columns
                .into_iter()
                .map(ColumnItem::from)
                .collect(),
            indexes: description
                .indexes
                .into_iter()
                .map(IndexItem::from)
                .collect(),
            foreign_keys: description
                .foreign_keys
                .into_iter()
                .map(ForeignKeyItem::from)
                .collect(),
        }
    }
}

/// An open connection: its metadata session, and the tunnel it goes through, if it has one.
pub struct OpenSession {
    session: Box<dyn DbSession>,
    tunnel: Option<Tunnel>,
    server: ServerSummary,
}

impl OpenSession {
    pub fn new(session: Box<dyn DbSession>, tunnel: Option<Tunnel>, server: ServerSummary) -> Self {
        Self {
            session,
            tunnel,
            server,
        }
    }

    async fn close(self) {
        if let Err(error) = self.session.close().await {
            tracing::debug!("closing a metadata session failed: {error}");
        }
        if let Some(tunnel) = self.tunnel {
            tunnel.close().await;
        }
    }
}

/// The place of one connection's session. Its lock is held while the connection opens and while a command runs on
/// it, so that the commands of one connection queue up.
type Slot = Arc<AsyncMutex<Option<OpenSession>>>;

/// The open connections, managed as Tauri state.
#[derive(Default)]
pub struct Sessions {
    slots: Mutex<HashMap<String, Slot>>,
}

/// The error of a command on a connection that is not open.
pub fn not_open() -> CommandError {
    CommandError::new(
        "CONNECTION_NOT_OPEN",
        "The connection is not open. Open it again.",
    )
}

/// The session of an open connection, locked for one command.
pub struct Locked(OwnedMappedMutexGuard<Option<OpenSession>, OpenSession>);

impl Locked {
    pub fn session(&mut self) -> &mut dyn DbSession {
        self.0.session.as_mut()
    }
}

impl Sessions {
    fn slots(&self) -> MutexGuard<'_, HashMap<String, Slot>> {
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn slot(&self, id: &str) -> Slot {
        self.slots().entry(id.to_owned()).or_default().clone()
    }

    /// Opens the connection `id` with `connect`, unless it is open already. While it opens, the connection's other
    /// commands wait. `connect` returns `None` when it stopped for the user, as on an unknown host key.
    pub async fn open<F, Fut>(&self, id: &str, connect: F) -> Result<OpenOutcome, CommandError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<Result<OpenSession, HostKeyPrompt>, CommandError>>,
    {
        let slot = self.slot(id);
        let mut held = slot.lock().await;
        if let Some(open) = held.as_ref() {
            return Ok(OpenOutcome::Opened {
                server: open.server.clone(),
            });
        }
        match connect().await? {
            Ok(open) => {
                let server = open.server.clone();
                *held = Some(open);
                Ok(OpenOutcome::Opened { server })
            }
            Err(prompt) => Ok(OpenOutcome::UnknownHostKey { prompt }),
        }
    }

    /// The session of the open connection `id`, for one command; `CONNECTION_NOT_OPEN` if it is not open.
    pub async fn lock(&self, id: &str) -> Result<Locked, CommandError> {
        let slot = self.slots().get(id).cloned().ok_or_else(not_open)?;
        OwnedMutexGuard::try_map(slot.lock_owned().await, Option::as_mut)
            .map(Locked)
            .map_err(|_| not_open())
    }

    /// Closes the connection `id`, after the command that runs on it ends. Nothing happens if it is not open.
    pub async fn close(&self, id: &str) {
        let Some(slot) = self.slots().get(id).cloned() else {
            return;
        };
        let open = slot.lock().await.take();
        if let Some(open) = open {
            open.close().await;
            tracing::info!("closed the connection {id}");
        }
    }

    /// Whether the connection `id` is open.
    #[cfg(test)]
    pub async fn is_open(&self, id: &str) -> bool {
        let slot = self.slots().get(id).cloned();
        match slot {
            Some(slot) => slot.lock().await.is_some(),
            None => false,
        }
    }
}

/// Connects with `input`, directly or through its tunnel, and reads the server's product and version.
async fn connect(
    tunnels: &Tunnels,
    input: ConnectInput,
) -> Result<Result<OpenSession, HostKeyPrompt>, CommandError> {
    let ConnectInput {
        mut config,
        secrets,
        tunnel,
    } = input;
    let tunnel = match tunnel {
        Some(tunnel_input) => match connections::open_tunnel(tunnels, tunnel_input).await? {
            OpenedTunnel::Open(tunnel) => Some(tunnel),
            OpenedTunnel::UnknownHostKey(prompt) => return Ok(Err(prompt)),
        },
        None => None,
    };
    if let Some(tunnel) = &tunnel {
        // The driver dials the tunnel; TLS still checks the database server's own name (ADR-0017).
        config.dial = tunnel.local_endpoint().clone();
    }
    let connected = async {
        let mut session = MySqlDriver::new().connect(&config, &secrets).await?;
        match session.server_info().await {
            Ok(info) => Ok((session, info)),
            Err(error) => {
                if let Err(close_error) = session.close().await {
                    tracing::debug!("closing the failed session failed: {close_error}");
                }
                Err(error)
            }
        }
    }
    .await;
    drop(secrets);
    match connected {
        Ok((session, info)) => Ok(Ok(OpenSession::new(
            session,
            tunnel,
            ServerSummary {
                server: info.flavor.to_string(),
                version: info.version_text,
            },
        ))),
        Err(error) => {
            tracing::info!("opening the connection failed: {error}");
            let forward_error = tunnel.as_ref().and_then(Tunnel::forward_error);
            if let Some(tunnel) = tunnel {
                tunnel.close().await;
            }
            // A refused forwarding closes the driver's connection at once; the SSH server's reason says more.
            Err(match forward_error {
                Some(forward_error) => ssh_error(&forward_error),
                None => db_error(&error),
            })
        }
    }
}

/// The command error for a driver error of a metadata command on the connection `id`.
fn failed(id: &str, error: &DbError) -> CommandError {
    tracing::info!("a metadata command on the connection {id} failed: {error}");
    db_error(error)
}

/// Opens the saved connection `id` with its metadata session, unless it is open already.
#[tauri::command]
#[specta::specta]
pub async fn open_connection(app: AppHandle, id: String) -> Result<OpenOutcome, CommandError> {
    let sessions = app.state::<Sessions>();
    sessions
        .open(&id, || async {
            let input = {
                let id = id.clone();
                connections::blocking(app.clone(), move |service| service.saved_input(&id)).await?
            };
            tracing::info!(
                "opening the connection {id} to {}:{}",
                input.config.dial.host,
                input.config.dial.port
            );
            connect(&app.state::<Tunnels>(), input).await
        })
        .await
}

/// Closes the connection `id`: its metadata session and its tunnel.
#[tauri::command]
#[specta::specta]
pub async fn close_connection(app: AppHandle, id: String) -> Result<(), CommandError> {
    app.state::<Sessions>().close(&id).await;
    Ok(())
}

/// The databases that the open connection's user can see, in the driver's order.
#[tauri::command]
#[specta::specta]
pub async fn list_databases(
    app: AppHandle,
    connection_id: String,
) -> Result<Vec<DatabaseItem>, CommandError> {
    let mut locked = app.state::<Sessions>().lock(&connection_id).await?;
    let databases = locked
        .session()
        .list_databases()
        .await
        .map_err(|error| failed(&connection_id, &error))?;
    Ok(databases.into_iter().map(DatabaseItem::from).collect())
}

/// The names of the objects of one kind in `database`, in the driver's order.
#[tauri::command]
#[specta::specta]
pub async fn list_objects(
    app: AppHandle,
    connection_id: String,
    database: String,
    kind: ObjectKindName,
) -> Result<Vec<String>, CommandError> {
    let scope = Scope { database };
    let mut locked = app.state::<Sessions>().lock(&connection_id).await?;
    let objects = locked
        .session()
        .list_objects(&scope, kind.into())
        .await
        .map_err(|error| failed(&connection_id, &error))?;
    Ok(objects.into_iter().map(|object| object.name).collect())
}

/// The columns, indexes and foreign keys of a table or view.
#[tauri::command]
#[specta::specta]
pub async fn describe_table(
    app: AppHandle,
    connection_id: String,
    database: String,
    name: String,
) -> Result<TableStructure, CommandError> {
    let table = TableRef { database, name };
    let mut locked = app.state::<Sessions>().lock(&connection_id).await?;
    let description = locked
        .session()
        .describe_table(&table)
        .await
        .map_err(|error| failed(&connection_id, &error))?;
    Ok(description.into())
}

/// The `CREATE` statement of an object, as the server writes it.
#[tauri::command]
#[specta::specta]
pub async fn get_ddl(
    app: AppHandle,
    connection_id: String,
    database: String,
    kind: ObjectKindName,
    name: String,
) -> Result<String, CommandError> {
    let object = ObjectRef {
        database,
        name,
        kind: kind.into(),
    };
    let mut locked = app.state::<Sessions>().lock(&connection_id).await?;
    locked
        .session()
        .get_ddl(&object)
        .await
        .map_err(|error| failed(&connection_id, &error))
}

#[cfg(test)]
mod tests;
