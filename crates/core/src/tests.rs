use std::collections::HashSet;
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use crate::{
    CancelHandle, CancelQuery, ConnectionConfig, DEFAULT_CHUNK_ROWS, DEFAULT_ROW_LIMIT,
    DatabaseInfo, Date, DbDriver, DbError, DbSession, DbValue, Endpoint, ExecOptions, ExecSummary,
    ObjectInfo, ObjectKind, ObjectRef, ResultColumn, ResultSink, Scope, Secret, SecretBundle,
    ServerError, ServerFlavor, ServerInfo, ServerVersion, SqlDialect, SqlPosition, StatementStatus,
    TableDescription, TableRef, TlsConfig, TlsMode, TxMode, async_trait,
};

#[test]
fn server_version_reads_the_leading_numbers() {
    let cases = [
        ("8.4.3", ServerVersion::new(8, 4, 3)),
        ("8.0.40-log", ServerVersion::new(8, 0, 40)),
        ("11.4.2-MariaDB-ubu2404", ServerVersion::new(11, 4, 2)),
        ("10.11", ServerVersion::new(10, 11, 0)),
        ("10.11-MariaDB", ServerVersion::new(10, 11, 0)),
        (
            "17.2 (Debian 17.2-1.pgdg120+1)",
            ServerVersion::new(17, 2, 0),
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(ServerVersion::parse_prefix(text), Some(expected), "{text}");
    }
}

#[test]
fn server_version_needs_a_major_and_a_minor_number() {
    for text in [
        "",
        "8",
        "8-log",
        "8.x",
        "v8.4.3",
        "MariaDB 11.4",
        "99999999999.1.0",
    ] {
        assert_eq!(ServerVersion::parse_prefix(text), None, "{text}");
    }
}

#[test]
fn server_versions_compare_number_by_number() {
    let mut versions = [
        ServerVersion::new(10, 11, 6),
        ServerVersion::new(8, 4, 0),
        ServerVersion::new(8, 0, 40),
        ServerVersion::new(10, 2, 0),
        ServerVersion::new(8, 0, 9),
    ];
    versions.sort();
    let texts: Vec<String> = versions.iter().map(ToString::to_string).collect();
    assert_eq!(texts, ["8.0.9", "8.0.40", "8.4.0", "10.2.0", "10.11.6"]);
}

#[test]
fn feature_detection_checks_the_flavor_and_the_version() {
    let mariadb = ServerInfo {
        flavor: ServerFlavor::MariaDb,
        version: ServerVersion::new(10, 11, 6),
        version_text: "10.11.6-MariaDB".to_owned(),
        session_time_zone: "SYSTEM".to_owned(),
    };
    assert!(mariadb.is_at_least(ServerFlavor::MariaDb, ServerVersion::new(10, 11, 6)));
    assert!(mariadb.is_at_least(ServerFlavor::MariaDb, ServerVersion::new(10, 2, 0)));
    assert!(!mariadb.is_at_least(ServerFlavor::MariaDb, ServerVersion::new(11, 0, 0)));
    // A higher version number of another product says nothing about a feature.
    assert!(!mariadb.is_at_least(ServerFlavor::MySql, ServerVersion::new(8, 0, 0)));
    assert_eq!(
        format!("{} {}", mariadb.flavor, mariadb.version),
        "MariaDB 10.11.6"
    );
}

fn server_error() -> ServerError {
    ServerError {
        code: "1064".to_owned(),
        sql_state: Some("42000".to_owned()),
        message: "You have an error in your SQL syntax".to_owned(),
        position: Some(SqlPosition::Line(3)),
    }
}

/// One error of every kind. The match without a wildcard stops compiling when a kind is added, so that it
/// is added here too.
fn every_error() -> Vec<DbError> {
    let errors = vec![
        DbError::InvalidConfig {
            message: "a client certificate needs its private key".to_owned(),
        },
        DbError::Unreachable {
            message: "connection refused".to_owned(),
        },
        DbError::Tls {
            message: "certificate expired".to_owned(),
        },
        DbError::Authentication(ServerError {
            code: "1045".to_owned(),
            sql_state: Some("28000".to_owned()),
            message: "Access denied for user 'app'@'10.0.0.5' (using password: YES)".to_owned(),
            position: None,
        }),
        DbError::Server(server_error()),
        DbError::Cancelled,
        DbError::Timeout {
            after: Duration::from_secs(30),
        },
        DbError::ConnectionLost {
            message: "connection reset".to_owned(),
        },
        DbError::Unsupported {
            feature: "statement timeouts".to_owned(),
            server: "MariaDB 10.0.38".to_owned(),
        },
        DbError::NotSupportedYet {
            operation: "transactions",
        },
        DbError::ObjectNotFound {
            object: "table `shop`.`orders`".to_owned(),
        },
        DbError::DefinitionHidden {
            object: "procedure `shop`.`refund`".to_owned(),
        },
        DbError::SessionClosed,
        DbError::ResultDelivery {
            message: "the tab was closed".to_owned(),
        },
        DbError::Driver {
            message: "unknown column type 250".to_owned(),
        },
    ];
    for error in &errors {
        match error {
            DbError::InvalidConfig { .. }
            | DbError::Unreachable { .. }
            | DbError::Tls { .. }
            | DbError::Authentication(_)
            | DbError::Server(_)
            | DbError::Cancelled
            | DbError::Timeout { .. }
            | DbError::ConnectionLost { .. }
            | DbError::Unsupported { .. }
            | DbError::NotSupportedYet { .. }
            | DbError::ObjectNotFound { .. }
            | DbError::DefinitionHidden { .. }
            | DbError::SessionClosed
            | DbError::ResultDelivery { .. }
            | DbError::Driver { .. } => {}
        }
    }
    errors
}

#[test]
fn error_codes_are_distinct_and_in_screaming_snake_case() {
    let errors = every_error();
    let codes: HashSet<&str> = errors.iter().map(DbError::code).collect();
    assert_eq!(
        codes.len(),
        errors.len(),
        "two kinds share a code: {codes:?}"
    );
    for code in codes {
        assert!(code.starts_with("DB_"), "{code}");
        assert!(
            code.chars().all(|c| c.is_ascii_uppercase() || c == '_'),
            "{code}"
        );
    }
}

#[test]
fn only_a_lost_connection_or_a_closed_session_ends_the_session() {
    let ending: Vec<&str> = every_error()
        .iter()
        .filter(|error| error.ends_session())
        .map(DbError::code)
        .collect();
    assert_eq!(ending, ["DB_CONNECTION_LOST", "DB_SESSION_CLOSED"]);
}

#[test]
fn server_errors_keep_the_servers_code_message_and_position() {
    let error = DbError::Server(server_error());
    assert_eq!(error.to_string(), "You have an error in your SQL syntax");
    let server = error.server_error().map(|e| (e.code.as_str(), e.position));
    assert_eq!(server, Some(("1064", Some(SqlPosition::Line(3)))));

    let with_server_error: Vec<&str> = every_error()
        .iter()
        .filter(|error| error.server_error().is_some())
        .map(DbError::code)
        .collect();
    assert_eq!(
        with_server_error,
        ["DB_AUTHENTICATION_FAILED", "DB_SERVER_ERROR"]
    );
}

#[test]
fn secrets_are_redacted_in_debug_output() {
    let bundle = SecretBundle {
        password: Some(Secret::new("hunter2-password")),
        client_key_pem: Some(Secret::new("-----BEGIN PRIVATE KEY-----")),
    };
    let debug = format!("{bundle:?}");
    assert!(!debug.contains("hunter2"), "{debug}");
    assert!(!debug.contains("PRIVATE KEY"), "{debug}");
    assert!(debug.contains("Secret(<redacted>)"), "{debug}");
    assert_eq!(
        bundle.password.as_ref().map(Secret::expose),
        Some("hunter2-password")
    );
}

#[test]
fn execution_defaults_to_1000_rows_in_chunks_of_1000() {
    let options = ExecOptions::default();
    assert_eq!(options.row_limit, Some(1_000));
    assert_eq!(options.row_limit, Some(DEFAULT_ROW_LIMIT));
    assert_eq!(options.chunk_rows, DEFAULT_CHUNK_ROWS);
    assert_eq!(options.chunk_rows, 1_000);
    assert_eq!(options.timeout, None);
}

#[test]
fn the_zero_date_is_recognized() {
    let zero = Date {
        year: 0,
        month: 0,
        day: 0,
    };
    let partly_zero = Date {
        year: 2024,
        month: 0,
        day: 0,
    };
    assert!(zero.is_zero());
    assert!(!partly_zero.is_zero());
}

// A test double for the traits: an in-memory "server" with one result of `ROWS` rows. It proves that the
// traits work as trait objects across tasks, which an `async fn` in a trait does not (ADR-0017).

const ROWS: i64 = 5;

/// Polls `future` once. The test doubles never wait, so a pending future is a bug in the test.
fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("a test double waited"),
    }
}

struct FakeDialect;

impl SqlDialect for FakeDialect {
    fn quote_identifier(&self, name: &str) -> String {
        format!("`{}`", name.replace('`', "``"))
    }
}

struct FakeDriver;

#[async_trait]
impl DbDriver for FakeDriver {
    fn dialect(&self) -> &dyn SqlDialect {
        &FakeDialect
    }

    async fn connect(
        &self,
        config: &ConnectionConfig,
        secrets: &SecretBundle,
    ) -> Result<Box<dyn DbSession>, DbError> {
        if secrets.password.as_ref().map(Secret::expose) != Some("right") {
            return Err(DbError::Authentication(ServerError {
                code: "1045".to_owned(),
                sql_state: Some("28000".to_owned()),
                message: format!("Access denied for user '{}'", config.user),
                position: None,
            }));
        }
        Ok(Box::new(FakeSession {
            cancelled: Arc::new(AtomicBool::new(false)),
        }))
    }
}

struct FakeSession {
    cancelled: Arc<AtomicBool>,
}

struct FakeCanceller(Arc<AtomicBool>);

#[async_trait]
impl CancelQuery for FakeCanceller {
    async fn cancel(&self) -> Result<(), DbError> {
        self.0.store(true, Ordering::SeqCst);
        Ok(())
    }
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
        Ok(vec![DatabaseInfo {
            name: "noila_fixture".to_owned(),
            system: false,
        }])
    }

    async fn list_objects(
        &mut self,
        _scope: &Scope,
        _kind: ObjectKind,
    ) -> Result<Vec<ObjectInfo>, DbError> {
        Err(DbError::NotSupportedYet {
            operation: "listing objects",
        })
    }

    async fn describe_table(&mut self, _table: &TableRef) -> Result<TableDescription, DbError> {
        Err(DbError::NotSupportedYet {
            operation: "describing tables",
        })
    }

    async fn get_ddl(&mut self, _object: &ObjectRef) -> Result<String, DbError> {
        Err(DbError::NotSupportedYet {
            operation: "showing DDL",
        })
    }

    async fn execute_stream(
        &mut self,
        _sql: &str,
        options: ExecOptions,
        sink: &mut dyn ResultSink,
    ) -> Result<ExecSummary, DbError> {
        if self.cancelled.swap(false, Ordering::SeqCst) {
            return Err(DbError::Cancelled);
        }
        sink.begin_result(&[ResultColumn {
            name: "n".to_owned(),
            type_name: "BIGINT".to_owned(),
        }])
        .await?;
        let limit = options
            .row_limit
            .map_or(ROWS, |limit| ROWS.min(limit.try_into().unwrap_or(ROWS)));
        let rows: Vec<Vec<DbValue>> = (1..=limit).map(|n| vec![DbValue::Int(n)]).collect();
        for chunk in rows.chunks(options.chunk_rows.try_into().unwrap_or(usize::MAX)) {
            sink.rows(chunk.to_vec()).await?;
        }
        sink.end_statement(&StatementStatus {
            rows: limit.try_into().unwrap_or(0),
            truncated: limit < ROWS,
            ..StatementStatus::default()
        })
        .await?;
        Ok(ExecSummary {
            statements: 1,
            elapsed: Duration::ZERO,
        })
    }

    async fn begin(&mut self, _mode: TxMode) -> Result<(), DbError> {
        Err(DbError::NotSupportedYet {
            operation: "transactions",
        })
    }

    async fn commit(&mut self) -> Result<(), DbError> {
        Err(DbError::NotSupportedYet {
            operation: "transactions",
        })
    }

    async fn rollback(&mut self) -> Result<(), DbError> {
        Err(DbError::NotSupportedYet {
            operation: "transactions",
        })
    }

    fn cancel_handle(&self) -> CancelHandle {
        CancelHandle::new(FakeCanceller(Arc::clone(&self.cancelled)))
    }

    async fn close(self: Box<Self>) -> Result<(), DbError> {
        Ok(())
    }
}

#[derive(Default)]
struct CollectingSink {
    events: Vec<String>,
}

#[async_trait]
impl ResultSink for CollectingSink {
    async fn begin_result(&mut self, columns: &[ResultColumn]) -> Result<(), DbError> {
        let names: Vec<&str> = columns.iter().map(|c| c.name.as_str()).collect();
        self.events.push(format!("columns {names:?}"));
        Ok(())
    }

    async fn rows(&mut self, rows: Vec<Vec<DbValue>>) -> Result<(), DbError> {
        self.events.push(format!("rows {}", rows.len()));
        Ok(())
    }

    async fn end_statement(&mut self, status: &StatementStatus) -> Result<(), DbError> {
        self.events.push(format!(
            "end rows={} truncated={}",
            status.rows, status.truncated
        ));
        Ok(())
    }
}

fn assert_send<T: Send>(_: &T) {}

fn assert_send_sync<T: Send + Sync + ?Sized>() {}

fn config() -> ConnectionConfig {
    ConnectionConfig {
        dial: Endpoint {
            host: "127.0.0.1".to_owned(),
            port: 49_152,
        },
        server_host: "db.example.test".to_owned(),
        user: "app".to_owned(),
        database: None,
        tls: TlsConfig {
            mode: TlsMode::VerifyIdentity,
            ca_file: None,
            client_cert_file: None,
        },
        connect_timeout: Duration::from_secs(10),
    }
}

#[test]
fn the_traits_work_as_trait_objects_across_tasks() {
    assert_send_sync::<dyn DbDriver>();
    assert_send_sync::<CancelHandle>();
    assert_send::<Box<dyn DbSession>>(
        &(Box::new(FakeSession {
            cancelled: Arc::new(AtomicBool::new(false)),
        }) as Box<dyn DbSession>),
    );

    let driver: Arc<dyn DbDriver> = Arc::new(FakeDriver);
    assert_eq!(driver.dialect().quote_identifier("a`b"), "`a``b`");

    let config = config();
    let wrong = SecretBundle {
        password: Some(Secret::new("wrong")),
        client_key_pem: None,
    };
    let refused = block_on(driver.connect(&config, &wrong)).err();
    assert_eq!(
        refused.as_ref().map(DbError::code),
        Some("DB_AUTHENTICATION_FAILED")
    );

    let right = SecretBundle {
        password: Some(Secret::new("right")),
        client_key_pem: None,
    };
    let connect = driver.connect(&config, &right);
    assert_send(&connect);
    let mut session = block_on(connect).unwrap();
    assert_eq!(
        block_on(session.server_info()).unwrap().version,
        ServerVersion::new(8, 4, 3)
    );

    let mut sink = CollectingSink::default();
    let options = ExecOptions {
        row_limit: Some(4),
        chunk_rows: 3,
        timeout: None,
    };
    let execute = session.execute_stream("SELECT n FROM numbers", options, &mut sink);
    assert_send(&execute);
    let summary = block_on(execute).unwrap();
    assert_eq!(summary.statements, 1);
    assert_eq!(
        sink.events,
        [
            "columns [\"n\"]",
            "rows 3",
            "rows 1",
            "end rows=4 truncated=true"
        ]
    );

    // The handle is taken before the statement and used from elsewhere while the session is busy.
    let handle = session.cancel_handle();
    let from_another_task = handle.clone();
    block_on(from_another_task.cancel()).unwrap();
    let cancelled = block_on(session.execute_stream(
        "SELECT SLEEP(60)",
        ExecOptions::default(),
        &mut CollectingSink::default(),
    ));
    assert_eq!(cancelled, Err(DbError::Cancelled));

    assert_eq!(
        block_on(session.begin(TxMode::ReadWrite)).map_err(|e| e.code()),
        Err("DB_NOT_SUPPORTED_YET")
    );
    block_on(session.close()).unwrap();
}
