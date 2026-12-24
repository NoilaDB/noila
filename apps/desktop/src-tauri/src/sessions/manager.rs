//! The session manager (MASTER.md §7.2, T2.9, ADR-0026). For each open connection it keeps the connection's SSH
//! tunnel, its metadata session, which the object tree uses, and the user sessions of its tabs.
//!
//! - A connection is open from [`Sessions::open`] until [`Sessions::close`]. Its sessions share its tunnel.
//! - Commands run on a session one at a time, each within the command timeout. An error that ends the session
//!   ([`DbError::ends_session`]), or the timeout, marks the session lost: the session is dropped, and every later
//!   command on it fails with `CONNECTION_LOST` without reaching the server, until the session is reconnected.
//!   Nothing runs again by itself (§7.2).
//! - [`Sessions::reconnect`] and [`Sessions::reconnect_tab`] replace a lost session with a new one: through the
//!   connection's tunnel while it is up, and through a new tunnel when it is down.
//! - [`Sessions::close_all`] closes every session and tunnel when the app quits.

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use noila_core::{DbError, DbSession};
use noila_ssh::Tunnel;
use tokio::sync::Mutex as AsyncMutex;
use tokio::task::JoinSet;

use super::{OpenOutcome, ServerSummary};
use crate::connections::db_error;
use crate::error::CommandError;
use crate::tunnel::HostKeyPrompt;

/// How long a command may wait for the server before its session counts as lost (ADR-0026).
pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(60);
/// How long closing one session may take; a server that does not answer is left to the operating system.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);

/// The future of a command on a session. It may borrow only the session.
pub type SessionFuture<'s, T> = Pin<Box<dyn Future<Output = Result<T, DbError>> + Send + 's>>;

/// A new session, as `connect` returns it.
pub struct Connected {
    pub session: Box<dyn DbSession>,
    /// The tunnel that `connect` opened, because it was given none and the connection has SSH settings.
    pub tunnel: Option<Tunnel>,
    pub server: ServerSummary,
}

/// What `connect` returns: a new session, or the unknown host key of an SSH server, which the user decides on.
pub type ConnectResult = Result<Result<Connected, HostKeyPrompt>, CommandError>;

/// The session that a command runs on.
#[derive(Debug, Clone, Copy)]
pub enum Target<'a> {
    /// The metadata session of the connection with this ID.
    Metadata(&'a str),
    /// The tab session with this ID.
    Tab(&'a str),
}

impl fmt::Display for Target<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Metadata(id) => write!(formatter, "the metadata session of the connection {id}"),
            Self::Tab(id) => write!(formatter, "the tab session {id}"),
        }
    }
}

/// A session's place. Its lock is held while a command runs on the session, and while the session is reconnected or
/// closed.
type Slot = Arc<AsyncMutex<State>>;

enum State {
    Open {
        session: Box<dyn DbSession>,
        /// The tunnel that the session goes through, whose reason is the session's when the tunnel ends.
        tunnel: Option<Arc<Tunnel>>,
    },
    /// Lost: every command returns this error until the session is reconnected.
    Lost(CommandError),
    /// Closed by `close_tab` while a command waited for it.
    Closed,
}

fn slot(state: State) -> Slot {
    Arc::new(AsyncMutex::new(state))
}

/// An open connection.
struct Connection {
    server: ServerSummary,
    /// Shared by the connection's sessions. Replaced when it has ended and a new session opens a new one.
    tunnel: Option<Arc<Tunnel>>,
    metadata: Slot,
    tabs: HashMap<String, Slot>,
}

/// A new session and the tunnel it goes through.
type NewSession = (Box<dyn DbSession>, Option<Arc<Tunnel>>);

impl Connection {
    /// Connects a new session: through the connection's tunnel while it is up, and otherwise as the saved
    /// connection says, which opens a new tunnel if it has SSH settings. A new tunnel replaces the old one.
    async fn connect<F, Fut>(
        &mut self,
        connect: F,
    ) -> Result<Result<NewSession, HostKeyPrompt>, CommandError>
    where
        F: FnOnce(Option<Arc<Tunnel>>) -> Fut,
        Fut: Future<Output = ConnectResult>,
    {
        let through = self
            .tunnel
            .clone()
            .filter(|tunnel| tunnel.closed_reason().is_none());
        let connected = match connect(through).await? {
            Ok(connected) => connected,
            Err(prompt) => return Ok(Err(prompt)),
        };
        if let Some(tunnel) = connected.tunnel
            && let Some(old) = self.tunnel.replace(Arc::new(tunnel))
        {
            close_tunnel(old).await;
        }
        self.server = connected.server;
        Ok(Ok((connected.session, self.tunnel.clone())))
    }
}

/// A saved connection's place. Its lock is held while the connection opens, gets a session, or closes; a command
/// holds it only to find its session.
type Entry = Arc<AsyncMutex<Option<Connection>>>;

/// The open connections and their sessions, managed as Tauri state.
pub struct Sessions {
    /// By connection ID. A closed connection keeps its entry, with nothing in it.
    connections: Mutex<HashMap<String, Entry>>,
    /// The connection of each open tab session.
    tabs: Mutex<HashMap<String, String>>,
    next_tab: AtomicU64,
    command_timeout: Duration,
}

impl Default for Sessions {
    fn default() -> Self {
        Self::new(COMMAND_TIMEOUT)
    }
}

/// The error of a command on a session that is not open: `CONNECTION_NOT_OPEN` for a connection's metadata session,
/// `SESSION_NOT_OPEN` for a tab session.
pub fn not_open(target: Target<'_>) -> CommandError {
    match target {
        Target::Metadata(_) => CommandError::new(
            "CONNECTION_NOT_OPEN",
            "The connection is not open. Open it again.",
        ),
        Target::Tab(_) => CommandError::new("SESSION_NOT_OPEN", "The session is not open."),
    }
}

/// The error of every command on a lost session. The message is the reason, which the UI shows under its own text.
fn lost(reason: String) -> CommandError {
    CommandError::new("CONNECTION_LOST", reason)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Sessions {
    /// Sessions whose commands may wait `command_timeout` for the server.
    pub fn new(command_timeout: Duration) -> Self {
        Self {
            connections: Mutex::new(HashMap::new()),
            tabs: Mutex::new(HashMap::new()),
            next_tab: AtomicU64::new(0),
            command_timeout,
        }
    }

    fn entry(&self, id: &str) -> Entry {
        lock(&self.connections)
            .entry(id.to_owned())
            .or_default()
            .clone()
    }

    fn existing(&self, id: &str) -> Option<Entry> {
        lock(&self.connections).get(id).cloned()
    }

    /// Opens the connection `id` with its metadata session, unless it is open already. `connect` gets no tunnel and
    /// opens one if the connection has SSH settings. While it connects, the connection's other commands wait.
    pub async fn open<F, Fut>(&self, id: &str, connect: F) -> Result<OpenOutcome, CommandError>
    where
        F: FnOnce(Option<Arc<Tunnel>>) -> Fut,
        Fut: Future<Output = ConnectResult>,
    {
        let entry = self.entry(id);
        let mut held = entry.lock().await;
        if let Some(connection) = held.as_ref() {
            return Ok(OpenOutcome::Opened {
                server: connection.server.clone(),
            });
        }
        let connected = match connect(None).await? {
            Ok(connected) => connected,
            Err(prompt) => return Ok(OpenOutcome::UnknownHostKey { prompt }),
        };
        let tunnel = connected.tunnel.map(Arc::new);
        let server = connected.server.clone();
        *held = Some(Connection {
            server: connected.server,
            metadata: slot(State::Open {
                session: connected.session,
                tunnel: tunnel.clone(),
            }),
            tunnel,
            tabs: HashMap::new(),
        });
        tracing::info!("opened the connection {id}");
        Ok(OpenOutcome::Opened { server })
    }

    /// The place of `target`'s session.
    async fn slot(&self, target: Target<'_>) -> Result<Slot, CommandError> {
        let (connection_id, tab) = match target {
            Target::Metadata(id) => (id.to_owned(), None),
            Target::Tab(tab) => {
                let connection_id = lock(&self.tabs).get(tab).cloned();
                (connection_id.ok_or_else(|| not_open(target))?, Some(tab))
            }
        };
        let entry = self
            .existing(&connection_id)
            .ok_or_else(|| not_open(target))?;
        let held = entry.lock().await;
        let connection = held.as_ref().ok_or_else(|| not_open(target))?;
        match tab {
            None => Ok(Arc::clone(&connection.metadata)),
            Some(tab) => connection
                .tabs
                .get(tab)
                .cloned()
                .ok_or_else(|| not_open(target)),
        }
    }

    /// Runs `command` on `target`'s session, after the commands before it, within the command timeout.
    ///
    /// # Errors
    ///
    /// - `CONNECTION_NOT_OPEN` or `SESSION_NOT_OPEN` if there is no such session;
    /// - `CONNECTION_LOST` if the session is lost, or if this command lost it: by an error that ends the session, or
    ///   by the timeout. The command is not run again;
    /// - the driver's error otherwise, and the session stays open.
    pub async fn run<T, F>(&self, target: Target<'_>, command: F) -> Result<T, CommandError>
    where
        F: for<'s> FnOnce(&'s mut dyn DbSession) -> SessionFuture<'s, T>,
    {
        self.run_within(target, Some(self.command_timeout), command)
            .await
    }

    /// Runs `command`, which runs SQL that the user wrote or asked for, as [`run`](Self::run) does, with two
    /// differences (ADR-0029):
    /// - there is no command timeout, because such SQL may rightly take longer. Only an error that ends the session
    ///   marks it lost. Until statements can be cancelled (T4.4), nothing else stops it, and the session's next
    ///   command, and closing it, wait for it (KI-46);
    /// - a failure's message, which may quote the SQL, is logged only at debug level (MASTER.md §7.10).
    pub async fn run_sql<T, F>(&self, target: Target<'_>, command: F) -> Result<T, CommandError>
    where
        F: for<'s> FnOnce(&'s mut dyn DbSession) -> SessionFuture<'s, T>,
    {
        self.run_within(target, None, command).await
    }

    /// Runs `command` within `timeout`, or without a timeout, and then only for SQL (see [`run_sql`](Self::run_sql)).
    async fn run_within<T, F>(
        &self,
        target: Target<'_>,
        timeout: Option<Duration>,
        command: F,
    ) -> Result<T, CommandError>
    where
        F: for<'s> FnOnce(&'s mut dyn DbSession) -> SessionFuture<'s, T>,
    {
        let slot = self.slot(target).await?;
        let mut state = slot.lock().await;
        let (session, tunnel) = match &mut *state {
            State::Open { session, tunnel } => (session, tunnel),
            State::Lost(error) => return Err(error.clone()),
            State::Closed => return Err(not_open(target)),
        };
        let running = command(session.as_mut());
        let finished = match timeout {
            Some(limit) => tokio::time::timeout(limit, running).await,
            None => Ok(running.await),
        };
        let reason = match finished {
            Ok(Ok(value)) => return Ok(value),
            Ok(Err(error)) if !error.ends_session() => {
                if timeout.is_some() {
                    tracing::info!("a command on {target} failed: {error}");
                } else {
                    tracing::info!("SQL on {target} failed with {}", error.code());
                    tracing::debug!("SQL on {target} failed: {error}");
                }
                return Err(db_error(&error));
            }
            // A tunnel that ended is the reason, more than the driver's lost connection.
            Ok(Err(error)) => match tunnel.as_deref().and_then(Tunnel::closed_reason) {
                Some(tunnel_error) => tunnel_error.to_string(),
                None => error.to_string(),
            },
            // The command may still wait for its reply, so the session is never used again (ADR-0004 point 5).
            Err(_) => format!(
                "The server did not answer within {} seconds.",
                timeout.unwrap_or(self.command_timeout).as_secs()
            ),
        };
        tracing::info!("{target} was lost: {reason}");
        let error = lost(reason);
        *state = State::Lost(error.clone());
        Err(error)
    }

    /// Replaces the connection's lost metadata session with a new one. If the session is open, nothing happens; if
    /// the connection is not open, it opens.
    pub async fn reconnect<F, Fut>(&self, id: &str, connect: F) -> Result<OpenOutcome, CommandError>
    where
        F: FnOnce(Option<Arc<Tunnel>>) -> Fut,
        Fut: Future<Output = ConnectResult>,
    {
        let entry = self.entry(id);
        let mut held = entry.lock().await;
        let Some(connection) = held.as_mut() else {
            drop(held);
            return self.open(id, connect).await;
        };
        let slot = Arc::clone(&connection.metadata);
        let mut state = slot.lock().await;
        if !matches!(*state, State::Open { .. }) {
            match connection.connect(connect).await? {
                Ok((session, tunnel)) => *state = State::Open { session, tunnel },
                Err(prompt) => return Ok(OpenOutcome::UnknownHostKey { prompt }),
            }
            tracing::info!("reconnected {}", Target::Metadata(id));
        }
        Ok(OpenOutcome::Opened {
            server: connection.server.clone(),
        })
    }

    /// Opens a new session on the open connection `connection_id`, for a tab, and returns its ID.
    ///
    /// # Errors
    ///
    /// `CONNECTION_NOT_OPEN` if the connection is not open, and the errors of `connect`.
    pub async fn open_tab<F, Fut>(
        &self,
        connection_id: &str,
        connect: F,
    ) -> Result<Result<(String, ServerSummary), HostKeyPrompt>, CommandError>
    where
        F: FnOnce(Option<Arc<Tunnel>>) -> Fut,
        Fut: Future<Output = ConnectResult>,
    {
        let entry = self
            .existing(connection_id)
            .ok_or_else(|| not_open(Target::Metadata(connection_id)))?;
        let mut held = entry.lock().await;
        let connection = held
            .as_mut()
            .ok_or_else(|| not_open(Target::Metadata(connection_id)))?;
        let (session, tunnel) = match connection.connect(connect).await? {
            Ok(new) => new,
            Err(prompt) => return Ok(Err(prompt)),
        };
        let id = format!("tab-{}", self.next_tab.fetch_add(1, Ordering::Relaxed) + 1);
        connection
            .tabs
            .insert(id.clone(), slot(State::Open { session, tunnel }));
        lock(&self.tabs).insert(id.clone(), connection_id.to_owned());
        tracing::info!(
            "opened {} on the connection {connection_id}",
            Target::Tab(&id)
        );
        Ok(Ok((id, connection.server.clone())))
    }

    /// Replaces the lost tab session `id` with a new one. If it is open, nothing happens.
    ///
    /// # Errors
    ///
    /// `SESSION_NOT_OPEN` if there is no such tab session, and the errors of `connect`.
    pub async fn reconnect_tab<F, Fut>(
        &self,
        id: &str,
        connect: F,
    ) -> Result<Result<ServerSummary, HostKeyPrompt>, CommandError>
    where
        F: FnOnce(Option<Arc<Tunnel>>) -> Fut,
        Fut: Future<Output = ConnectResult>,
    {
        let target = Target::Tab(id);
        let connection_id = lock(&self.tabs).get(id).cloned();
        let entry = connection_id
            .and_then(|connection_id| self.existing(&connection_id))
            .ok_or_else(|| not_open(target))?;
        let mut held = entry.lock().await;
        let connection = held.as_mut().ok_or_else(|| not_open(target))?;
        let slot = connection
            .tabs
            .get(id)
            .cloned()
            .ok_or_else(|| not_open(target))?;
        let mut state = slot.lock().await;
        if !matches!(*state, State::Open { .. }) {
            match connection.connect(connect).await? {
                Ok((session, tunnel)) => *state = State::Open { session, tunnel },
                Err(prompt) => return Ok(Err(prompt)),
            }
            tracing::info!("reconnected {target}");
        }
        Ok(Ok(connection.server.clone()))
    }

    /// Closes the tab session `id`, after the command that runs on it. Nothing happens if it is not open.
    pub async fn close_tab(&self, id: &str) {
        let Some(connection_id) = lock(&self.tabs).remove(id) else {
            return;
        };
        let Some(entry) = self.existing(&connection_id) else {
            return;
        };
        let slot = entry
            .lock()
            .await
            .as_mut()
            .and_then(|connection| connection.tabs.remove(id));
        if let Some(slot) = slot {
            close_slot(&slot, Target::Tab(id)).await;
        }
    }

    /// Closes the connection `id`: each of its sessions after the command that runs on it, then its tunnel. Nothing
    /// happens if it is not open.
    pub async fn close(&self, id: &str) {
        let Some(entry) = self.existing(id) else {
            return;
        };
        let connection = entry.lock().await.take();
        if let Some(connection) = connection {
            self.forget_tabs(&connection);
            close_connection(id.to_owned(), connection).await;
        }
    }

    /// Closes every connection, side by side, when the app quits.
    pub async fn close_all(&self) {
        let entries: Vec<(String, Entry)> = lock(&self.connections)
            .iter()
            .map(|(id, entry)| (id.clone(), Arc::clone(entry)))
            .collect();
        lock(&self.tabs).clear();
        let mut closing = JoinSet::new();
        for (id, entry) in entries {
            closing.spawn(async move {
                let connection = entry.lock().await.take();
                if let Some(connection) = connection {
                    close_connection(id, connection).await;
                }
            });
        }
        while let Some(result) = closing.join_next().await {
            if let Err(error) = result {
                tracing::warn!("closing a connection stopped unexpectedly: {error}");
            }
        }
    }

    /// The connection of the open tab session `id`.
    pub fn connection_of(&self, id: &str) -> Option<String> {
        lock(&self.tabs).get(id).cloned()
    }

    fn forget_tabs(&self, connection: &Connection) {
        let mut tabs = lock(&self.tabs);
        for id in connection.tabs.keys() {
            tabs.remove(id);
        }
    }
}

/// Closes a connection's sessions, then its tunnel.
async fn close_connection(id: String, connection: Connection) {
    close_slot(&connection.metadata, Target::Metadata(&id)).await;
    for (tab, slot) in &connection.tabs {
        close_slot(slot, Target::Tab(tab)).await;
    }
    drop(connection.metadata);
    drop(connection.tabs);
    if let Some(tunnel) = connection.tunnel {
        close_tunnel(tunnel).await;
    }
    tracing::info!("closed the connection {id}");
}

/// Closes a session after the command that runs on it, within the close timeout.
async fn close_slot(slot: &Slot, target: Target<'_>) {
    let state = std::mem::replace(&mut *slot.lock().await, State::Closed);
    if let State::Open { session, tunnel } = state {
        match tokio::time::timeout(CLOSE_TIMEOUT, session.close()).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::debug!("closing {target} failed: {error}"),
            Err(_) => tracing::info!(
                "closing {target} took longer than {} seconds",
                CLOSE_TIMEOUT.as_secs()
            ),
        }
        drop(tunnel);
    }
}

/// Closes a tunnel that no session uses any more. A tunnel that a session still holds closes when that session
/// drops it.
async fn close_tunnel(tunnel: Arc<Tunnel>) {
    if let Ok(tunnel) = Arc::try_unwrap(tunnel) {
        tunnel.close().await;
    }
}

#[cfg(test)]
mod tests;
