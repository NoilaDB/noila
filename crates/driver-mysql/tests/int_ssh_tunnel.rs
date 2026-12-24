//! Integration tests of connecting through an SSH tunnel (T2.6b, ADR-0023), as "Test connection" does: the driver
//! dials the tunnel's local end, and TLS checks the database server's own name. The database server is reached only
//! through the SSH server of the harness, which forwards only to the harness's containers (R3).
//!
//! They need Docker, so `pnpm check` compiles and ignores them; `pnpm check:int` runs them.

use std::time::{Duration, Instant};

use noila_core::{DbError, DbSession, Endpoint, TlsMode};
use noila_driver_mysql::MySqlDriver;
use noila_ssh::{AuthMethod, KnownHosts, SshConfig, SshError, SshSecrets, Tunnel};
use noila_test_support::{
    ServerImage, ServerTls, TestCertificates, TestKey, TestServer, TestSshServer,
};
use tempfile::TempDir;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_4_is_reached_through_a_tunnel_with_tls_checking_its_own_name() {
    through_a_tunnel(ServerImage::MySql84).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_11_8_is_reached_through_a_tunnel_with_tls_checking_its_own_name() {
    through_a_tunnel(ServerImage::MariaDb118).await;
}

/// The SSH server, trusted in a temporary `known_hosts` file.
struct Bastion {
    server: TestSshServer,
    endpoint: Endpoint,
    known_hosts: KnownHosts,
    _dir: TempDir,
}

impl Bastion {
    async fn start(database: &TestServer) -> Self {
        let server = ok(
            TestSshServer::start_forwarding_to(&[database]).await,
            "the SSH server starts",
        );
        let endpoint = ok(server.endpoint().await, "the harness endpoint");
        let dir = ok(tempfile::tempdir(), "a temporary directory");
        let lines: String = ok(server.host_public_keys().await, "the host keys")
            .iter()
            .map(|key| format!("[127.0.0.1]:{} {key}\n", endpoint.port))
            .collect();
        let file = dir.path().join("known_hosts");
        ok(std::fs::write(&file, lines), "writes known_hosts");
        Self {
            server,
            endpoint,
            known_hosts: KnownHosts::new(file),
            _dir: dir,
        }
    }

    fn config(&self, auth: AuthMethod) -> SshConfig {
        SshConfig::new(
            self.endpoint.clone(),
            self.server.user(),
            auth,
            Duration::from_secs(30),
        )
    }

    async fn open(&self, auth: AuthMethod, secrets: &SshSecrets, target: &Endpoint) -> Tunnel {
        ok(
            Tunnel::open(&self.config(auth), secrets, &self.known_hosts, target).await,
            "the tunnel opens",
        )
    }
}

async fn through_a_tunnel(image: ServerImage) {
    let certificates = ok(TestCertificates::generate(), "test certificates");
    let database = ok(
        TestServer::start_with(image, ServerTls::Certificates(&certificates)).await,
        &format!("{image} with TLS did not start"),
    );
    let target = ok(
        database.network_endpoint().await,
        "the server's bridge address",
    );
    let bastion = Bastion::start(&database).await;

    // The harness's proof (R3): only 127.0.0.1, and only a port that reaches this database container.
    for (endpoint, expected) in [
        (target.clone(), "only uses 127.0.0.1"),
        (bastion.endpoint.clone(), ""),
    ] {
        match database.connection_config_through(&endpoint).await {
            Ok(_) => panic!("{endpoint:?} is not the database container's tunnel"),
            Err(error) => assert!(error.to_string().contains(expected), "{error}"),
        }
    }
    let driver = MySqlDriver::new();

    // A password login, and TLS that checks the database server's name, not the tunnel's address.
    let password = SshSecrets {
        password: Some(bastion.server.password()),
        ..SshSecrets::default()
    };
    let tunnel = bastion.open(AuthMethod::Password, &password, &target).await;
    let mut config = ok(
        database
            .connection_config_through(tunnel.local_endpoint())
            .await,
        "the tunnel reaches the database container",
    );
    config.tls.mode = TlsMode::VerifyIdentity;
    config.tls.ca_file = Some(certificates.ca_file().to_owned());
    config.server_host = TestCertificates::SERVER_NAME.to_owned();
    let mut session = ok(
        driver.open(&config, &database.secrets()).await,
        "connects through the tunnel",
    );
    let info = ok(session.server_info().await, "server info");
    assert!(
        database.version_text().contains(&info.version_text),
        "{info:?} on {}",
        database.version_text()
    );
    let details = ok(session.details().await, "the session details");
    assert!(details.tls_version.is_some(), "{details:?}");
    ok(Box::new(session).close().await, "closes the session");

    // The tunnel's own address is not a name in the certificate.
    config.server_host = "127.0.0.1".to_owned();
    match driver.open(&config, &database.secrets()).await {
        Err(DbError::Tls { message }) => {
            assert!(message.contains("not valid for name"), "{message}");
        }
        other => panic!("expected a TLS error, got {:?}", other.map(|_| ())),
    }
    tunnel.close().await;

    // An encrypted key login reaches the same server.
    let key = SshSecrets {
        private_key: Some(ok(
            bastion.server.private_key(TestKey::Ed25519Encrypted).await,
            "the test key",
        )),
        passphrase: Some(bastion.server.passphrase()),
        ..SshSecrets::default()
    };
    let tunnel = bastion.open(AuthMethod::PrivateKey, &key, &target).await;
    let mut config = ok(
        database
            .connection_config_through(tunnel.local_endpoint())
            .await,
        "the key tunnel reaches the database container",
    );
    config.tls.mode = TlsMode::Required;
    let session = ok(
        driver.open(&config, &database.secrets()).await,
        "connects through the key tunnel",
    );
    ok(Box::new(session).close().await, "closes the session");
    tunnel.close().await;

    clean_close(&bastion, &password, &target, &database).await;

    // A server port that the SSH server does not forward to: the driver's connection closes at once, and the tunnel
    // keeps the SSH server's reason, which "Test connection" reports.
    let refused_target = Endpoint {
        port: target.port + 1,
        ..target.clone()
    };
    let tunnel = bastion
        .open(AuthMethod::Password, &password, &refused_target)
        .await;
    config.dial = tunnel.local_endpoint().clone();
    config.connect_timeout = Duration::from_secs(10);
    assert!(driver.open(&config, &database.secrets()).await.is_err());
    match tunnel.forward_error() {
        Some(SshError::ForwardingFailed { .. }) => {}
        other => panic!("expected the forwarding to be refused, got {other:?}"),
    }
    tunnel.close().await;

    ok(bastion.server.stop().await, "stops the SSH server");
    ok(database.stop().await, "stops the database server");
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

/// Closing a session and then its tunnel, as the app does, passes the session's goodbye on to the server, so the
/// server does not count an aborted client, with TLS or without (KI-64). A session dropped with its tunnel is
/// counted, which shows that the count would see a lost goodbye.
async fn clean_close(
    bastion: &Bastion,
    secrets: &SshSecrets,
    target: &Endpoint,
    database: &TestServer,
) {
    let driver = MySqlDriver::new();
    let before = aborted_clients(database).await;
    for mode in [TlsMode::Required, TlsMode::Disabled] {
        for _ in 0..5 {
            let tunnel = bastion.open(AuthMethod::Password, secrets, target).await;
            let mut config = ok(
                database
                    .connection_config_through(tunnel.local_endpoint())
                    .await,
                "the tunnel reaches the database container",
            );
            config.tls.mode = mode;
            let session = ok(
                driver.open(&config, &database.secrets()).await,
                "connects through the tunnel",
            );
            ok(Box::new(session).close().await, "closes the session");
            tunnel.close().await;
        }
    }
    let tunnel = bastion.open(AuthMethod::Password, secrets, target).await;
    let mut config = ok(
        database
            .connection_config_through(tunnel.local_endpoint())
            .await,
        "the tunnel reaches the database container",
    );
    config.tls.mode = TlsMode::Required;
    let dropped = ok(
        driver.open(&config, &database.secrets()).await,
        "connects through the tunnel",
    );
    drop(dropped);
    drop(tunnel);
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut after = aborted_clients(database).await;
    while after == before && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(100)).await;
        after = aborted_clients(database).await;
    }
    // The dropped session is the last one, so the closed ones are counted by now.
    assert_eq!(
        after,
        before + 1,
        "{}: only the dropped session is an aborted client",
        database.image()
    );
}

fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what}: {error}"),
    }
}
