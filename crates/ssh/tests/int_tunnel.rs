//! Integration tests of SSH tunnels (T2.6) against an OpenSSH server in a `noila-test` container: password and key
//! authentication, an unknown host key, a changed host key, forwarding, keepalives and closing.
//!
//! They need Docker, so `pnpm check` compiles and ignores them; `pnpm check:int` runs them.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use noila_core::{Endpoint, Secret};
use noila_ssh::{AuthMethod, KnownHosts, SshConfig, SshError, SshSecrets, Tunnel};
use noila_test_support::{TestKey, TestSshServer, TestTarget};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

struct Setup {
    server: TestSshServer,
    endpoint: Endpoint,
    dir: TempDir,
}

impl Setup {
    async fn start() -> Self {
        let server = ok(TestSshServer::start().await, "the SSH server starts");
        let endpoint = ok(server.endpoint().await, "the harness endpoint");
        Self {
            server,
            endpoint,
            dir: ok(tempfile::tempdir(), "a temporary directory"),
        }
    }

    fn own_file(&self) -> PathBuf {
        self.dir.path().join("app").join("known_hosts")
    }

    fn user_file(&self) -> PathBuf {
        self.dir.path().join("user_known_hosts")
    }

    /// The app's own file, and a user file that may not exist.
    fn known_hosts(&self) -> KnownHosts {
        KnownHosts::new(self.own_file()).with_read_only(self.user_file())
    }

    /// `known_hosts` lines for the server's current host keys, read in its container.
    async fn host_key_lines(&self) -> String {
        ok(self.server.host_public_keys().await, "the host keys")
            .iter()
            .map(|key| format!("[127.0.0.1]:{} {key}\n", self.endpoint.port))
            .collect()
    }

    /// Records the server's host keys in the user's file, as OpenSSH would have.
    async fn trust_in_user_file(&self) {
        ok(
            fs::write(self.user_file(), self.host_key_lines().await),
            "writes",
        );
    }

    fn config(&self, auth: AuthMethod) -> SshConfig {
        SshConfig::new(
            self.endpoint.clone(),
            self.server.user(),
            auth,
            Duration::from_secs(30),
        )
    }

    fn password(&self) -> SshSecrets {
        SshSecrets {
            password: Some(self.server.password()),
            ..SshSecrets::default()
        }
    }

    async fn key(&self, key: TestKey, passphrase: Option<Secret>) -> SshSecrets {
        SshSecrets {
            private_key: Some(ok(self.server.private_key(key).await, "the key")),
            passphrase,
            ..SshSecrets::default()
        }
    }

    async fn open(&self, auth: AuthMethod, secrets: &SshSecrets) -> Result<Tunnel, SshError> {
        Tunnel::open(
            &self.config(auth),
            secrets,
            &self.known_hosts(),
            &TestTarget::Echo.endpoint(),
        )
        .await
    }

    async fn stop(self) {
        ok(self.server.stop().await, "the container is removed");
    }
}

/// Sends `len` bytes through the tunnel to the echo service while reading them back, and checks them.
async fn echo(tunnel: &Tunnel, len: usize) {
    let local = tunnel.local_endpoint();
    assert_eq!(local.host, "127.0.0.1");
    let stream = ok(
        TcpStream::connect((local.host.as_str(), local.port)).await,
        "the local port accepts",
    );
    let (mut reader, mut writer) = stream.into_split();
    let data = pattern(len);
    let sent = data.clone();
    let writing = tokio::spawn(async move {
        ok(writer.write_all(&sent).await, "writes");
        ok(writer.shutdown().await, "ends the stream");
    });
    let mut received = Vec::with_capacity(len);
    let read =
        tokio::time::timeout(Duration::from_secs(60), reader.read_to_end(&mut received)).await;
    ok(ok(read, "the echo ends in time"), "reads");
    ok(writing.await, "the writer ends");
    assert_eq!(received.len(), data.len(), "every byte comes back");
    assert!(received == data, "the bytes come back unchanged");
}

/// The value of `result`, or a panic that names `what`: `expect` outside test functions is denied by clippy.
fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what}: {error}"),
    }
}

/// Bytes that do not repeat in short cycles (xorshift).
fn pattern(len: usize) -> Vec<u8> {
    let mut state: u32 = 0x9e37_79b9;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state.to_le_bytes()[0]
        })
        .collect()
}

async fn eventually(what: &str, mut check: impl AsyncFnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !check().await {
        assert!(Instant::now() < deadline, "timed out waiting until {what}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn an_unknown_host_key_shows_its_fingerprint_and_is_asked_for_once() {
    let setup = Setup::start().await;
    let error = setup
        .open(AuthMethod::Password, &setup.password())
        .await
        .expect_err("an unknown key is not accepted");
    assert_eq!(error.code(), "SSH_HOST_KEY_UNKNOWN");
    let SshError::HostKeyUnknown { key, other_types } = error else {
        unreachable!()
    };
    assert!(other_types.is_empty());
    assert_eq!(key.host, "127.0.0.1");
    assert_eq!(key.port, setup.endpoint.port);
    assert_eq!(key.key_type, "ssh-ed25519", "Ed25519 is asked for first");
    // The fingerprint is the one that OpenSSH shows for the server's key.
    let fingerprints = setup
        .server
        .host_key_fingerprints()
        .await
        .expect("ssh-keygen -l");
    assert!(
        fingerprints.contains(&("ED25519".to_owned(), key.fingerprint.clone())),
        "{} is not among {fingerprints:?}",
        key.fingerprint
    );
    assert!(
        !setup.own_file().exists(),
        "nothing is recorded before the user trusts it"
    );
    assert_eq!(
        setup.server.open_sessions().await.expect("ps"),
        0,
        "no login happened"
    );

    setup.known_hosts().trust(&key).expect("the user trusts it");
    let recorded = fs::read_to_string(setup.own_file()).expect("the app's file");
    assert_eq!(
        recorded,
        format!("[127.0.0.1]:{} {}\n", setup.endpoint.port, key.public_key)
    );

    // Asked once: later connections, with new handles on the same files, accept it.
    for _ in 0..2 {
        let tunnel = setup
            .open(AuthMethod::Password, &setup.password())
            .await
            .expect("the trusted key is accepted");
        assert_eq!(tunnel.host_key(), &*key);
        echo(&tunnel, 1024).await;
        tunnel.close().await;
    }
    assert_eq!(
        fs::read_to_string(setup.own_file()).expect("readable"),
        recorded,
        "nothing more is written"
    );
    setup.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn a_changed_host_key_blocks_the_connection_and_cannot_be_trusted() {
    let setup = Setup::start().await;
    let SshError::HostKeyUnknown { key, .. } = setup
        .open(AuthMethod::Password, &setup.password())
        .await
        .expect_err("unknown at first")
    else {
        panic!("expected an unknown key")
    };
    setup.known_hosts().trust(&key).expect("trusted");
    let before = setup
        .open(AuthMethod::Password, &setup.password())
        .await
        .expect("the trusted key is accepted");

    setup
        .server
        .replace_host_keys()
        .await
        .expect("new host keys");
    let error = setup
        .open(AuthMethod::Password, &setup.password())
        .await
        .expect_err("a changed key blocks");
    assert_eq!(error.code(), "SSH_HOST_KEY_CHANGED");
    let SshError::HostKeyChanged {
        key: changed,
        known,
    } = &error
    else {
        unreachable!()
    };
    assert_ne!(changed.fingerprint, key.fingerprint);
    assert_eq!(known.len(), 1);
    assert_eq!(known[0].file, setup.own_file());
    assert_eq!(known[0].line, 1);
    assert_eq!(known[0].fingerprint, key.fingerprint);
    let message = error.to_string();
    assert!(message.contains(&changed.fingerprint), "{message}");
    assert!(message.contains("known_hosts:1"), "{message}");
    assert_eq!(
        setup.server.open_sessions().await.expect("ps"),
        1,
        "only the earlier tunnel's"
    );

    let recorded = fs::read_to_string(setup.own_file()).expect("readable");
    assert_eq!(
        setup
            .known_hosts()
            .trust(changed)
            .expect_err("refused")
            .code(),
        "SSH_HOST_KEY_CHANGED"
    );
    assert_eq!(
        fs::read_to_string(setup.own_file()).expect("readable"),
        recorded
    );
    // The tunnel opened before the change keeps working.
    echo(&before, 1024).await;
    before.close().await;
    setup.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn the_users_openssh_file_is_read_hashed_and_never_written() {
    let setup = Setup::start().await;
    let hashed = setup
        .server
        .hash_known_hosts(&setup.host_key_lines().await)
        .await
        .expect("ssh-keygen -H");
    assert!(
        hashed.lines().all(|line| line.starts_with("|1|")),
        "{hashed}"
    );
    fs::write(setup.user_file(), &hashed).expect("writes");
    let tunnel = setup
        .open(AuthMethod::Password, &setup.password())
        .await
        .expect("a key known to OpenSSH is accepted");
    echo(&tunnel, 1024).await;
    tunnel.close().await;
    assert!(!setup.own_file().exists(), "the app's file is not needed");

    setup
        .server
        .replace_host_keys()
        .await
        .expect("new host keys");
    let error = setup
        .open(AuthMethod::Password, &setup.password())
        .await
        .expect_err("a changed key blocks");
    let SshError::HostKeyChanged { known, .. } = &error else {
        panic!("expected a changed key, got {error:?}")
    };
    assert!(known.iter().all(|entry| entry.file == setup.user_file()));
    assert_eq!(
        fs::read_to_string(setup.user_file()).expect("readable"),
        hashed
    );
    assert!(!setup.own_file().exists());

    // A key that the user's file revokes is refused too.
    let revoked: String = setup
        .server
        .host_public_keys()
        .await
        .expect("the host keys")
        .iter()
        .map(|key| format!("@revoked * {key}\n"))
        .collect();
    fs::write(setup.user_file(), revoked).expect("writes");
    assert_eq!(
        setup
            .open(AuthMethod::Password, &setup.password())
            .await
            .expect_err("revoked")
            .code(),
        "SSH_HOST_KEY_REVOKED"
    );
    setup.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn password_authentication_forwards_large_and_parallel_streams() {
    let setup = Setup::start().await;
    setup.trust_in_user_file().await;
    let wrong = SshSecrets {
        password: Some(Secret::new("not-the-password")),
        ..SshSecrets::default()
    };
    let error = setup
        .open(AuthMethod::Password, &wrong)
        .await
        .expect_err("a wrong password is refused");
    assert_eq!(error.code(), "SSH_AUTHENTICATION_FAILED");
    assert!(!error.to_string().contains("not-the-password"));
    let SshError::AuthenticationFailed { user, methods } = &error else {
        unreachable!()
    };
    assert_eq!(user, "noila");
    assert!(methods.contains(&"publickey".to_owned()), "{methods:?}");

    let tunnel = setup
        .open(AuthMethod::Password, &setup.password())
        .await
        .expect("the password is accepted");
    echo(&tunnel, 8 * 1024 * 1024).await;
    // A driver uses a second connection to cancel a query, so several run at once.
    tokio::join!(
        echo(&tunnel, 1024 * 1024),
        echo(&tunnel, 1024 * 1024),
        echo(&tunnel, 1024 * 1024)
    );
    assert!(tunnel.forward_error().is_none());
    assert!(tunnel.closed_reason().is_none());
    tunnel.close().await;
    setup.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn key_authentication_works_with_each_key_format_and_passphrase() {
    let setup = Setup::start().await;
    setup.trust_in_user_file().await;
    let passphrase = setup.server.passphrase();
    for (key, passphrase) in [
        (TestKey::Ed25519, None),
        (TestKey::Ed25519Encrypted, Some(passphrase.clone())),
        (TestKey::RsaPem, None),
        (TestKey::RsaPemEncrypted, Some(passphrase.clone())),
        (TestKey::RsaPkcs8Encrypted, Some(passphrase.clone())),
        (TestKey::EcdsaP256, None),
    ] {
        let tunnel = setup
            .open(AuthMethod::PrivateKey, &setup.key(key, passphrase).await)
            .await
            .unwrap_or_else(|error| panic!("{key:?} is accepted: {error}"));
        echo(&tunnel, 64 * 1024).await;
        tunnel.close().await;
    }

    for key in [
        TestKey::Ed25519Encrypted,
        TestKey::RsaPemEncrypted,
        TestKey::RsaPkcs8Encrypted,
    ] {
        let error = setup
            .open(AuthMethod::PrivateKey, &setup.key(key, None).await)
            .await
            .expect_err("an encrypted key needs its passphrase");
        assert_eq!(error, SshError::KeyPassphraseRequired, "{key:?}");
        let error = setup
            .open(
                AuthMethod::PrivateKey,
                &setup.key(key, Some(Secret::new("wrong passphrase"))).await,
            )
            .await
            .expect_err("a wrong passphrase is refused");
        assert_eq!(error, SshError::KeyPassphraseWrong, "{key:?}");
    }
    let error = setup
        .open(
            AuthMethod::PrivateKey,
            &setup.key(TestKey::Unauthorized, None).await,
        )
        .await
        .expect_err("a key the server does not know is refused");
    assert_eq!(error.code(), "SSH_AUTHENTICATION_FAILED");
    setup.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn refused_forwarding_is_reported() {
    let setup = Setup::start().await;
    setup.trust_in_user_file().await;
    for (target, reason) in [
        (TestTarget::Forbidden, "does not allow forwarding there"),
        (TestTarget::Closed, "could not connect to it"),
    ] {
        let tunnel = Tunnel::open(
            &setup.config(AuthMethod::Password),
            &setup.password(),
            &setup.known_hosts(),
            &target.endpoint(),
        )
        .await
        .expect("the tunnel opens; forwarding is tried per connection");
        let local = tunnel.local_endpoint().clone();
        let mut stream = TcpStream::connect((local.host.as_str(), local.port))
            .await
            .expect("the local port accepts");
        let mut buffer = [0_u8; 16];
        let read = tokio::time::timeout(Duration::from_secs(20), stream.read(&mut buffer))
            .await
            .expect("the connection ends in time");
        assert!(
            matches!(read, Ok(0) | Err(_)),
            "the connection is closed: {read:?}"
        );
        let error = tunnel.forward_error().expect("the refusal is kept");
        assert_eq!(error.code(), "SSH_FORWARDING_FAILED");
        let SshError::ForwardingFailed {
            target: shown,
            reason: shown_reason,
        } = &error
        else {
            unreachable!()
        };
        assert_eq!(shown, &format!("127.0.0.1:{}", target.endpoint().port));
        assert!(shown_reason.contains(reason), "{target:?}: {shown_reason}");
        assert!(
            tunnel.closed_reason().is_none(),
            "the SSH connection stays open"
        );
        tunnel.close().await;
    }
    setup.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn closing_or_dropping_the_tunnel_ends_the_port_and_the_session() {
    let setup = Setup::start().await;
    setup.trust_in_user_file().await;
    let tunnel = setup
        .open(AuthMethod::Password, &setup.password())
        .await
        .expect("opens");
    let local = tunnel.local_endpoint().clone();
    echo(&tunnel, 1024).await;
    assert_eq!(setup.server.open_sessions().await.expect("ps"), 1);
    tunnel.close().await;
    assert!(
        TcpStream::connect((local.host.as_str(), local.port))
            .await
            .is_err(),
        "the local port is closed"
    );
    eventually("the server ends the session", async || {
        setup.server.open_sessions().await.expect("ps") == 0
    })
    .await;

    // Closing the tunnel does not wait for long for a client that keeps its connection open, and then ends it.
    let tunnel = setup
        .open(AuthMethod::Password, &setup.password())
        .await
        .expect("opens");
    let local = tunnel.local_endpoint().clone();
    let mut open_stream = TcpStream::connect((local.host.as_str(), local.port))
        .await
        .expect("connects");
    open_stream.write_all(b"ping").await.expect("writes");
    let mut answer = [0_u8; 4];
    open_stream
        .read_exact(&mut answer)
        .await
        .expect("the echo answers");
    let started = Instant::now();
    tunnel.close().await;
    let waited = started.elapsed();
    assert!(waited < Duration::from_millis(2500), "closed in {waited:?}");
    let mut rest = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(5), open_stream.read_to_end(&mut rest))
        .await
        .expect("the open connection ends with the tunnel");
    eventually("the server ends the session", async || {
        setup.server.open_sessions().await.expect("ps") == 0
    })
    .await;

    let tunnel = setup
        .open(AuthMethod::Password, &setup.password())
        .await
        .expect("opens");
    let local = tunnel.local_endpoint().clone();
    // A connection that is open when the tunnel goes.
    let mut open_stream = TcpStream::connect((local.host.as_str(), local.port))
        .await
        .expect("connects");
    open_stream.write_all(b"ping").await.expect("writes");
    eventually("the session is open", async || {
        setup.server.open_sessions().await.expect("ps") == 1
    })
    .await;
    drop(tunnel);
    eventually("the local port closes", async || {
        TcpStream::connect((local.host.as_str(), local.port))
            .await
            .is_err()
    })
    .await;
    let mut rest = Vec::new();
    // Ends with the end of the stream or an error; either way it ends.
    let _ = tokio::time::timeout(Duration::from_secs(20), open_stream.read_to_end(&mut rest))
        .await
        .expect("the open connection ends in time");
    eventually("the server ends the session", async || {
        setup.server.open_sessions().await.expect("ps") == 0
    })
    .await;
    setup.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn keepalives_notice_a_server_that_stopped_answering() {
    let setup = Setup::start().await;
    setup.trust_in_user_file().await;
    let mut config = setup.config(AuthMethod::Password);
    config.keepalive_interval = Duration::from_secs(1);
    config.keepalive_max = 2;
    let tunnel = Tunnel::open(
        &config,
        &setup.password(),
        &setup.known_hosts(),
        &TestTarget::Echo.endpoint(),
    )
    .await
    .expect("opens");
    let local = tunnel.local_endpoint().clone();
    // An idle tunnel stays open while the server answers keepalives.
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(tunnel.closed_reason().is_none());
    echo(&tunnel, 1024).await;

    setup.server.pause().await.expect("pauses");
    let started = Instant::now();
    let reason = tokio::time::timeout(Duration::from_secs(20), tunnel.closed())
        .await
        .expect("the tunnel notices in time");
    let waited = started.elapsed();
    setup.server.unpause().await.expect("unpauses");
    assert_eq!(reason.code(), "SSH_CONNECTION_LOST");
    assert!(reason.to_string().contains("keepalives"), "{reason}");
    assert!(
        waited >= Duration::from_secs(2),
        "not before the keepalives ran out: {waited:?}"
    );
    assert_eq!(tunnel.closed_reason(), Some(reason));
    eventually("the local port closes", async || {
        TcpStream::connect((local.host.as_str(), local.port))
            .await
            .is_err()
    })
    .await;
    drop(tunnel);
    setup.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn an_unreachable_or_silent_server_fails_in_time() {
    let setup = Setup::start().await;
    setup.trust_in_user_file().await;
    // `.invalid` never resolves (RFC 2606), so nothing is contacted.
    let mut config = setup.config(AuthMethod::Password);
    config.server.host = "noila-test.invalid".to_owned();
    let error = Tunnel::open(
        &config,
        &setup.password(),
        &setup.known_hosts(),
        &TestTarget::Echo.endpoint(),
    )
    .await
    .expect_err("does not resolve");
    assert_eq!(error.code(), "SSH_UNREACHABLE", "{error}");

    setup.server.pause().await.expect("pauses");
    let mut config = setup.config(AuthMethod::Password);
    config.connect_timeout = Duration::from_secs(3);
    let started = Instant::now();
    let error = Tunnel::open(
        &config,
        &setup.password(),
        &setup.known_hosts(),
        &TestTarget::Echo.endpoint(),
    )
    .await
    .expect_err("a silent server times out");
    let waited = started.elapsed();
    setup.server.unpause().await.expect("unpauses");
    assert_eq!(error.code(), "SSH_TIMEOUT", "{error}");
    assert!(waited < Duration::from_secs(10), "{waited:?}");
    setup.stop().await;
}
