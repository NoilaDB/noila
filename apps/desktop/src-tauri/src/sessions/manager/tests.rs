use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use noila_core::{
    CancelHandle, CancelQuery, DatabaseInfo, DbError, DbSession, ExecOptions, ExecSummary,
    ObjectInfo, ObjectKind, ObjectRef, ResultSink, Scope, ServerError, ServerFlavor, ServerInfo,
    ServerVersion, TableDescription, TableRef, TxMode,
};

use super::{COMMAND_TIMEOUT, ConnectResult, Connected, Sessions, Target};
use crate::error::CommandError;
use crate::sessions::{OpenOutcome, ServerSummary};
use crate::tunnel::HostKeyPrompt;

/// What a fake session's next `list_databases` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    /// Lists one database, named after the session.
    Databases,
    /// Fails with a server error, which does not end the session.
    ServerError,
    /// Fails because the connection was lost.
    Lost,
    /// Never answers, like a server behind a network that dropped the connection silently.
    Hang,
}

/// What a test sees of one fake session.
struct Probe {
    name: &'static str,
    next: Mutex<Answer>,
    calls: AtomicUsize,
    closed: AtomicBool,
    close_hangs: AtomicBool,
}

impl Probe {
    fn new(name: &'static str) -> Arc<Self> {
        Arc::new(Self {
            name,
            next: Mutex::new(Answer::Databases),
            calls: AtomicUsize::new(0),
            closed: AtomicBool::new(false),
            close_hangs: AtomicBool::new(false),
        })
    }

    fn answer(&self, answer: Answer) {
        *self.next.lock().unwrap() = answer;
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    fn closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }
}

struct FakeSession(Arc<Probe>);

struct NoCancel;

#[async_trait]
impl CancelQuery for NoCancel {
    async fn cancel(&self) -> Result<(), DbError> {
        unsupported()
    }
}

fn unsupported<T>() -> Result<T, DbError> {
    Err(DbError::NotSupportedYet {
        operation: "this fake",
    })
}

#[async_trait]
impl DbSession for FakeSession {
    async fn server_info(&mut self) -> Result<ServerInfo, DbError> {
        Ok(ServerInfo {
            flavor: ServerFlavor::MySql,
            version: ServerVersion::new(8, 4, 3),
            version_text: "8.4.3".to_owned(),
            session_time_zone: "+00:00".to_owned(),
        })
    }

    async fn list_databases(&mut self) -> Result<Vec<DatabaseInfo>, DbError> {
        self.0.calls.fetch_add(1, Ordering::SeqCst);
        let answer = *self.0.next.lock().unwrap();
        match answer {
            Answer::Databases => Ok(vec![DatabaseInfo {
                name: self.0.name.to_owned(),
                system: false,
            }]),
            Answer::ServerError => Err(DbError::Server(ServerError {
                code: "1142".to_owned(),
                sql_state: Some("42000".to_owned()),
                message: "SELECT command denied".to_owned(),
                position: None,
            })),
            Answer::Lost => Err(DbError::ConnectionLost {
                message: "the server closed the connection".to_owned(),
            }),
            Answer::Hang => std::future::pending().await,
        }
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

    async fn begin(&mut self, _mode: TxMode) -> Result<(), DbError> {
        unsupported()
    }

    async fn commit(&mut self) -> Result<(), DbError> {
        unsupported()
    }

    async fn rollback(&mut self) -> Result<(), DbError> {
        unsupported()
    }

    async fn in_transaction(&mut self) -> Result<bool, DbError> {
        unsupported()
    }

    async fn savepoint(&mut self) -> Result<(), DbError> {
        unsupported()
    }

    async fn rollback_to_savepoint(&mut self) -> Result<(), DbError> {
        unsupported()
    }

    fn cancel_handle(&self) -> CancelHandle {
        CancelHandle::new(NoCancel)
    }

    async fn close(self: Box<Self>) -> Result<(), DbError> {
        if self.0.close_hangs.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        self.0.closed.store(true, Ordering::SeqCst);
        Ok(())
    }
}

fn server() -> ServerSummary {
    ServerSummary {
        server: "MySQL".to_owned(),
        version: "8.4.3".to_owned(),
        session_time_zone: "SYSTEM".to_owned(),
    }
}

fn opened() -> OpenOutcome {
    OpenOutcome::Opened { server: server() }
}

/// A `connect` result with a new session for `probe`.
fn connected(probe: &Arc<Probe>) -> ConnectResult {
    Ok(Ok(Connected {
        session: Box::new(FakeSession(Arc::clone(probe))),
        tunnel: None,
        server: server(),
    }))
}

fn prompt() -> HostKeyPrompt {
    HostKeyPrompt {
        token: "token".to_owned(),
        server: "ssh.example.test:22".to_owned(),
        key_type: "ssh-ed25519".to_owned(),
        fingerprint: "SHA256:abc".to_owned(),
        known_types: Vec::new(),
    }
}

/// Opens the connection `id` with a session for `probe`.
async fn open(sessions: &Sessions, id: &str, probe: &Arc<Probe>) {
    let outcome = sessions
        .open(id, |_| async { connected(probe) })
        .await
        .unwrap();
    assert_eq!(outcome, opened());
}

/// Opens a tab session for `probe` on the connection `id`, and returns its ID.
async fn open_tab(sessions: &Sessions, id: &str, probe: &Arc<Probe>) -> String {
    let (tab, summary) = sessions
        .open_tab(id, |_| async { connected(probe) })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(summary, server());
    tab
}

/// The names that `list_databases` returns on `target`'s session.
async fn databases(sessions: &Sessions, target: Target<'_>) -> Result<Vec<String>, CommandError> {
    let databases = sessions
        .run(target, |session| session.list_databases())
        .await?;
    Ok(databases
        .into_iter()
        .map(|database| database.name)
        .collect())
}

fn code(result: Result<Vec<String>, CommandError>) -> &'static str {
    result.unwrap_err().code
}

#[tokio::test]
async fn a_connection_that_was_never_opened_is_not_open() {
    let sessions = Sessions::default();
    assert_eq!(
        code(databases(&sessions, Target::Metadata("c1")).await),
        "CONNECTION_NOT_OPEN"
    );
    assert_eq!(
        code(databases(&sessions, Target::Tab("tab-1")).await),
        "SESSION_NOT_OPEN"
    );
    sessions.close("c1").await;
    sessions.close_tab("tab-1").await;
}

#[tokio::test]
async fn opening_connects_once_and_later_opens_return_the_same_server() {
    let sessions = Sessions::default();
    let probe = Probe::new("first");
    let connects = AtomicUsize::new(0);
    for _ in 0..2 {
        let outcome = sessions
            .open("c1", |through| {
                assert!(through.is_none(), "a new connection opens its own tunnel");
                connects.fetch_add(1, Ordering::SeqCst);
                async { connected(&probe) }
            })
            .await
            .unwrap();
        assert_eq!(outcome, opened());
    }
    assert_eq!(connects.load(Ordering::SeqCst), 1);
    assert_eq!(
        databases(&sessions, Target::Metadata("c1")).await.unwrap(),
        ["first"]
    );
}

#[tokio::test]
async fn an_unknown_host_key_or_a_failure_leaves_the_connection_closed() {
    let sessions = Sessions::default();
    let outcome = sessions
        .open("c1", |_| async { Ok(Err(prompt())) })
        .await
        .unwrap();
    assert_eq!(outcome, OpenOutcome::UnknownHostKey { prompt: prompt() });
    assert_eq!(
        code(databases(&sessions, Target::Metadata("c1")).await),
        "CONNECTION_NOT_OPEN"
    );

    let error = sessions
        .open("c1", |_| async {
            Err(CommandError::new("DB_UNREACHABLE", "unreachable"))
        })
        .await
        .unwrap_err();
    assert_eq!(error.code, "DB_UNREACHABLE");
    assert_eq!(
        code(databases(&sessions, Target::Metadata("c1")).await),
        "CONNECTION_NOT_OPEN"
    );

    open(&sessions, "c1", &Probe::new("first")).await;
    assert!(databases(&sessions, Target::Metadata("c1")).await.is_ok());
}

#[tokio::test]
async fn a_second_open_waits_for_the_first_and_does_not_connect_again() {
    let sessions = Sessions::default();
    let probe = Probe::new("first");
    let connects = AtomicUsize::new(0);
    let open = || {
        sessions.open("c1", |_| async {
            connects.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(20)).await;
            connected(&probe)
        })
    };
    let (first, second) = tokio::join!(open(), open());
    assert_eq!(first.unwrap(), opened());
    assert_eq!(second.unwrap(), opened());
    assert_eq!(connects.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn an_error_that_does_not_end_the_session_keeps_it_open() {
    let sessions = Sessions::default();
    let probe = Probe::new("first");
    open(&sessions, "c1", &probe).await;
    probe.answer(Answer::ServerError);
    let error = databases(&sessions, Target::Metadata("c1"))
        .await
        .unwrap_err();
    assert_eq!(error.code, "DB_SERVER_ERROR");
    assert_eq!(error.server_code.as_deref(), Some("1142"));

    probe.answer(Answer::Databases);
    assert_eq!(
        databases(&sessions, Target::Metadata("c1")).await.unwrap(),
        ["first"]
    );
}

#[tokio::test]
async fn a_lost_connection_marks_the_session_lost_and_nothing_runs_on_it_again() {
    let sessions = Sessions::default();
    let probe = Probe::new("first");
    open(&sessions, "c1", &probe).await;
    probe.answer(Answer::Lost);
    let error = databases(&sessions, Target::Metadata("c1"))
        .await
        .unwrap_err();
    assert_eq!(error.code, "CONNECTION_LOST");
    assert_eq!(
        error.message,
        "the connection to the server was lost: the server closed the connection"
    );
    assert_eq!(probe.calls(), 1);

    // Later commands fail the same way, without reaching the driver: nothing is run again (MASTER.md §7.2).
    probe.answer(Answer::Databases);
    for _ in 0..3 {
        assert_eq!(
            databases(&sessions, Target::Metadata("c1"))
                .await
                .unwrap_err(),
            error
        );
    }
    assert_eq!(probe.calls(), 1);
    // A lost session is not closed: opening the connection again keeps it, so that the tree learns of the loss.
    assert_eq!(
        sessions
            .open("c1", |_| async { panic!("the connection is still open") })
            .await
            .unwrap(),
        opened()
    );
}

#[tokio::test(start_paused = true)]
async fn a_command_that_gets_no_answer_in_time_loses_the_session() {
    let sessions = Sessions::default();
    let probe = Probe::new("first");
    open(&sessions, "c1", &probe).await;
    probe.answer(Answer::Hang);
    let started = tokio::time::Instant::now();
    let error = databases(&sessions, Target::Metadata("c1"))
        .await
        .unwrap_err();
    assert_eq!(started.elapsed(), COMMAND_TIMEOUT);
    assert_eq!(error.code, "CONNECTION_LOST");
    assert_eq!(
        error.message,
        "The server did not answer within 60 seconds."
    );
    probe.answer(Answer::Databases);
    assert_eq!(
        code(databases(&sessions, Target::Metadata("c1")).await),
        "CONNECTION_LOST"
    );
    assert_eq!(probe.calls(), 1);
}

#[tokio::test]
async fn reconnecting_replaces_a_lost_session_and_leaves_an_open_one() {
    let sessions = Sessions::default();
    let first = Probe::new("first");
    open(&sessions, "c1", &first).await;

    // An open session stays: reconnecting it does not connect.
    let outcome = sessions
        .reconnect("c1", |_| async { panic!("the session is open") })
        .await
        .unwrap();
    assert_eq!(outcome, opened());

    first.answer(Answer::Lost);
    assert_eq!(
        code(databases(&sessions, Target::Metadata("c1")).await),
        "CONNECTION_LOST"
    );
    let second = Probe::new("second");
    let outcome = sessions
        .reconnect("c1", |through| {
            assert!(through.is_none(), "the connection has no tunnel");
            async { connected(&second) }
        })
        .await
        .unwrap();
    assert_eq!(outcome, opened());
    assert_eq!(
        databases(&sessions, Target::Metadata("c1")).await.unwrap(),
        ["second"]
    );
    assert_eq!(first.calls(), 1, "the failed command did not run again");
}

#[tokio::test]
async fn a_failed_reconnect_keeps_the_session_lost() {
    let sessions = Sessions::default();
    let first = Probe::new("first");
    open(&sessions, "c1", &first).await;
    first.answer(Answer::Lost);
    assert!(databases(&sessions, Target::Metadata("c1")).await.is_err());

    let error = sessions
        .reconnect("c1", |_| async {
            Err(CommandError::new("DB_UNREACHABLE", "unreachable"))
        })
        .await
        .unwrap_err();
    assert_eq!(error.code, "DB_UNREACHABLE");
    let outcome = sessions
        .reconnect("c1", |_| async { Ok(Err(prompt())) })
        .await
        .unwrap();
    assert_eq!(outcome, OpenOutcome::UnknownHostKey { prompt: prompt() });
    assert_eq!(
        code(databases(&sessions, Target::Metadata("c1")).await),
        "CONNECTION_LOST"
    );
}

#[tokio::test]
async fn reconnecting_a_connection_that_is_not_open_opens_it() {
    let sessions = Sessions::default();
    let probe = Probe::new("first");
    let outcome = sessions
        .reconnect("c1", |_| async { connected(&probe) })
        .await
        .unwrap();
    assert_eq!(outcome, opened());
    assert_eq!(
        databases(&sessions, Target::Metadata("c1")).await.unwrap(),
        ["first"]
    );
}

#[tokio::test]
async fn tab_sessions_need_an_open_connection_and_are_lost_and_reconnected_on_their_own() {
    let sessions = Sessions::default();
    let error = sessions
        .open_tab("c1", |_| async { panic!("the connection is not open") })
        .await
        .unwrap_err();
    assert_eq!(error.code, "CONNECTION_NOT_OPEN");

    let metadata = Probe::new("metadata");
    open(&sessions, "c1", &metadata).await;
    let first = Probe::new("first tab");
    let second = Probe::new("second tab");
    let first_tab = open_tab(&sessions, "c1", &first).await;
    let second_tab = open_tab(&sessions, "c1", &second).await;
    assert_ne!(first_tab, second_tab);
    assert_eq!(sessions.connection_of(&first_tab).as_deref(), Some("c1"));
    assert_eq!(
        databases(&sessions, Target::Tab(&first_tab)).await.unwrap(),
        ["first tab"]
    );

    // A lost tab session leaves the connection's other sessions open.
    first.answer(Answer::Lost);
    assert_eq!(
        code(databases(&sessions, Target::Tab(&first_tab)).await),
        "CONNECTION_LOST"
    );
    assert_eq!(
        databases(&sessions, Target::Tab(&second_tab))
            .await
            .unwrap(),
        ["second tab"]
    );
    assert_eq!(
        databases(&sessions, Target::Metadata("c1")).await.unwrap(),
        ["metadata"]
    );

    let replacement = Probe::new("first tab again");
    let summary = sessions
        .reconnect_tab(&first_tab, |_| async { connected(&replacement) })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(summary, server());
    assert_eq!(
        databases(&sessions, Target::Tab(&first_tab)).await.unwrap(),
        ["first tab again"]
    );

    sessions.close_tab(&first_tab).await;
    assert!(replacement.closed());
    assert!(!second.closed());
    assert_eq!(
        code(databases(&sessions, Target::Tab(&first_tab)).await),
        "SESSION_NOT_OPEN"
    );
    assert_eq!(sessions.connection_of(&first_tab), None);
    let error = sessions
        .reconnect_tab(&first_tab, |_| async { panic!("the session is closed") })
        .await
        .unwrap_err();
    assert_eq!(error.code, "SESSION_NOT_OPEN");
}

#[tokio::test]
async fn closing_a_connection_closes_its_sessions_and_the_next_open_connects_again() {
    let sessions = Sessions::default();
    let metadata = Probe::new("metadata");
    open(&sessions, "c1", &metadata).await;
    let tab_probe = Probe::new("tab");
    let tab = open_tab(&sessions, "c1", &tab_probe).await;
    let other = Probe::new("other");
    open(&sessions, "c2", &other).await;

    sessions.close("c1").await;
    assert!(metadata.closed());
    assert!(tab_probe.closed());
    assert!(!other.closed(), "other connections stay open");
    assert_eq!(
        code(databases(&sessions, Target::Metadata("c1")).await),
        "CONNECTION_NOT_OPEN"
    );
    assert_eq!(
        code(databases(&sessions, Target::Tab(&tab)).await),
        "SESSION_NOT_OPEN"
    );

    let again = Probe::new("again");
    open(&sessions, "c1", &again).await;
    assert_eq!(
        databases(&sessions, Target::Metadata("c1")).await.unwrap(),
        ["again"]
    );
}

#[tokio::test]
async fn closing_a_connection_with_a_lost_session_closes_the_rest() {
    let sessions = Sessions::default();
    let metadata = Probe::new("metadata");
    open(&sessions, "c1", &metadata).await;
    let tab_probe = Probe::new("tab");
    let _tab = open_tab(&sessions, "c1", &tab_probe).await;
    metadata.answer(Answer::Lost);
    assert!(databases(&sessions, Target::Metadata("c1")).await.is_err());

    sessions.close("c1").await;
    assert!(
        !metadata.closed(),
        "a lost session was dropped, not closed again"
    );
    assert!(tab_probe.closed());
}

#[tokio::test]
async fn closing_waits_for_the_command_that_runs_on_the_session() {
    let sessions = Arc::new(Sessions::default());
    let probe = Probe::new("first");
    open(&sessions, "c1", &probe).await;
    probe.answer(Answer::Hang);
    let running = tokio::spawn({
        let sessions = Arc::clone(&sessions);
        async move { databases(&sessions, Target::Metadata("c1")).await }
    });
    tokio::time::sleep(Duration::from_millis(20)).await;
    let waited = tokio::time::timeout(Duration::from_millis(50), sessions.close("c1")).await;
    assert!(waited.is_err(), "closing waits for the running command");
    assert!(!probe.closed());
    running.abort();
    let _ = running.await;
    sessions.close("c1").await;
    assert!(
        !probe.closed(),
        "the interrupted session is dropped, not closed"
    );
}

#[tokio::test]
async fn quitting_closes_every_session_of_every_connection() {
    let sessions = Sessions::default();
    let mut probes = Vec::new();
    for id in ["c1", "c2", "c3"] {
        let metadata = Probe::new("metadata");
        open(&sessions, id, &metadata).await;
        let tab = Probe::new("tab");
        open_tab(&sessions, id, &tab).await;
        probes.extend([metadata, tab]);
    }
    let lost = Probe::new("lost");
    open(&sessions, "c4", &lost).await;
    lost.answer(Answer::Lost);
    assert!(databases(&sessions, Target::Metadata("c4")).await.is_err());

    sessions.close_all().await;
    assert!(probes.iter().all(|probe| probe.closed()));
    for id in ["c1", "c2", "c3", "c4"] {
        assert_eq!(
            code(databases(&sessions, Target::Metadata(id)).await),
            "CONNECTION_NOT_OPEN"
        );
    }
    assert!(sessions.tabs.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn quitting_does_not_wait_long_for_a_session_that_does_not_close() {
    let sessions = Sessions::default();
    let stuck = Probe::new("stuck");
    stuck.close_hangs.store(true, Ordering::SeqCst);
    open(&sessions, "c1", &stuck).await;
    let fine = Probe::new("fine");
    open(&sessions, "c2", &fine).await;

    let started = tokio::time::Instant::now();
    sessions.close_all().await;
    assert!(started.elapsed() <= Duration::from_secs(2));
    assert!(fine.closed());
    assert!(!stuck.closed());
}
