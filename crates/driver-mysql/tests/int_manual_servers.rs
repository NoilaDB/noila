//! The servers of `pnpm manual:servers` (ADR-0027), connected to as the manual test script tells the maintainer:
//! as `root` with TLS checked against the written CA file, as `noila_x509` with the written client certificate and
//! key, and through the SSH server with the written key, to the address that the report names. `kill` ends the
//! connections, and the files go away with the servers.
//!
//! It needs Docker, so `pnpm check` compiles and ignores it; `pnpm check:int` runs it.

use std::time::Duration;

use noila_core::{DbError, DbSession, Endpoint, Secret, SecretBundle, TlsMode};
use noila_driver_mysql::{MySqlDriver, MySqlSession};
use noila_ssh::{AuthMethod, KnownHosts, SshConfig, SshSecrets, Tunnel};
use noila_test_support::{ManualServer, ManualServers, ServerImage, X509_USER, files};

fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what}: {error}"),
    }
}

async fn databases(session: &mut MySqlSession) -> Result<Vec<String>, DbError> {
    Ok(session
        .list_databases()
        .await?
        .into_iter()
        .map(|database| database.name)
        .collect())
}

/// A root session on `manual`, with TLS checked against the written CA file where the server has TLS.
async fn root_session(
    driver: &MySqlDriver,
    servers: &ManualServers,
    manual: &ManualServer,
) -> MySqlSession {
    let server = manual.server();
    let mut config = ok(server.connection_config().await, "the connection settings");
    if manual.tls() {
        config.tls.mode = TlsMode::VerifyCa;
        config.tls.ca_file = Some(servers.file(files::CA));
    } else {
        config.tls.mode = TlsMode::Required;
        match driver.open(&config, &server.secrets()).await {
            Err(DbError::Tls { message }) => {
                assert_eq!(message, "the server does not support TLS");
            }
            other => panic!(
                "{}: expected a TLS refusal, got {:?}",
                server.image(),
                other.map(|_| ())
            ),
        }
        config.tls.mode = TlsMode::Preferred;
    }
    ok(
        driver.open(&config, &server.secrets()).await,
        &format!("{} as root", server.image()),
    )
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn the_manual_test_servers_work_as_the_report_says() {
    let parent = ok(tempfile::tempdir(), "a temporary directory");
    let dir = parent.path().join("manual-servers");
    let servers = ok(
        ManualServers::start(dir.clone()).await,
        "the manual test servers start",
    );
    let images: Vec<ServerImage> = servers
        .servers()
        .iter()
        .map(|manual| manual.server().image())
        .collect();
    assert_eq!(images, ServerImage::ALL);
    let report = ok(servers.report().await, "the report");
    for manual in servers.servers() {
        let server = manual.server();
        for expected in [
            format!("port {}", server.endpoint().port),
            format!("host {}, port 3306", manual.network_endpoint().host),
        ] {
            assert!(
                report.contains(&expected),
                "{expected} is not in:\n{report}"
            );
        }
    }
    for name in [
        files::CA,
        files::OTHER_CA,
        files::CLIENT_CERT,
        files::CLIENT_KEY,
        files::SSH_KEY,
        files::SSH_KEY_ENCRYPTED,
    ] {
        assert!(servers.file(name).is_file(), "{name} was not written");
    }
    let driver = MySqlDriver::new();

    // Each server, as root: both databases, and no other client.
    let mut sessions = Vec::new();
    for manual in servers.servers() {
        let mut session = root_session(&driver, &servers, manual).await;
        let names = ok(databases(&mut session).await, "the databases");
        for expected in ["noila_fixture", "noila_manual", "noila_meta"] {
            assert!(
                names.iter().any(|name| name == expected),
                "{expected} is not in {names:?}"
            );
        }
        sessions.push(session);
    }
    for (image, ids) in ok(servers.clients().await, "the clients") {
        assert_eq!(ids.len(), 1, "{image}: {ids:?}");
    }

    // The rows of v0.3's script: the picture everywhere, the large table on MySQL 8.4, and `people` and `change`.
    for manual in servers.servers() {
        let picture = ok(
            manual
                .server()
                .query("SELECT HEX(LEFT(picture, 4)) FROM noila_manual.documents WHERE id = 1")
                .await,
            "the picture",
        );
        assert_eq!(
            picture.trim(),
            "89504E47",
            "{} has no PNG",
            manual.server().image()
        );
    }
    let big_rows = ok(
        servers.servers()[1]
            .server()
            .query("SELECT COUNT(*) FROM noila_fixture.big_rows")
            .await,
        "the large table",
    );
    assert_eq!(big_rows.trim(), "1000000");
    let people = ok(servers.people().await, "people");
    assert_eq!(people.lines().count(), 10, "{people}");
    assert!(people.contains("3\tDilnoza\tdilnoza@example.com\t300.25"));
    ok(servers.change_person(3).await, "change");
    let people = ok(servers.people().await, "people after the change");
    assert!(
        people.contains("3\tDilnoza\tdilnoza@example.com\t301.25"),
        "{people}"
    );

    // The client certificate account, with the written files, where the server has TLS.
    let client_key = ok(
        std::fs::read_to_string(servers.file(files::CLIENT_KEY)),
        "the client key",
    );
    for manual in servers.servers().iter().filter(|manual| manual.tls()) {
        let server = manual.server();
        let mut config = ok(server.connection_config().await, "the connection settings");
        config.user = X509_USER.to_owned();
        config.tls.mode = TlsMode::VerifyCa;
        config.tls.ca_file = Some(servers.file(files::CA));
        let without = SecretBundle {
            password: Some(servers.x509_password()),
            client_key_pem: None,
        };
        match driver.open(&config, &without).await {
            Err(DbError::Authentication(error)) => assert_eq!(error.code, "1045", "{error:?}"),
            other => panic!(
                "{}: expected a refusal without the certificate, got {:?}",
                server.image(),
                other.map(|_| ())
            ),
        }
        config.tls.client_cert_file = Some(servers.file(files::CLIENT_CERT));
        let with = SecretBundle {
            password: Some(servers.x509_password()),
            client_key_pem: Some(Secret::new(client_key.clone())),
        };
        let session = ok(
            driver.open(&config, &with).await,
            &format!("{} as {X509_USER}", server.image()),
        );
        ok(Box::new(session).close().await, "closes the session");
    }

    // `kill` ends the root sessions; each finds out on its next command.
    for (image, count) in ok(servers.kill_clients().await, "kill") {
        assert_eq!(count, 1, "{image}");
    }
    for mut session in sessions {
        match databases(&mut session).await {
            Err(error) => assert!(error.ends_session(), "{error:?}"),
            Ok(names) => panic!("the killed session still answers: {names:?}"),
        }
    }
    let aborted = ok(servers.aborted_clients().await, "Aborted_clients");
    assert_eq!(aborted.len(), 4);

    // Through the SSH server, with the written encrypted key, to the address the report names.
    let ssh = servers.ssh();
    let endpoint = ok(ssh.endpoint().await, "the SSH endpoint");
    let known_dir = ok(tempfile::tempdir(), "a temporary directory");
    let lines: String = ok(ssh.host_public_keys().await, "the host keys")
        .iter()
        .map(|key| format!("[127.0.0.1]:{} {key}\n", endpoint.port))
        .collect();
    let known_hosts_file = known_dir.path().join("known_hosts");
    ok(
        std::fs::write(&known_hosts_file, lines),
        "writes known_hosts",
    );
    let key = SshSecrets {
        private_key: Some(Secret::new(ok(
            std::fs::read_to_string(servers.file(files::SSH_KEY_ENCRYPTED)),
            "the SSH key",
        ))),
        passphrase: Some(servers.ssh_passphrase()),
        ..SshSecrets::default()
    };
    let Some(target) = servers.servers().last() else {
        panic!("no servers");
    };
    let config = SshConfig::new(
        endpoint.clone(),
        ssh.user(),
        AuthMethod::PrivateKey,
        Duration::from_secs(30),
    );
    let network: Endpoint = target.network_endpoint().clone();
    let tunnel = ok(
        Tunnel::open(&config, &key, &KnownHosts::new(known_hosts_file), &network).await,
        "the tunnel opens",
    );
    let mut through = ok(
        target
            .server()
            .connection_config_through(tunnel.local_endpoint())
            .await,
        "the tunnel reaches the server",
    );
    through.tls.mode = TlsMode::Preferred;
    let mut session = ok(
        driver.open(&through, &target.server().secrets()).await,
        "connects through the tunnel",
    );
    ok(
        databases(&mut session).await,
        "the databases through the tunnel",
    );
    ok(Box::new(session).close().await, "closes the session");
    tunnel.close().await;

    // `hostkey` changes every fingerprint.
    let before = ok(ssh.host_key_fingerprints().await, "the fingerprints");
    let after = ok(servers.replace_host_keys().await, "new host keys");
    assert_eq!(before.len(), after.len());
    for (key_type, fingerprint) in &after {
        assert!(
            !before.iter().any(|(_, old)| old == fingerprint),
            "{key_type} kept {fingerprint}"
        );
    }

    ok(servers.stop().await, "the servers and files are removed");
    assert!(!dir.exists(), "{} is still there", dir.display());
}
