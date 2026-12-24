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

    fn quote_string(&self, value: &str) -> String {
        format!("'{}'", value.replace('\'', "''"))
    }

    fn quote_bytes(&self, bytes: &[u8]) -> String {
        let digits: String = bytes.iter().map(|byte| format!("{byte:02X}")).collect();
        format!("X'{digits}'")
    }

    fn quote_bits(&self, bits: &str) -> String {
        format!("B'{bits}'")
    }

    fn quote_geometry(&self, srid: u32, wkb: &[u8]) -> String {
        format!("geometry({srid}, {})", self.quote_bytes(wkb))
    }

    fn pagination(&self, limit: u64, offset: u64) -> String {
        format!("LIMIT {limit} OFFSET {offset}")
    }

    fn check_condition(&self, condition: &str) -> Result<(), crate::ConditionError> {
        match condition.find(';') {
            Some(at) => Err(crate::ConditionError {
                problem: crate::ConditionProblem::Semicolon,
                offset: condition[..at].chars().count(),
            }),
            None => Ok(()),
        }
    }

    fn not_distinct(&self, left: &str, right: &str) -> String {
        format!("{left} <=> {right}")
    }

    fn compares_exactly(&self, data_type: &str) -> bool {
        !matches!(data_type, "float" | "json")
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
            fraction_digits: None,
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

    async fn in_transaction(&mut self) -> Result<bool, DbError> {
        Err(DbError::NotSupportedYet {
            operation: "transactions",
        })
    }

    async fn savepoint(&mut self) -> Result<(), DbError> {
        Err(DbError::NotSupportedYet {
            operation: "transactions",
        })
    }

    async fn rollback_to_savepoint(&mut self) -> Result<(), DbError> {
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

mod browse {
    use crate::{
        Browse, BrowseError, ColumnDescription, ConditionError, ConditionProblem, Filter,
        FilterOperator, FilterValue, IndexDescription, IndexPart, SortDirection, SortKey,
        TableDescription, TableRef,
    };

    use super::FakeDialect;

    fn table() -> TableRef {
        TableRef {
            database: "shop".to_owned(),
            name: "or`ders".to_owned(),
        }
    }

    fn browse() -> Browse {
        Browse {
            filters: Vec::new(),
            match_any: false,
            condition: None,
            order: Vec::new(),
            limit: 1_001,
            offset: 0,
        }
    }

    fn filter(column: &str, operator: FilterOperator, value: Option<FilterValue>) -> Filter {
        Filter {
            column: column.to_owned(),
            operator,
            value,
        }
    }

    fn text(value: &str) -> Option<FilterValue> {
        Some(FilterValue::Text(value.to_owned()))
    }

    fn number(value: &str) -> Option<FilterValue> {
        Some(FilterValue::Number(value.to_owned()))
    }

    fn hex(value: &str) -> Option<FilterValue> {
        Some(FilterValue::Hex(value.to_owned()))
    }

    fn sql(browse: Browse, row_key: &[&str]) -> Result<String, BrowseError> {
        let key: Vec<String> = row_key.iter().map(|&column| column.to_owned()).collect();
        browse
            .check(&FakeDialect)
            .map(|checked| checked.sql(&FakeDialect, &table(), &key))
    }

    #[test]
    fn a_browse_without_filters_or_sort_is_one_page_of_the_table() {
        assert_eq!(
            sql(browse(), &[]).as_deref(),
            Ok("SELECT * FROM `shop`.`or``ders` LIMIT 1001 OFFSET 0")
        );
        let page = Browse {
            limit: 101,
            offset: 300,
            ..browse()
        };
        assert_eq!(
            sql(page, &[]).as_deref(),
            Ok("SELECT * FROM `shop`.`or``ders` LIMIT 101 OFFSET 300")
        );
    }

    #[test]
    fn each_operator_becomes_its_sql_with_quoted_names_and_literals() {
        use FilterOperator as Op;
        let cases = [
            (Op::Equal, text("it's"), "`na``me` = 'it''s'"),
            (Op::NotEqual, text(""), "`na``me` <> ''"),
            (Op::Less, number("-12.5"), "`na``me` < -12.5"),
            (
                Op::LessOrEqual,
                number(" 18446744073709551615 "),
                "`na``me` <= 18446744073709551615",
            ),
            (Op::Greater, number("1e6"), "`na``me` > 1e6"),
            (Op::GreaterOrEqual, number("+.5E-3"), "`na``me` >= +.5E-3"),
            (Op::Equal, hex("0xDEADbeef"), "`na``me` = X'DEADBEEF'"),
            (Op::Equal, hex(""), "`na``me` = X''"),
            (
                Op::Contains,
                text("50%_off!"),
                "`na``me` LIKE '%50!%!_off!!%' ESCAPE '!'",
            ),
            (
                Op::NotContains,
                text("a"),
                "`na``me` NOT LIKE '%a%' ESCAPE '!'",
            ),
            (
                Op::StartsWith,
                text("O'z"),
                "`na``me` LIKE 'O''z%' ESCAPE '!'",
            ),
            (Op::EndsWith, text("_"), "`na``me` LIKE '%!_' ESCAPE '!'"),
            // A pattern is text, so a number in it is text too: "12" is found in 512.
            (
                Op::Contains,
                number("12"),
                "`na``me` LIKE '%12%' ESCAPE '!'",
            ),
            (Op::IsNull, None, "`na``me` IS NULL"),
            // A value that the operator does not use is dropped.
            (Op::IsNotNull, text("ignored"), "`na``me` IS NOT NULL"),
        ];
        for (operator, value, expected) in cases {
            let one = Browse {
                filters: vec![filter("na`me", operator, value.clone())],
                ..browse()
            };
            assert_eq!(
                sql(one, &[]),
                Ok(format!(
                    "SELECT * FROM `shop`.`or``ders` WHERE ({expected}) LIMIT 1001 OFFSET 0"
                )),
                "{operator:?} {value:?}"
            );
        }
    }

    #[test]
    fn filters_match_all_or_any_and_the_condition_must_match_too() {
        let filters = vec![
            filter("a", FilterOperator::Equal, number("1")),
            filter("b", FilterOperator::IsNull, None),
        ];
        let all = Browse {
            filters: filters.clone(),
            condition: Some("c > 2 OR d IN (1, 2)".to_owned()),
            ..browse()
        };
        assert_eq!(
            sql(all, &[]).as_deref(),
            Ok(
                "SELECT * FROM `shop`.`or``ders` WHERE (`a` = 1 AND `b` IS NULL) AND (c > 2 OR d IN (1, 2)) LIMIT 1001 OFFSET 0"
            )
        );
        let any = Browse {
            filters,
            match_any: true,
            ..browse()
        };
        assert_eq!(
            sql(any, &[]).as_deref(),
            Ok(
                "SELECT * FROM `shop`.`or``ders` WHERE (`a` = 1 OR `b` IS NULL) LIMIT 1001 OFFSET 0"
            )
        );
        let condition_only = Browse {
            condition: Some("x = 'a;b'".replace(';', ",")),
            ..browse()
        };
        assert_eq!(
            sql(condition_only, &[]).as_deref(),
            Ok("SELECT * FROM `shop`.`or``ders` WHERE (x = 'a,b') LIMIT 1001 OFFSET 0")
        );
        // A blank condition is none.
        let blank = Browse {
            condition: Some(" \n ".to_owned()),
            ..browse()
        };
        assert_eq!(
            sql(blank, &[]).as_deref(),
            Ok("SELECT * FROM `shop`.`or``ders` LIMIT 1001 OFFSET 0")
        );
    }

    #[test]
    fn the_sort_keys_come_first_and_the_row_key_makes_the_order_total() {
        let sorted = Browse {
            order: vec![
                SortKey {
                    column: "created".to_owned(),
                    direction: SortDirection::Descending,
                },
                SortKey {
                    column: "id".to_owned(),
                    direction: SortDirection::Ascending,
                },
            ],
            ..browse()
        };
        // `id` is sorted already, so only `region` follows.
        assert_eq!(
            sql(sorted.clone(), &["region", "id"]).as_deref(),
            Ok(
                "SELECT * FROM `shop`.`or``ders` ORDER BY `created` DESC, `id`, `region` LIMIT 1001 OFFSET 0"
            )
        );
        assert_eq!(
            sql(sorted, &[]).as_deref(),
            Ok("SELECT * FROM `shop`.`or``ders` ORDER BY `created` DESC, `id` LIMIT 1001 OFFSET 0")
        );
        // Without a sort, the rows come in the order of the row key.
        assert_eq!(
            sql(browse(), &["id"]).as_deref(),
            Ok("SELECT * FROM `shop`.`or``ders` ORDER BY `id` LIMIT 1001 OFFSET 0")
        );
    }

    #[test]
    fn values_that_are_not_what_they_claim_are_refused() {
        let with = |value: Option<FilterValue>, operator: FilterOperator| Browse {
            filters: vec![
                filter("a", FilterOperator::IsNull, None),
                filter("b", operator, value),
            ],
            ..browse()
        };
        for bad in [
            "", " ", "+", "-", ".", "1e", "1e+", "e5", "1.2.3", "0x10", "1 OR 1=1", "1;", "1_000",
            "١٢", "NaN", "inf", "--1",
        ] {
            assert_eq!(
                sql(with(number(bad), FilterOperator::Equal), &[]),
                Err(BrowseError::NotANumber { filter: 2 }),
                "{bad:?}"
            );
        }
        for good in [
            "0",
            "-0",
            "007",
            "1.",
            ".5",
            "-1.5e-7",
            "12345678901234567890.123",
        ] {
            assert!(
                sql(with(number(good), FilterOperator::Equal), &[]).is_ok(),
                "{good:?}"
            );
        }
        for bad in ["abc", "0x1", "zz", "0x 12", "12 34", "0xg0"] {
            assert_eq!(
                sql(with(hex(bad), FilterOperator::Equal), &[]),
                Err(BrowseError::NotHex { filter: 2 }),
                "{bad:?}"
            );
        }
        assert_eq!(
            sql(with(hex("00"), FilterOperator::Contains), &[]),
            Err(BrowseError::PatternNotText { filter: 2 })
        );
        assert_eq!(
            sql(with(None, FilterOperator::Greater), &[]),
            Err(BrowseError::MissingValue { filter: 2 })
        );
        assert_eq!(
            BrowseError::NotANumber { filter: 2 }.to_string(),
            "The value of filter 2 is not a number. Write it with digits, an optional sign, a decimal point and an exponent, such as -12.5 or 1e6."
        );
    }

    #[test]
    fn a_condition_that_the_dialect_refuses_is_refused_with_where() {
        let refused = Browse {
            condition: Some("a = 1; DROP TABLE t".to_owned()),
            ..browse()
        };
        let error = ConditionError {
            problem: ConditionProblem::Semicolon,
            offset: 5,
        };
        assert_eq!(sql(refused, &[]), Err(BrowseError::Condition(error)));
        assert_eq!(
            BrowseError::Condition(error).to_string(),
            "The condition holds a semicolon. It is one condition, not a statement. (at character 6)"
        );
    }

    fn column(name: &str, nullable: bool) -> ColumnDescription {
        ColumnDescription {
            name: name.to_owned(),
            data_type: "int".to_owned(),
            nullable,
            default: None,
            auto_increment: false,
            generated: false,
        }
    }

    fn index(name: &str, parts: Vec<IndexPart>, unique: bool, primary: bool) -> IndexDescription {
        IndexDescription {
            name: name.to_owned(),
            parts,
            unique,
            primary,
        }
    }

    fn part(name: &str, prefix_length: Option<u32>) -> IndexPart {
        IndexPart::Column {
            name: name.to_owned(),
            prefix_length,
            descending: false,
        }
    }

    #[test]
    fn the_row_key_is_the_primary_key_or_a_unique_key_of_whole_not_null_columns() {
        let table = |indexes| TableDescription {
            columns: vec![
                column("id", false),
                column("code", false),
                column("email", true),
            ],
            indexes,
            foreign_keys: Vec::new(),
        };
        let primary = index(
            "PRIMARY",
            vec![part("id", None), part("code", None)],
            true,
            true,
        );
        let nullable = index("by_email", vec![part("email", None)], true, false);
        let prefix = index("by_code_start", vec![part("code", Some(4))], true, false);
        let expression = index(
            "by_lower",
            vec![IndexPart::Expression {
                sql: "lower(`code`)".to_owned(),
                descending: false,
            }],
            true,
            false,
        );
        let plain = index("by_code_plain", vec![part("code", None)], false, false);
        let code = index("by_code", vec![part("code", None)], true, false);

        assert_eq!(
            table(vec![nullable.clone(), primary]).row_key(),
            Some(vec!["id".to_owned(), "code".to_owned()])
        );
        assert_eq!(
            table(vec![
                nullable.clone(),
                prefix.clone(),
                expression.clone(),
                plain.clone(),
                code
            ])
            .row_key(),
            Some(vec!["code".to_owned()])
        );
        assert_eq!(
            table(vec![nullable, prefix, expression, plain]).row_key(),
            None
        );
        // A primary key on the start of a column does not identify a row by whole columns.
        assert_eq!(
            table(vec![index(
                "PRIMARY",
                vec![part("code", Some(2))],
                true,
                true
            )])
            .row_key(),
            None
        );
        assert_eq!(table(Vec::new()).row_key(), None);
    }
}

mod copy;
mod edit;
