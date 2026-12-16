//! Integration tests of connecting (T2.3): on every server of the matrix, each TLS mode with and without a CA
//! file and a client certificate, a server without TLS, sign-in errors, `utf8mb4`, `server_info`, and a session
//! whose command was interrupted. Since T2.9 also a connection that the server ends, and closing without leaving
//! an aborted client on the server (ADR-0026).
//!
//! They need Docker and the four images, so `pnpm check` compiles and ignores them; `pnpm check:int` runs them.

use std::task::Poll;
use std::time::{Duration, Instant};

use noila_core::{
    ConnectionConfig, DbDriver, DbError, DbSession, Secret, SecretBundle, ServerFlavor, TlsMode,
    TxMode,
};
use noila_driver_mysql::{MySqlDriver, MySqlSession, SessionDetails};
use noila_test_support::{ServerImage, ServerTls, TestCertificates, TestServer, random_password};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_0_connects_in_every_tls_mode() {
    every_tls_mode(ServerImage::MySql80).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_4_connects_in_every_tls_mode() {
    every_tls_mode(ServerImage::MySql84).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_10_11_connects_in_every_tls_mode() {
    every_tls_mode(ServerImage::MariaDb1011).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_11_8_connects_in_every_tls_mode() {
    every_tls_mode(ServerImage::MariaDb118).await;
}

/// An account and its password.
struct Account {
    user: &'static str,
    password: Secret,
}

/// The accounts that the tests create, besides `root`.
struct Accounts {
    /// `REQUIRE SSL`: signs in only over TLS, so a successful sign-in proves that TLS was used.
    tls: Account,
    /// `REQUIRE X509`: signs in only with a client certificate that the server's CA signed.
    x509: Account,
}

/// One server with the test certificates for every TLS case, then one without TLS (ADR-0019).
async fn every_tls_mode(image: ServerImage) {
    let certificates = ok(TestCertificates::generate(), "test certificates");
    let server = ok(
        TestServer::start_with(image, ServerTls::Certificates(&certificates)).await,
        &format!("{image} with TLS did not start"),
    );
    let accounts = create_accounts(&server).await;
    let driver = MySqlDriver::new();

    plain_connection(&driver, &server, image).await;
    tls_without_verification(&driver, &server, &accounts).await;
    verify_ca(&driver, &server, &certificates).await;
    verify_identity(&driver, &server, &certificates).await;
    client_certificate(&driver, &server, &certificates, &accounts).await;
    sign_in_errors(&driver, &server).await;
    utf8mb4_after_init_connect(&driver, &server, &accounts).await;
    interrupted_command(&driver, &server).await;
    killed_connection(&driver, &server).await;
    clean_close(&driver, &server).await;
    trait_object(&driver, &server, image).await;
    ok(
        server.stop().await,
        &format!("{image} with TLS did not stop"),
    );

    let without_tls = ok(
        TestServer::start_with(image, ServerTls::Off).await,
        &format!("{image} without TLS did not start"),
    );
    server_without_tls(&driver, &without_tls, &certificates).await;
    ok(
        without_tls.stop().await,
        &format!("{image} without TLS did not stop"),
    );
}

async fn create_accounts(server: &TestServer) -> Accounts {
    let accounts = Accounts {
        tls: Account {
            user: "noila_tls",
            password: ok(random_password(), "a password"),
        },
        x509: Account {
            user: "noila_x509",
            password: ok(random_password(), "a password"),
        },
    };
    for (account, requirement) in [(&accounts.tls, "SSL"), (&accounts.x509, "X509")] {
        let created = server
            .query(&format!(
                "CREATE USER '{}'@'%' IDENTIFIED BY '{}' REQUIRE {requirement}",
                account.user,
                account.password.expose()
            ))
            .await;
        ok(created, &format!("creating {}", account.user));
    }
    accounts
}

async fn config(server: &TestServer, mode: TlsMode) -> ConnectionConfig {
    let mut config = ok(server.connection_config().await, "the connection settings");
    config.tls.mode = mode;
    config
}

fn signed_in_as(account: &Account) -> SecretBundle {
    SecretBundle {
        password: Some(account.password.clone()),
        client_key_pem: None,
    }
}

async fn open(
    driver: &MySqlDriver,
    config: &ConnectionConfig,
    secrets: &SecretBundle,
) -> Result<MySqlSession, DbError> {
    driver.open(config, secrets).await
}

/// Opens a session, reads its details, and closes it.
async fn details(
    driver: &MySqlDriver,
    config: &ConnectionConfig,
    secrets: &SecretBundle,
) -> SessionDetails {
    let mut session = open(driver, config, secrets)
        .await
        .unwrap_or_else(|error| panic!("{:?} with {config:?}: {error}", config.tls.mode));
    let details = ok(session.details().await, "the session details");
    ok(Box::new(session).close().await, "closing the session");
    details
}

/// The value of `result`; an error fails the test with `what` and the error.
#[track_caller]
fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what}: {error}"),
    }
}

fn assert_utf8mb4(details: &SessionDetails) {
    for value in [
        &details.character_set_client,
        &details.character_set_connection,
        &details.character_set_results,
    ] {
        assert_eq!(value.as_deref(), Some("utf8mb4"), "{details:?}");
    }
    let collation = details.collation_connection.as_deref().unwrap_or_default();
    assert!(collation.starts_with("utf8mb4_"), "{details:?}");
}

fn assert_tls(details: &SessionDetails) {
    let version = details.tls_version.as_deref().unwrap_or_default();
    assert!(version == "TLSv1.3" || version == "TLSv1.2", "{details:?}");
    assert!(details.tls_cipher.is_some(), "{details:?}");
}

fn tls_message(result: Result<MySqlSession, DbError>) -> String {
    match result {
        Err(DbError::Tls { message }) => message,
        other => panic!("expected a TLS error, got {other:?}"),
    }
}

fn assert_authentication_failed(result: Result<MySqlSession, DbError>) {
    match result {
        Err(DbError::Authentication(error)) => assert_eq!(error.code, "1045", "{error:?}"),
        other => panic!("expected an authentication error, got {other:?}"),
    }
}

/// Disabled: no TLS, `utf8mb4`, and the server's flavor, version and time zone.
async fn plain_connection(driver: &MySqlDriver, server: &TestServer, image: ServerImage) {
    let config = config(server, TlsMode::Disabled).await;
    let mut session = ok(open(driver, &config, &server.secrets()).await, "disabled");
    let info = ok(session.server_info().await, "server_info");
    assert_eq!(info.flavor, image.flavor());
    assert_eq!(info.version, image.version());
    assert_eq!(info.version_text, server.version_text());
    assert_eq!(info.session_time_zone, "SYSTEM");
    let details = ok(session.details().await, "the session details");
    assert_eq!(details.tls_version, None, "{details:?}");
    assert_eq!(details.tls_cipher, None, "{details:?}");
    assert_utf8mb4(&details);
    assert_eq!(Some(details.connection_id), session.connection_id());
    ok(Box::new(session).close().await, "closing the session");
}

/// Preferred and required: TLS without checking the certificate, which the test CA signed and which does not
/// name 127.0.0.1. The `REQUIRE SSL` account cannot sign in without TLS.
async fn tls_without_verification(driver: &MySqlDriver, server: &TestServer, accounts: &Accounts) {
    for mode in [TlsMode::Preferred, TlsMode::Required] {
        let config = config(server, mode).await;
        let details = details(driver, &config, &server.secrets()).await;
        assert_tls(&details);
        assert_utf8mb4(&details);
        let details = details_as(driver, &config, &accounts.tls).await;
        assert_tls(&details);
    }
    let disabled = config(server, TlsMode::Disabled).await;
    assert_authentication_failed(open(driver, &disabled, &signed_in_as(&accounts.tls)).await);
}

/// The server's `init_connect` runs at every sign-in of an account without admin rights, before the client's
/// first statement. The driver's `SET NAMES utf8mb4` comes after it, so the session still uses utf8mb4; the
/// character set from the handshake alone would not survive it.
async fn utf8mb4_after_init_connect(
    driver: &MySqlDriver,
    server: &TestServer,
    accounts: &Accounts,
) {
    ok(
        server
            .query("SET GLOBAL init_connect = 'SET NAMES latin1'")
            .await,
        "setting init_connect",
    );
    let config = config(server, TlsMode::Required).await;
    let details = details_as(driver, &config, &accounts.tls).await;
    ok(
        server.query("SET GLOBAL init_connect = ''").await,
        "clearing init_connect",
    );
    assert_utf8mb4(&details);
}

async fn details_as(
    driver: &MySqlDriver,
    config: &ConnectionConfig,
    account: &Account,
) -> SessionDetails {
    let mut config = config.clone();
    config.user = account.user.to_owned();
    details(driver, &config, &signed_in_as(account)).await
}

/// Verify-CA: the certificate must chain to a trusted root, and its name is not checked. Without the CA file the
/// test CA is unknown; with the other CA's file too.
async fn verify_ca(driver: &MySqlDriver, server: &TestServer, certificates: &TestCertificates) {
    let mut config = config(server, TlsMode::VerifyCa).await;
    let message = tls_message(open(driver, &config, &server.secrets()).await);
    assert!(message.contains("add the server's CA file"), "{message}");

    config.tls.ca_file = Some(certificates.other_ca_file().to_owned());
    let message = tls_message(open(driver, &config, &server.secrets()).await);
    assert!(message.contains("check that the CA file"), "{message}");

    // 127.0.0.1 and a wrong name both pass: verify-CA checks no name (the fix ADR-0004 point 4 waited for).
    config.tls.ca_file = Some(certificates.ca_file().to_owned());
    for server_host in ["127.0.0.1", "not-this-server.test"] {
        config.server_host = server_host.to_owned();
        let details = details(driver, &config, &server.secrets()).await;
        assert_tls(&details);
    }
}

/// Verify-identity: as verify-CA, and the certificate must name the server host. The dialed endpoint stays
/// 127.0.0.1; the server host is only the name for TLS, as behind an SSH tunnel.
async fn verify_identity(
    driver: &MySqlDriver,
    server: &TestServer,
    certificates: &TestCertificates,
) {
    let mut config = config(server, TlsMode::VerifyIdentity).await;
    config.server_host = TestCertificates::SERVER_NAME.to_owned();
    let message = tls_message(open(driver, &config, &server.secrets()).await);
    assert!(message.contains("add the server's CA file"), "{message}");

    config.tls.ca_file = Some(certificates.ca_file().to_owned());
    let details = details(driver, &config, &server.secrets()).await;
    assert_tls(&details);
    assert_utf8mb4(&details);

    for wrong_name in ["127.0.0.1", "not-this-server.test"] {
        config.server_host = wrong_name.to_owned();
        let message = tls_message(open(driver, &config, &server.secrets()).await);
        assert!(message.contains("not valid for name"), "{message}");
    }
}

/// The `REQUIRE X509` account signs in with the client certificate in every mode that uses TLS, and is refused
/// without it.
async fn client_certificate(
    driver: &MySqlDriver,
    server: &TestServer,
    certificates: &TestCertificates,
    accounts: &Accounts,
) {
    let with_key = SecretBundle {
        password: Some(accounts.x509.password.clone()),
        client_key_pem: Some(certificates.client_key_pem()),
    };
    for mode in [
        TlsMode::Preferred,
        TlsMode::Required,
        TlsMode::VerifyCa,
        TlsMode::VerifyIdentity,
    ] {
        let mut config = config(server, mode).await;
        config.user = accounts.x509.user.to_owned();
        config.tls.client_cert_file = Some(certificates.client_cert_file().to_owned());
        if mode == TlsMode::VerifyCa || mode == TlsMode::VerifyIdentity {
            config.tls.ca_file = Some(certificates.ca_file().to_owned());
            config.server_host = TestCertificates::SERVER_NAME.to_owned();
        }
        let details = details(driver, &config, &with_key).await;
        assert_tls(&details);

        config.tls.client_cert_file = None;
        assert_authentication_failed(open(driver, &config, &signed_in_as(&accounts.x509)).await);
    }
}

/// A wrong password and an unknown database, with the password kept out of the error.
async fn sign_in_errors(driver: &MySqlDriver, server: &TestServer) {
    let config = config(server, TlsMode::Required).await;
    let wrong = SecretBundle {
        password: Some(ok(random_password(), "a password")),
        client_key_pem: None,
    };
    let result = open(driver, &config, &wrong).await;
    let Err(error) = &result else {
        panic!("a wrong password signed in");
    };
    let shown = format!("{error} {error:?}");
    let Some(password) = &wrong.password else {
        unreachable!("set above");
    };
    assert!(!shown.contains(password.expose()), "{shown}");
    if let Some(root_password) = &server.secrets().password {
        assert!(!shown.contains(root_password.expose()), "{shown}");
    }
    assert_authentication_failed(result);

    let mut unknown_database = config.clone();
    unknown_database.database = Some("noila_no_such_database".to_owned());
    match open(driver, &unknown_database, &server.secrets()).await {
        Err(DbError::Server(error)) => assert_eq!(error.code, "1049", "{error:?}"),
        other => panic!("expected error 1049, got {other:?}"),
    }

    let mut fixture = config;
    fixture.database = Some("noila_fixture".to_owned());
    let session = ok(
        open(driver, &fixture, &server.secrets()).await,
        "noila_fixture",
    );
    ok(Box::new(session).close().await, "closing the session");
}

/// Dropping a command's future while it waits for the server closes the session for good (ADR-0004 point 5). The
/// command is polled exactly once, which sends it, and then dropped. If the reply ever came within that one poll,
/// the attempt is repeated. (A zero timeout does not do this: tokio's timer fires a tick later, after the reply.)
async fn interrupted_command(driver: &MySqlDriver, server: &TestServer) {
    let config = config(server, TlsMode::Required).await;
    let mut session = ok(open(driver, &config, &server.secrets()).await, "required");
    let mut interrupted = false;
    for _ in 0..20 {
        let mut command = session.server_info();
        let first_poll =
            std::future::poll_fn(|context| Poll::Ready(command.as_mut().poll(context))).await;
        drop(command);
        if first_poll.is_pending() {
            interrupted = true;
            break;
        }
    }
    assert!(interrupted, "no command could be interrupted");
    assert!(!session.is_open());
    assert_eq!(session.server_info().await, Err(DbError::SessionClosed));
    assert_eq!(session.details().await, Err(DbError::SessionClosed));
    assert_eq!(session.connection_id(), None);
    ok(Box::new(session).close().await, "closing a dead session");
}

/// A connection that the server ends, as `KILL` does: the next command fails with `ConnectionLost`, which ends the
/// session, and nothing runs on it again (MASTER.md §7.2, ADR-0026).
async fn killed_connection(driver: &MySqlDriver, server: &TestServer) {
    let config = config(server, TlsMode::Required).await;
    for _ in 0..3 {
        let mut session = ok(open(driver, &config, &server.secrets()).await, "required");
        let Some(id) = session.connection_id() else {
            panic!("an open session has no connection ID");
        };
        ok(server.query(&format!("KILL {id}")).await, "KILL");
        let Err(error) = session.list_databases().await else {
            panic!("a command on a killed connection succeeded");
        };
        assert!(
            matches!(error, DbError::ConnectionLost { .. }),
            "{}: {error:?}",
            server.image()
        );
        assert!(error.ends_session());
        assert!(!session.is_open());
        assert_eq!(session.list_databases().await, Err(DbError::SessionClosed));
        ok(Box::new(session).close().await, "closing a lost session");
    }
}

/// The server's count of clients that went away without saying so.
async fn aborted_clients(server: &TestServer) -> u64 {
    let output = ok(
        server
            .query("SHOW GLOBAL STATUS LIKE 'Aborted_clients'")
            .await,
        "Aborted_clients",
    );
    let value = output.trim().split('\t').nth(1).unwrap_or_default();
    ok(value.parse(), &format!("Aborted_clients in {output:?}"))
}

/// Closing a session says goodbye to the server, so the server does not count an aborted client; dropping one
/// without closing it does, which shows that the count would see a session that the app did not close (the app
/// closes every session when it quits, ADR-0026).
async fn clean_close(driver: &MySqlDriver, server: &TestServer) {
    let config = config(server, TlsMode::Required).await;
    let before = aborted_clients(server).await;
    for _ in 0..3 {
        let mut session = ok(open(driver, &config, &server.secrets()).await, "required");
        ok(session.list_databases().await, "databases");
        ok(Box::new(session).close().await, "closing");
    }
    let dropped = ok(open(driver, &config, &server.secrets()).await, "required");
    drop(dropped);
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut after = aborted_clients(server).await;
    while after == before && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(100)).await;
        after = aborted_clients(server).await;
    }
    assert_eq!(
        after,
        before + 1,
        "{}: only the dropped session is an aborted client",
        server.image()
    );
}

/// The same through the `DbDriver` trait, as the app uses it; operations of later tasks say so.
async fn trait_object(driver: &MySqlDriver, server: &TestServer, image: ServerImage) {
    let driver: &dyn DbDriver = driver;
    assert_eq!(driver.dialect().quote_identifier("a`b"), "`a``b`");
    let config = config(server, TlsMode::Preferred).await;
    let mut session = ok(driver.connect(&config, &server.secrets()).await, "connect");
    let info = ok(session.server_info().await, "server_info");
    assert_eq!(info.flavor, image.flavor());
    assert_eq!(
        info.flavor == ServerFlavor::MariaDb,
        info.version_text.contains("MariaDB")
    );
    let databases = ok(session.list_databases().await, "list_databases");
    assert!(
        databases
            .iter()
            .any(|database| database.name == "noila_fixture" && !database.system),
        "{image}: {databases:?}"
    );
    // Transactions came with T3.4 (ADR-0032); int_edit tests what they keep and drop.
    ok(session.begin(TxMode::ReadOnly).await, "begin read only");
    ok(session.commit().await, "commit");
    ok(session.begin(TxMode::ReadWrite).await, "begin read write");
    ok(session.rollback().await, "rollback");
    assert_eq!(
        session.cancel_handle().cancel().await,
        Err(DbError::NotSupportedYet {
            operation: "cancelling a statement"
        })
    );
    ok(session.close().await, "closing the session");
}

/// A server without TLS: preferred falls back to a connection without TLS; the other modes refuse.
async fn server_without_tls(
    driver: &MySqlDriver,
    server: &TestServer,
    certificates: &TestCertificates,
) {
    let preferred = config(server, TlsMode::Preferred).await;
    let details = details(driver, &preferred, &server.secrets()).await;
    assert_eq!(details.tls_version, None, "{details:?}");
    assert_utf8mb4(&details);

    for mode in [
        TlsMode::Required,
        TlsMode::VerifyCa,
        TlsMode::VerifyIdentity,
    ] {
        let mut config = config(server, mode).await;
        if mode != TlsMode::Required {
            config.tls.ca_file = Some(certificates.ca_file().to_owned());
        }
        let message = tls_message(open(driver, &config, &server.secrets()).await);
        assert_eq!(message, "the server does not support TLS", "{mode:?}");
    }
}
