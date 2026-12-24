//! The test servers of the manual test scripts (Checkpoint D, `docs/manual-tests/`, ADR-0027). `pnpm
//! manual:servers` starts them for the maintainer, who connects to them from the installed Noila:
//!
//! - MySQL 8.0, MySQL 8.4 and MariaDB 11.8 with TLS from throwaway test certificates, and MariaDB 10.11 without TLS;
//! - on each, `noila_fixture` and `noila_meta`, whose objects fill every folder of the object tree, and on the three
//!   with TLS the account `noila_x509`, which signs in only with the client certificate;
//! - on each, `noila_manual`, whose rows the script of v0.3 edits, copies and looks at; and on MySQL 8.4
//!   `noila_fixture.big_rows` with 1,000,000 rows;
//! - an OpenSSH server that forwards to the four, at their addresses on Docker's bridge network;
//! - the certificate and key files in a directory of their own, which [`ManualServers::stop`] removes.
//!
//! The containers are the harness's own, labeled `noila-test`, and publish their ports on `127.0.0.1` only (R3). Every
//! password is random and made for one run.

use std::fmt;
use std::path::{Path, PathBuf};

use noila_core::{Endpoint, Secret};

use crate::server::random_hex;
use crate::{
    HarnessError, ServerImage, ServerTls, TestCertificates, TestKey, TestServer, TestSshServer,
};

/// One object of every kind, from the metadata tests.
const NOILA_META: &str = include_str!("../../driver-mysql/tests/sql/noila_meta.sql");

/// The tables that the script of v0.3 edits, copies and looks at.
const NOILA_MANUAL: &str = include_str!("../sql/noila_manual.sql");

/// The image in `noila_manual.documents`: the app's own icon.
const PICTURE: &[u8] = include_bytes!("../../../apps/desktop/src-tauri/icons/128x128.png");

/// The server with the large table, and the one that [`ManualServers::people`] and [`ManualServers::change_person`]
/// use.
const MAIN: ServerImage = ServerImage::MySql84;

/// The rows of the large table (MASTER.md §11.2).
const BIG_ROWS: u64 = 1_000_000;

/// The account that signs in only with the client certificate.
pub const X509_USER: &str = "noila_x509";

/// The files that [`ManualServers`] writes, by name.
pub mod files {
    /// The CA that signed the servers' certificates and the client certificate.
    pub const CA: &str = "ca.pem";
    /// A CA that signed nothing, to be refused.
    pub const OTHER_CA: &str = "other-ca.pem";
    /// The client certificate of [`X509_USER`](super::X509_USER).
    pub const CLIENT_CERT: &str = "client-cert.pem";
    /// The client certificate's private key.
    pub const CLIENT_KEY: &str = "client-key.pem";
    /// An Ed25519 key without a passphrase that the SSH server accepts.
    pub const SSH_KEY: &str = "ssh-ed25519";
    /// An Ed25519 key with the passphrase of [`ManualServers::ssh_passphrase`](super::ManualServers::ssh_passphrase).
    pub const SSH_KEY_ENCRYPTED: &str = "ssh-ed25519-encrypted";
}

/// `<repository>/target/manual-servers`, where `pnpm manual:servers` writes its files.
pub fn manual_dir() -> PathBuf {
    // The repository is two levels up from this crate; the path is shown to the maintainer, so it has no `..`.
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest
        .ancestors()
        .nth(2)
        .unwrap_or(manifest)
        .join("target")
        .join("manual-servers")
}

/// A database server of [`ManualServers`].
pub struct ManualServer {
    server: TestServer,
    tls: bool,
    /// Where the SSH server reaches it.
    network: Endpoint,
}

impl ManualServer {
    /// The running server, for tests.
    pub fn server(&self) -> &TestServer {
        &self.server
    }

    /// Whether it has TLS with the test certificates.
    pub fn tls(&self) -> bool {
        self.tls
    }

    /// Its address on Docker's bridge network, which a connection through the SSH server uses as its host.
    pub fn network_endpoint(&self) -> &Endpoint {
        &self.network
    }
}

/// The servers and files of a manual test run. Dropping it removes the containers; [`ManualServers::stop`] also
/// removes the files and reports errors.
pub struct ManualServers {
    servers: Vec<ManualServer>,
    ssh: TestSshServer,
    x509_password: Secret,
    dir: PathBuf,
    // Removes its own temporary directory when dropped; the copies in `dir` are removed by `stop`.
    _certificates: TestCertificates,
}

impl ManualServers {
    /// Starts the four servers and the SSH server, loads the databases, creates the accounts, and writes the files
    /// into `dir`, which it empties first.
    ///
    /// # Errors
    ///
    /// The errors of [`TestServer::start_with`], [`TestServer::query`] and [`TestSshServer::start_forwarding_to`],
    /// and [`HarnessError::Io`] if a file cannot be written.
    pub async fn start(dir: PathBuf) -> Result<Self, HarnessError> {
        let certificates = TestCertificates::generate()?;
        let with_tls = ServerTls::Certificates(&certificates);
        let (mysql_80, mysql_84, mariadb_1011, mariadb_118) = tokio::try_join!(
            TestServer::start_with(ServerImage::MySql80, with_tls),
            TestServer::start_with(ServerImage::MySql84, with_tls),
            TestServer::start_with(ServerImage::MariaDb1011, ServerTls::Off),
            TestServer::start_with(ServerImage::MariaDb118, with_tls),
        )?;
        let x509_password = Secret::new(random_hex(16)?);
        let mut servers = Vec::with_capacity(4);
        for (server, tls) in [
            (mysql_80, true),
            (mysql_84, true),
            (mariadb_1011, false),
            (mariadb_118, true),
        ] {
            server.query(NOILA_META).await?;
            server.query(NOILA_MANUAL).await?;
            let picture: String = PICTURE.iter().map(|byte| format!("{byte:02X}")).collect();
            server
                .query(&format!(
                    "UPDATE noila_manual.documents SET picture = X'{picture}' WHERE id = 1"
                ))
                .await?;
            if server.image() == MAIN {
                server.generate_rows(BIG_ROWS).await?;
            }
            if tls {
                server
                    .query(&format!(
                        "CREATE USER '{X509_USER}'@'%' IDENTIFIED BY '{}' REQUIRE X509; \
                         GRANT SELECT, SHOW VIEW ON noila_fixture.* TO '{X509_USER}'@'%'",
                        x509_password.expose()
                    ))
                    .await?;
            }
            let network = server.network_endpoint().await?;
            servers.push(ManualServer {
                server,
                tls,
                network,
            });
        }
        let targets: Vec<&TestServer> = servers.iter().map(|manual| &manual.server).collect();
        let ssh = TestSshServer::start_forwarding_to(&targets).await?;

        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        std::fs::create_dir_all(&dir)?;
        std::fs::copy(certificates.ca_file(), dir.join(files::CA))?;
        std::fs::copy(certificates.other_ca_file(), dir.join(files::OTHER_CA))?;
        std::fs::copy(
            certificates.client_cert_file(),
            dir.join(files::CLIENT_CERT),
        )?;
        std::fs::write(
            dir.join(files::CLIENT_KEY),
            certificates.client_key_pem().expose(),
        )?;
        for (key, name) in [
            (TestKey::Ed25519, files::SSH_KEY),
            (TestKey::Ed25519Encrypted, files::SSH_KEY_ENCRYPTED),
        ] {
            std::fs::write(dir.join(name), ssh.private_key(key).await?.expose())?;
        }
        Ok(Self {
            servers,
            ssh,
            x509_password,
            dir,
            _certificates: certificates,
        })
    }

    /// The database servers: MySQL 8.0, MySQL 8.4, MariaDB 10.11 and MariaDB 11.8, in that order.
    pub fn servers(&self) -> &[ManualServer] {
        &self.servers
    }

    /// The SSH server, for tests.
    pub fn ssh(&self) -> &TestSshServer {
        &self.ssh
    }

    /// The password of [`X509_USER`].
    pub fn x509_password(&self) -> Secret {
        self.x509_password.clone()
    }

    /// The passphrase of [`files::SSH_KEY_ENCRYPTED`].
    pub fn ssh_passphrase(&self) -> Secret {
        self.ssh.passphrase()
    }

    /// The path of one of the [`files`].
    pub fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// What the maintainer needs to connect: every server's address, account and password, the SSH server's, and
    /// the files.
    ///
    /// # Errors
    ///
    /// The errors of [`TestSshServer::endpoint`] and [`TestSshServer::host_key_fingerprints`].
    pub async fn report(&self) -> Result<String, HarnessError> {
        let mut lines = vec![
            "Database servers (host 127.0.0.1, user root):".to_owned(),
            String::new(),
        ];
        for manual in &self.servers {
            let tls = if manual.tls {
                "TLS with ca.pem"
            } else {
                "no TLS"
            };
            lines.push(format!(
                "  {:<16} port {:<5}  {tls:<15} root password {}",
                manual.server.image().to_string(),
                manual.server.endpoint().port,
                expose_password(&manual.server.secrets().password),
            ));
        }
        lines.push(String::new());
        lines.push(format!(
            "  On the three with TLS, the user {X509_USER} signs in only with {} and {}; its password is {}.",
            files::CLIENT_CERT,
            files::CLIENT_KEY,
            self.x509_password.expose()
        ));
        let ssh = self.ssh.endpoint().await?;
        lines.push(String::new());
        lines.push(format!(
            "SSH server ({}): host 127.0.0.1, port {}, user {}, password {}",
            self.ssh.openssh_version(),
            ssh.port,
            self.ssh.user(),
            self.ssh.password().expose()
        ));
        lines.push(format!(
            "  Keys: {} (no passphrase) and {} (passphrase {}).",
            files::SSH_KEY,
            files::SSH_KEY_ENCRYPTED,
            self.ssh.passphrase().expose()
        ));
        lines.push("  Host key fingerprints:".to_owned());
        for (key_type, fingerprint) in self.ssh.host_key_fingerprints().await? {
            lines.push(format!("    {key_type:<8} {fingerprint}"));
        }
        lines.push(
            "  Through the SSH server, each database server's host and port are its address on Docker's network:"
                .to_owned(),
        );
        for manual in &self.servers {
            lines.push(format!(
                "    {:<16} host {}, port {}",
                manual.server.image().to_string(),
                manual.network.host,
                manual.network.port
            ));
        }
        lines.push(String::new());
        lines.push(format!("Files: {}", self.dir.display()));
        lines.push(format!(
            "  {}, {} (a CA that signed nothing), {}, {}, {}, {}",
            files::CA,
            files::OTHER_CA,
            files::CLIENT_CERT,
            files::CLIENT_KEY,
            files::SSH_KEY,
            files::SSH_KEY_ENCRYPTED
        ));
        Ok(lines.join("\n"))
    }

    /// The IDs of the client connections on each server: those of `root` and [`X509_USER`], except the query's own.
    ///
    /// # Errors
    ///
    /// The errors of [`TestServer::query`].
    pub async fn clients(&self) -> Result<Vec<(ServerImage, Vec<String>)>, HarnessError> {
        let mut found = Vec::with_capacity(self.servers.len());
        for manual in &self.servers {
            let output = manual
                .server
                .query(&format!(
                    "SELECT ID FROM information_schema.PROCESSLIST \
                     WHERE USER IN ('root', '{X509_USER}') AND ID <> CONNECTION_ID() ORDER BY ID"
                ))
                .await?;
            found.push((
                manual.server.image(),
                output.lines().map(str::to_owned).collect(),
            ));
        }
        Ok(found)
    }

    /// Ends every client connection, as a server restart would, and returns how many each server had.
    ///
    /// # Errors
    ///
    /// The errors of [`TestServer::query`], except for a connection that ended by itself in the meantime.
    pub async fn kill_clients(&self) -> Result<Vec<(ServerImage, usize)>, HarnessError> {
        let mut killed = Vec::with_capacity(self.servers.len());
        for ((image, ids), manual) in self.clients().await?.into_iter().zip(&self.servers) {
            let mut count = 0;
            for id in &ids {
                match manual.server.query(&format!("KILL {id}")).await {
                    Ok(_) => count += 1,
                    // ER_NO_SUCH_THREAD: it has gone already.
                    Err(HarnessError::Client { stderr, .. }) if stderr.contains("1094") => {}
                    Err(error) => return Err(error),
                }
            }
            killed.push((image, count));
        }
        Ok(killed)
    }

    /// Each server's count of clients that went away without closing their connection.
    ///
    /// # Errors
    ///
    /// The errors of [`TestServer::query`], and [`HarnessError::InvalidArgument`] for an unexpected answer.
    pub async fn aborted_clients(&self) -> Result<Vec<(ServerImage, u64)>, HarnessError> {
        let mut counts = Vec::with_capacity(self.servers.len());
        for manual in &self.servers {
            let output = manual
                .server
                .query("SHOW GLOBAL STATUS LIKE 'Aborted_clients'")
                .await?;
            let count = output
                .trim()
                .split('\t')
                .nth(1)
                .and_then(|value| value.parse().ok())
                .ok_or_else(|| {
                    HarnessError::InvalidArgument(format!("Aborted_clients: {output:?}"))
                })?;
            counts.push((manual.server.image(), count));
        }
        Ok(counts)
    }

    /// The server that the script of v0.3 uses most, MySQL 8.4.
    fn main_server(&self) -> Result<&TestServer, HarnessError> {
        self.servers
            .iter()
            .map(ManualServer::server)
            .find(|server| server.image() == MAIN)
            .ok_or_else(|| HarnessError::InvalidArgument(format!("{MAIN} is not running")))
    }

    /// The root password of MySQL 8.4.
    ///
    /// # Errors
    ///
    /// [`HarnessError::InvalidArgument`] if the server is not running or has no password.
    pub fn main_password(&self) -> Result<Secret, HarnessError> {
        self.main_server()?
            .secrets()
            .password
            .ok_or_else(|| HarnessError::InvalidArgument(format!("{MAIN} has no password")))
    }

    /// The rows of `noila_manual.people` on MySQL 8.4 as another connection sees them, one line each: only what was
    /// committed.
    ///
    /// # Errors
    ///
    /// The errors of [`TestServer::query`].
    pub async fn people(&self) -> Result<String, HarnessError> {
        self.main_server()?
            .query("SELECT id, name, email, balance, note FROM noila_manual.people ORDER BY id")
            .await
    }

    /// Adds 1 to the balance of a person on MySQL 8.4, as another user would while Noila shows the row. Waits, and
    /// fails after 5 seconds, if a transaction in Noila holds the row.
    ///
    /// # Errors
    ///
    /// The errors of [`TestServer::query`].
    pub async fn change_person(&self, id: u32) -> Result<(), HarnessError> {
        self.main_server()?
            .query(&format!(
                "SET SESSION innodb_lock_wait_timeout = 5; \
                 UPDATE noila_manual.people SET balance = balance + 1 WHERE id = {id}"
            ))
            .await
            .map(drop)
    }

    /// Gives the SSH server new host keys, and returns their fingerprints.
    ///
    /// # Errors
    ///
    /// The errors of [`TestSshServer::replace_host_keys`] and [`TestSshServer::host_key_fingerprints`].
    pub async fn replace_host_keys(&self) -> Result<Vec<(String, String)>, HarnessError> {
        self.ssh.replace_host_keys().await?;
        self.ssh.host_key_fingerprints().await
    }

    /// Freezes the SSH server: its tunnels stop answering without closing.
    ///
    /// # Errors
    ///
    /// The errors of [`TestSshServer::pause`].
    pub async fn pause_ssh(&self) -> Result<(), HarnessError> {
        self.ssh.pause().await
    }

    /// Lets the frozen SSH server run again.
    ///
    /// # Errors
    ///
    /// The errors of [`TestSshServer::unpause`].
    pub async fn resume_ssh(&self) -> Result<(), HarnessError> {
        self.ssh.unpause().await
    }

    /// Removes the containers and the files.
    ///
    /// # Errors
    ///
    /// The first error of removing a container or the directory; the rest are still removed.
    pub async fn stop(self) -> Result<(), HarnessError> {
        let Self {
            servers, ssh, dir, ..
        } = self;
        let mut result = ssh.stop().await;
        for manual in servers {
            let stopped = manual.server.stop().await;
            if result.is_ok() {
                result = stopped;
            }
        }
        let removed = std::fs::remove_dir_all(&dir).map_err(HarnessError::from);
        result.and(removed)
    }
}

impl fmt::Debug for ManualServers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ManualServers")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

fn expose_password(password: &Option<Secret>) -> &str {
    password.as_ref().map_or("", Secret::expose)
}
