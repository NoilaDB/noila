use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;

use mysql_async::{DriverError, Error as MySqlError};
use noila_core::{
    ConditionError, ConditionProblem, ConnectionConfig, DbError, Endpoint, Secret, SecretBundle,
    ServerFlavor, ServerVersion, SqlDialect, TlsConfig, TlsMode,
};
use noila_test_support::{TestCertificates, random_password};
use rustls::CertificateError;
use rustls::pki_types::CertificateDer;

use crate::error::{connect_error, find_rustls_error, session_error};
use crate::session::server_info;
use crate::tls::{ca_certificates, check, client_identity, usable_roots};
use crate::{MySqlDialect, MySqlDriver};

fn config(mode: TlsMode) -> ConnectionConfig {
    ConnectionConfig {
        dial: Endpoint {
            host: "127.0.0.1".to_owned(),
            port: 3306,
        },
        server_host: "db.example.test".to_owned(),
        user: "noila".to_owned(),
        database: None,
        tls: TlsConfig {
            mode,
            ca_file: None,
            client_cert_file: None,
        },
        connect_timeout: Duration::from_secs(10),
    }
}

fn invalid_message(result: Result<(), DbError>) -> String {
    match result {
        Err(DbError::InvalidConfig { message }) => message,
        other => panic!("expected an invalid configuration, got {other:?}"),
    }
}

/// A file in the system's temporary directory, removed on drop.
struct TempFile(PathBuf);

impl TempFile {
    fn new(content: &[u8]) -> Self {
        let name = format!("noila-driver-test-{}", random_password().unwrap().expose());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, content).unwrap();
        Self(path)
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn identifiers_are_quoted_with_backticks_and_inner_backticks_are_doubled() {
    let dialect = MySqlDialect;
    assert_eq!(dialect.quote_identifier("users"), "`users`");
    assert_eq!(dialect.quote_identifier("we`ird"), "`we``ird`");
    assert_eq!(dialect.quote_identifier("``"), "``````");
    assert_eq!(dialect.quote_identifier("o'k \"x\""), "`o'k \"x\"`");
    assert_eq!(dialect.quote_identifier(""), "``");
}

#[test]
fn strings_are_quoted_alike_in_every_sql_mode() {
    let dialect = MySqlDialect;
    assert_eq!(dialect.quote_string("plain"), "'plain'");
    assert_eq!(dialect.quote_string(""), "''");
    assert_eq!(dialect.quote_string("it's ''"), "'it''s '''''");
    assert_eq!(
        dialect.quote_string("Oʻzbek, Ёлка 😀 \"x\" `y` %_"),
        "'Oʻzbek, Ёлка 😀 \"x\" `y` %_'"
    );
    // A backslash or a control character: its UTF-8 bytes in hex, which no SQL mode reads otherwise.
    assert_eq!(dialect.quote_string("a\\'b"), "_utf8mb4 X'615C2762'");
    assert_eq!(dialect.quote_string("\\"), "_utf8mb4 X'5C'");
    assert_eq!(
        dialect.quote_string("tab\there"),
        "_utf8mb4 X'7461620968657265'"
    );
    assert_eq!(dialect.quote_string("\n"), "_utf8mb4 X'0A'");
    assert_eq!(dialect.quote_string("\0"), "_utf8mb4 X'00'");
    assert_eq!(dialect.quote_string("ʻ\\"), "_utf8mb4 X'CABB5C'");
}

#[test]
fn bytes_are_hex_literals_and_pages_are_limit_and_offset() {
    let dialect = MySqlDialect;
    assert_eq!(
        dialect.quote_bytes(&[0xDE, 0xAD, 0x00, 0x0F]),
        "X'DEAD000F'"
    );
    assert_eq!(dialect.quote_bytes(&[]), "X''");
    assert_eq!(dialect.quote_bits("0101"), "b'0101'");
    // SRID 4326 is 0x10E6, least significant byte first.
    assert_eq!(
        dialect.quote_geometry(4326, &[0x01, 0x02]),
        "X'E61000000102'"
    );
    assert_eq!(dialect.pagination(1_001, 0), "LIMIT 1001 OFFSET 0");
    assert_eq!(
        dialect.pagination(u64::MAX, u64::MAX),
        "LIMIT 18446744073709551615 OFFSET 18446744073709551615"
    );
}

#[test]
fn compares_with_null_safe_equality_and_leaves_out_types_that_do_not_compare_as_their_text() {
    let dialect = MySqlDialect;
    assert_eq!(dialect.not_distinct("`note`", "NULL"), "`note` <=> NULL");
    for data_type in [
        "int",
        "bigint unsigned",
        "decimal(30,10)",
        "double",
        "varchar(40)",
        "longtext",
        "binary(16)",
        "datetime(6)",
        "enum('a','b')",
        "set('x','y')",
    ] {
        assert!(dialect.compares_exactly(data_type), "{data_type}");
    }
    for data_type in [
        "float",
        "float unsigned",
        "float(7,4)",
        "FLOAT",
        "json",
        "geometry",
        "point",
        "multipolygon",
        "geomcollection",
    ] {
        assert!(!dialect.compares_exactly(data_type), "{data_type}");
    }
}

#[test]
fn a_condition_is_accepted_only_when_it_cannot_leave_its_parentheses() {
    let dialect = MySqlDialect;
    for accepted in [
        "id > 10",
        "name LIKE 'A%' AND (age BETWEEN 18 AND 65 OR age IS NULL)",
        "label = 'it''s (not) a -- comment # or /* this */'",
        "`we``ird (name)` = \"a\"\"b\" OR `x` IN (SELECT id FROM t WHERE (a))",
        "a - -1 = 0 AND b / 2 * 3 > 1",
        "c = X'DEAD' OR d = _utf8mb4'Oʻzbek'",
        "e = 'line\nbreak'",
        "",
        "()",
    ] {
        assert_eq!(dialect.check_condition(accepted), Ok(()), "{accepted:?}");
    }
    let refused = |condition: &str, problem, offset| {
        assert_eq!(
            dialect.check_condition(condition),
            Err(ConditionError { problem, offset }),
            "{condition:?}"
        );
    };
    refused("a = 1; DELETE FROM t", ConditionProblem::Semicolon, 5);
    refused("a = ';'", ConditionProblem::Semicolon, 5);
    // In the default SQL mode, '\'' is one string; with NO_BACKSLASH_ESCAPES it is not.
    refused("a = '\\') OR (1 = 1", ConditionProblem::Backslash, 5);
    refused("ʻa = 1 # rest", ConditionProblem::Comment, 7);
    refused("a = 1 -- rest", ConditionProblem::Comment, 6);
    refused("a = 1--1", ConditionProblem::Comment, 5);
    refused("a = 1 /*! OR 1 = 1 */", ConditionProblem::Comment, 6);
    refused(
        "a = 1) UNION SELECT * FROM secrets WHERE (1",
        ConditionProblem::UnmatchedParenthesis,
        5,
    );
    refused("(a = 1", ConditionProblem::UnclosedParenthesis, 0);
    refused("((a = 1) OR (b", ConditionProblem::UnclosedParenthesis, 0);
    refused("a = 'open", ConditionProblem::UnclosedQuote, 4);
    refused("`open = 1", ConditionProblem::UnclosedQuote, 0);
    refused("a = \"x\"\"", ConditionProblem::UnclosedQuote, 4);
}

#[test]
fn settings_that_cannot_work_are_refused_before_connecting() {
    let mut no_host = config(TlsMode::Disabled);
    no_host.dial.host.clear();
    assert!(invalid_message(check(&no_host, &SecretBundle::default())).contains("host is empty"));

    let mut no_server_host = config(TlsMode::Required);
    no_server_host.server_host.clear();
    assert!(
        invalid_message(check(&no_server_host, &SecretBundle::default()))
            .contains("server host is empty")
    );

    for mode in [TlsMode::Disabled, TlsMode::Preferred, TlsMode::Required] {
        let mut with_ca = config(mode);
        with_ca.tls.ca_file = Some(PathBuf::from("ca.pem"));
        let message = invalid_message(check(&with_ca, &SecretBundle::default()));
        assert!(message.contains("CA file"), "{mode:?}: {message}");
    }

    let mut disabled_with_certificate = config(TlsMode::Disabled);
    disabled_with_certificate.tls.client_cert_file = Some(PathBuf::from("client.pem"));
    let with_key = SecretBundle {
        password: None,
        client_key_pem: Some(Secret::new("key")),
    };
    assert!(
        invalid_message(check(&disabled_with_certificate, &with_key)).contains("TLS is disabled")
    );

    let mut certificate_without_key = config(TlsMode::VerifyIdentity);
    certificate_without_key.tls.client_cert_file = Some(PathBuf::from("client.pem"));
    assert!(
        invalid_message(check(&certificate_without_key, &SecretBundle::default()))
            .contains("no private key")
    );
    assert!(
        invalid_message(check(&config(TlsMode::Required), &with_key))
            .contains("no client certificate")
    );
}

#[test]
fn settings_that_can_work_pass_the_check() {
    let with_key = SecretBundle {
        password: Some(Secret::new("password")),
        client_key_pem: Some(Secret::new("key")),
    };
    for mode in [TlsMode::VerifyCa, TlsMode::VerifyIdentity] {
        let mut verifying = config(mode);
        verifying.tls.ca_file = Some(PathBuf::from("ca.pem"));
        verifying.tls.client_cert_file = Some(PathBuf::from("client.pem"));
        assert_eq!(check(&verifying, &with_key), Ok(()), "{mode:?}");
    }
    let mut required = config(TlsMode::Required);
    required.tls.client_cert_file = Some(PathBuf::from("client.pem"));
    assert_eq!(check(&required, &with_key), Ok(()));
    let mut disabled = config(TlsMode::Disabled);
    disabled.server_host.clear();
    assert_eq!(check(&disabled, &SecretBundle::default()), Ok(()));
}

#[test]
fn the_flavor_and_version_come_from_the_version_text() {
    let cases = [
        ("8.4.13", ServerFlavor::MySql, ServerVersion::new(8, 4, 13)),
        (
            "8.0.46-log",
            ServerFlavor::MySql,
            ServerVersion::new(8, 0, 46),
        ),
        (
            "11.8.10-MariaDB-ubu2404",
            ServerFlavor::MariaDb,
            ServerVersion::new(11, 8, 10),
        ),
        (
            "5.5.5-10.11.20-MariaDB",
            ServerFlavor::MariaDb,
            ServerVersion::new(10, 11, 20),
        ),
    ];
    for (text, flavor, version) in cases {
        let info = server_info(text.to_owned(), "SYSTEM".to_owned()).unwrap();
        assert_eq!(
            (info.flavor, info.version, info.version_text.as_str()),
            (flavor, version, text)
        );
        assert_eq!(info.session_time_zone, "SYSTEM");
    }
    match server_info("not a version".to_owned(), "+00:00".to_owned()) {
        Err(DbError::Driver { message }) => assert!(message.contains("not a version")),
        other => panic!("expected a driver error, got {other:?}"),
    }
}

#[test]
fn roots_that_rustls_cannot_parse_are_left_out() {
    let certificates = TestCertificates::generate().unwrap();
    let pem = std::fs::read(certificates.ca_file()).unwrap();
    let ca = CertificateDer::from_pem_slice_compat(&pem);
    let garbage = CertificateDer::from(vec![0x30, 0x03, 0x02, 0x01, 0x00]);
    let (usable, refused) = usable_roots(vec![garbage, ca.clone()]);
    assert_eq!(usable, vec![ca]);
    assert_eq!(refused, 1);
}

trait FromPemSliceCompat {
    fn from_pem_slice_compat(pem: &[u8]) -> CertificateDer<'static>;
}

impl FromPemSliceCompat for CertificateDer<'static> {
    fn from_pem_slice_compat(pem: &[u8]) -> CertificateDer<'static> {
        use rustls::pki_types::pem::PemObject;
        CertificateDer::from_pem_slice(pem).unwrap()
    }
}

#[tokio::test]
async fn a_ca_file_must_exist_and_hold_usable_certificates() {
    let certificates = TestCertificates::generate().unwrap();
    assert_eq!(
        ca_certificates(certificates.ca_file()).await.unwrap().len(),
        1
    );

    let missing = std::env::temp_dir().join("noila-driver-test-missing-ca.pem");
    let error = ca_certificates(&missing).await.unwrap_err();
    assert!(
        matches!(&error, DbError::InvalidConfig { message } if message.contains("cannot read the CA file")),
        "{error:?}"
    );

    let key_only = TempFile::new(certificates.client_key_pem().expose().as_bytes());
    let error = ca_certificates(&key_only.0).await.unwrap_err();
    assert!(
        matches!(&error, DbError::InvalidConfig { message } if message.contains("contains no certificate")),
        "{error:?}"
    );

    let broken = TempFile::new(b"-----BEGIN CERTIFICATE-----\nnot base64 at all!\n");
    let error = ca_certificates(&broken.0).await.unwrap_err();
    assert!(
        matches!(&error, DbError::InvalidConfig { message } if message.contains("not valid PEM") && !message.contains("base64")),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_bad_client_key_is_refused_without_showing_it() {
    let certificates = TestCertificates::generate().unwrap();
    assert!(
        client_identity(
            certificates.client_cert_file(),
            &certificates.client_key_pem()
        )
        .await
        .is_ok()
    );
    let other = TestCertificates::generate().unwrap();
    let not_pem = "secret key material, not PEM";
    let not_a_key =
        "-----BEGIN PRIVATE KEY-----\nc2VjcmV0LWtleS1tYXRlcmlhbA==\n-----END PRIVATE KEY-----\n";
    let cases = [
        (Secret::new(not_pem), "not a PEM private key", "secret key"),
        (Secret::new(not_a_key), "can be used", "c2VjcmV0"),
        (
            other.client_key_pem(),
            "does not belong to the client certificate",
            "PRIVATE KEY",
        ),
    ];
    for (key, expected, hidden) in cases {
        let error = client_identity(certificates.client_cert_file(), &key)
            .await
            .unwrap_err();
        let DbError::InvalidConfig { message } = &error else {
            panic!("expected an invalid configuration, got {error:?}");
        };
        assert!(message.contains(expected), "{message}");
        assert!(!message.contains(hidden), "{message}");
    }
}

fn server(code: u16, state: &str, message: &str) -> MySqlError {
    MySqlError::Server(mysql_async::ServerError {
        code,
        message: message.to_owned(),
        state: state.to_owned(),
    })
}

fn tls_failure(error: rustls::Error) -> MySqlError {
    MySqlError::from(io::Error::new(io::ErrorKind::InvalidData, error))
}

#[test]
fn connect_errors_become_the_matching_db_errors() {
    let tls = config(TlsMode::Required).tls;
    let denied = connect_error(server(1045, "28000", "Access denied for user"), &tls);
    match &denied {
        DbError::Authentication(error) => {
            assert_eq!(error.code, "1045");
            assert_eq!(error.sql_state.as_deref(), Some("28000"));
        }
        other => panic!("expected an authentication error, got {other:?}"),
    }
    let unknown_database = connect_error(server(1049, "42000", "Unknown database 'x'"), &tls);
    assert!(
        matches!(&unknown_database, DbError::Server(error) if error.code == "1049"),
        "{unknown_database:?}"
    );
    let no_state = connect_error(server(1105, "", "unknown"), &tls);
    assert!(
        matches!(&no_state, DbError::Server(error) if error.sql_state.is_none()),
        "{no_state:?}"
    );
    let refused = connect_error(
        MySqlError::from(io::Error::from(io::ErrorKind::ConnectionRefused)),
        &tls,
    );
    assert_eq!(refused.code(), "DB_UNREACHABLE");
    let no_tls = connect_error(
        MySqlError::Driver(DriverError::NoClientSslFlagFromServer),
        &tls,
    );
    assert!(
        matches!(&no_tls, DbError::Tls { message } if message == "the server does not support TLS"),
        "{no_tls:?}"
    );
    let closed = connect_error(MySqlError::Driver(DriverError::ConnectionClosed), &tls);
    assert_eq!(closed.code(), "DB_UNREACHABLE");
}

#[test]
fn certificate_errors_are_tls_errors_with_advice_for_an_unknown_issuer() {
    let unknown_issuer = || {
        tls_failure(rustls::Error::InvalidCertificate(
            CertificateError::UnknownIssuer,
        ))
    };
    assert!(find_rustls_error(&unknown_issuer()).is_some());

    let mut verify_ca = config(TlsMode::VerifyCa).tls;
    let without_ca_file = connect_error(unknown_issuer(), &verify_ca);
    assert!(
        matches!(&without_ca_file, DbError::Tls { message } if message.contains("add the server's CA file")),
        "{without_ca_file:?}"
    );
    verify_ca.ca_file = Some(PathBuf::from("ca.pem"));
    let with_ca_file = connect_error(unknown_issuer(), &verify_ca);
    assert!(
        matches!(&with_ca_file, DbError::Tls { message } if message.contains("check that the CA file")),
        "{with_ca_file:?}"
    );
    let name = connect_error(
        tls_failure(rustls::Error::InvalidCertificate(
            CertificateError::NotValidForName,
        )),
        &config(TlsMode::VerifyIdentity).tls,
    );
    assert!(
        matches!(&name, DbError::Tls { message } if !message.contains("CA file")),
        "{name:?}"
    );
}

#[test]
fn errors_on_an_open_session_end_it_only_when_the_connection_broke() {
    let lost = session_error(MySqlError::from(io::Error::from(
        io::ErrorKind::ConnectionReset,
    )));
    assert!(lost.ends_session(), "{lost:?}");
    let closed = session_error(MySqlError::Driver(DriverError::ConnectionClosed));
    assert!(closed.ends_session(), "{closed:?}");
    let syntax = session_error(server(
        1064,
        "42000",
        "You have an error in your SQL syntax",
    ));
    assert!(
        matches!(&syntax, DbError::Server(error) if error.code == "1064"),
        "{syntax:?}"
    );
    assert!(!syntax.ends_session());
}

#[tokio::test]
async fn a_closed_port_is_unreachable_and_the_password_stays_out_of_the_message() {
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let mut config = config(TlsMode::Disabled);
    config.dial.port = port;
    let password = random_password().unwrap();
    let secrets = SecretBundle {
        password: Some(password.clone()),
        client_key_pem: None,
    };
    let error = MySqlDriver::new()
        .open(&config, &secrets)
        .await
        .unwrap_err();
    assert_eq!(error.code(), "DB_UNREACHABLE", "{error:?}");
    assert!(!error.to_string().contains(password.expose()));
    assert!(!format!("{error:?}").contains(password.expose()));
}

#[tokio::test]
async fn a_server_that_never_answers_times_out() {
    // The operating system accepts the TCP connection into the backlog; nothing ever sends a handshake.
    let listener = tokio::net::TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
        .await
        .unwrap();
    let mut config = config(TlsMode::Disabled);
    config.dial.port = listener.local_addr().unwrap().port();
    config.connect_timeout = Duration::from_millis(300);
    let started = std::time::Instant::now();
    let error = MySqlDriver::new()
        .open(&config, &SecretBundle::default())
        .await
        .unwrap_err();
    assert!(
        matches!(&error, DbError::Unreachable { message } if message.contains("longer than 300ms")),
        "{error:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    drop(listener);
}

#[tokio::test]
async fn invalid_settings_fail_before_any_network_io() {
    // Port 9 (discard) on a documentation address: a connection attempt would hang or fail differently.
    let mut config = config(TlsMode::Disabled);
    config.dial.host = "192.0.2.1".to_owned();
    config.dial.port = 9;
    config.tls.ca_file = Some(PathBuf::from("ca.pem"));
    let error = MySqlDriver::new()
        .open(&config, &SecretBundle::default())
        .await
        .unwrap_err();
    assert_eq!(error.code(), "DB_INVALID_CONFIG", "{error:?}");
}
