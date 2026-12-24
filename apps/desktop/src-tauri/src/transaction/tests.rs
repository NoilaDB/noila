use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use noila_core::{
    CancelHandle, DatabaseInfo, DbError, DbSession, ExecOptions, ExecSummary, ObjectInfo,
    ObjectKind, ObjectRef, ResultSink, Scope, ServerError, ServerInfo, TableDescription, TableRef,
    TxMode,
};

use super::{begin, commit, rollback};
use crate::error::CommandError;
use crate::sessions::{ConnectResult, Connected, ServerSummary, Sessions, Target};

/// A server's side of one session's transaction.
#[derive(Default)]
struct Probe {
    open: Mutex<bool>,
    ran: Mutex<Vec<&'static str>>,
    /// The error of the next commit or rollback.
    fail: Mutex<Option<DbError>>,
}

impl Probe {
    fn end(&self, command: &'static str) -> Result<(), DbError> {
        self.ran.lock().unwrap().push(command);
        match self.fail.lock().unwrap().take() {
            Some(error) => Err(error),
            None => {
                *self.open.lock().unwrap() = false;
                Ok(())
            }
        }
    }
}

struct FakeSession(Arc<Probe>);

fn unsupported<T>() -> Result<T, DbError> {
    Err(DbError::NotSupportedYet {
        operation: "this fake",
    })
}

#[async_trait]
impl DbSession for FakeSession {
    async fn server_info(&mut self) -> Result<ServerInfo, DbError> {
        unsupported()
    }

    async fn list_databases(&mut self) -> Result<Vec<DatabaseInfo>, DbError> {
        unsupported()
    }

    async fn list_objects(
        &mut self,
        _scope: &Scope,
        _kind: ObjectKind,
    ) -> Result<Vec<ObjectInfo>, DbError> {
        unsupported()
    }

    async fn describe_table(&mut self, _table: &TableRef) -> Result<TableDescription, DbError> {
        unsupported()
    }

    async fn get_ddl(&mut self, _object: &ObjectRef) -> Result<String, DbError> {
        unsupported()
    }

    async fn execute_stream(
        &mut self,
        _sql: &str,
        _options: ExecOptions,
        _sink: &mut dyn ResultSink,
    ) -> Result<ExecSummary, DbError> {
        unsupported()
    }

    async fn begin(&mut self, mode: TxMode) -> Result<(), DbError> {
        assert_eq!(mode, TxMode::ReadWrite);
        self.0.ran.lock().unwrap().push("BEGIN");
        *self.0.open.lock().unwrap() = true;
        Ok(())
    }

    async fn commit(&mut self) -> Result<(), DbError> {
        self.0.end("COMMIT")
    }

    async fn rollback(&mut self) -> Result<(), DbError> {
        self.0.end("ROLLBACK")
    }

    async fn in_transaction(&mut self) -> Result<bool, DbError> {
        Ok(*self.0.open.lock().unwrap())
    }

    async fn savepoint(&mut self) -> Result<(), DbError> {
        unsupported()
    }

    async fn rollback_to_savepoint(&mut self) -> Result<(), DbError> {
        unsupported()
    }

    fn cancel_handle(&self) -> CancelHandle {
        unreachable!("transactions are not cancelled")
    }

    async fn close(self: Box<Self>) -> Result<(), DbError> {
        self.0.ran.lock().unwrap().push("CLOSE");
        Ok(())
    }
}

fn connected(probe: &Arc<Probe>) -> ConnectResult {
    Ok(Ok(Connected {
        session: Box::new(FakeSession(Arc::clone(probe))),
        tunnel: None,
        server: ServerSummary {
            server: "MySQL".to_owned(),
            version: "8.4.3".to_owned(),
            session_time_zone: "+00:00".to_owned(),
        },
    }))
}

/// The app's sessions with one tab session, whose server side is the probe.
async fn tab() -> (Sessions, String, Arc<Probe>) {
    let sessions = Sessions::default();
    let probe = Arc::new(Probe::default());
    sessions
        .open("c1", |_| async { connected(&probe) })
        .await
        .unwrap();
    let (tab, _) = sessions
        .open_tab("c1", |_| async { connected(&probe) })
        .await
        .unwrap()
        .unwrap();
    (sessions, tab, probe)
}

fn ran(probe: &Probe) -> Vec<&'static str> {
    std::mem::take(&mut *probe.ran.lock().unwrap())
}

fn refused() -> DbError {
    DbError::Server(ServerError {
        code: "1105".to_owned(),
        sql_state: None,
        message: "unknown error".to_owned(),
        position: None,
    })
}

fn lost() -> DbError {
    DbError::ConnectionLost {
        message: "gone".to_owned(),
    }
}

/// The error code of a command on the tab session, or nothing if it still runs commands.
async fn state(sessions: &Sessions, tab: &str) -> Option<&'static str> {
    let result: Result<(), CommandError> = sessions
        .run(Target::Tab(tab), |_| Box::pin(async { Ok(()) }))
        .await;
    result.err().map(|error| error.code)
}

#[tokio::test]
async fn begins_commits_and_rolls_back_on_the_tabs_session() {
    let (sessions, tab, probe) = tab().await;
    begin(&sessions, &tab).await.unwrap();
    // A second Begin does not commit the open transaction.
    begin(&sessions, &tab).await.unwrap();
    commit(&sessions, &tab).await.unwrap();
    begin(&sessions, &tab).await.unwrap();
    rollback(&sessions, &tab).await.unwrap();
    assert_eq!(ran(&probe), ["BEGIN", "COMMIT", "BEGIN", "ROLLBACK"]);
    assert_eq!(state(&sessions, &tab).await, None);
}

#[tokio::test]
async fn says_that_nothing_was_committed_when_the_server_ended_the_transaction() {
    let (sessions, tab, probe) = tab().await;
    begin(&sessions, &tab).await.unwrap();
    *probe.open.lock().unwrap() = false;
    let error = commit(&sessions, &tab).await.unwrap_err();
    assert_eq!(error.code, "TRANSACTION_ENDED");
    assert_eq!(ran(&probe), ["BEGIN"]);
    assert_eq!(state(&sessions, &tab).await, None);
}

#[tokio::test]
async fn closes_the_session_when_the_end_of_the_transaction_is_not_certain() {
    // Whatever the commit's error, whether the changes were saved is not known.
    for error in [refused(), lost()] {
        let (sessions, tab, probe) = tab().await;
        begin(&sessions, &tab).await.unwrap();
        *probe.fail.lock().unwrap() = Some(error);
        let error = commit(&sessions, &tab).await.unwrap_err();
        assert_eq!(error.code, "TRANSACTION_COMMIT_FAILED");
        assert_eq!(ran(&probe), ["BEGIN", "COMMIT", "CLOSE"]);
        assert_eq!(state(&sessions, &tab).await, Some("SESSION_NOT_OPEN"));
    }

    let (sessions, tab, probe) = self::tab().await;
    begin(&sessions, &tab).await.unwrap();
    *probe.fail.lock().unwrap() = Some(refused());
    let error = rollback(&sessions, &tab).await.unwrap_err();
    assert_eq!(error.code, "TRANSACTION_ROLLBACK_FAILED");
    assert_eq!(ran(&probe), ["BEGIN", "ROLLBACK", "CLOSE"]);

    // A lost connection rolls back by itself; the session is lost until the user reconnects it.
    let (sessions, tab, probe) = self::tab().await;
    begin(&sessions, &tab).await.unwrap();
    *probe.fail.lock().unwrap() = Some(lost());
    let error = rollback(&sessions, &tab).await.unwrap_err();
    assert_eq!(error.code, "CONNECTION_LOST");
    assert_eq!(state(&sessions, &tab).await, Some("CONNECTION_LOST"));
}
