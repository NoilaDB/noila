//! Starting, using and removing one test server.

use std::collections::HashMap;
use std::fmt;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::Arc;
use std::time::{Duration, Instant};

use noila_core::{
    ConnectionConfig, Endpoint, Secret, SecretBundle, ServerFlavor, TlsConfig, TlsMode,
};
use testcontainers::bollard::models::{HostConfig, PortBinding};
use testcontainers::core::{ContainerPort, ExecCommand, ExecResult, Mount};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, CopyTargetOptions, GenericImage, ImageExt};
use tokio::net::TcpStream;

use crate::guard::{self, Registration};
use crate::tls::{CA_FILE, CERT_FILE, KEY_FILE};
use crate::{
    HarnessError, Refusal, ServerImage, ServerTls, ensure_harness_endpoint, generator, handshake,
};

/// The label on every container the harness creates (rule R3). Its value is `harness`.
pub const LABEL: &str = "noila-test";
const LABEL_VALUE: &str = "harness";

/// The address the harness publishes the server's port on, and the only host it accepts.
pub(crate) const LOOPBACK: &str = "127.0.0.1";
/// The server's port inside the container.
const SERVER_PORT: u16 = 3306;
/// The server's data directory. A tmpfs is mounted there, so the container creates no Docker volume.
const DATA_DIR: &str = "/var/lib/mysql";
/// The client option file with the root password, readable only by root in the container.
const OPTION_FILE: &str = "/noila/client.cnf";
const SEED_FILE: &str = "/noila/noila_fixture.sql";
const MARIADB_SEED_FILE: &str = "/noila/noila_fixture_mariadb.sql";
const SEED: &str = include_str!("../sql/noila_fixture.sql");
const MARIADB_SEED: &str = include_str!("../sql/noila_fixture_mariadb.sql");

/// Options of every client run, after the option file: TCP inside the container, UTF-8, tab-separated output.
const CLIENT_OPTIONS: [&str; 6] = [
    "--protocol=TCP",
    "--host=127.0.0.1",
    "--port=3306",
    "--default-character-set=utf8mb4",
    "--batch",
    "--skip-column-names",
];
/// How long a server may take to start. On the maintainer's machine the whole suite, five servers starting at once and
/// four of them loading 1,000,000 rows, takes about 13 s; the limit leaves room for slower machines.
const READY_TIMEOUT: Duration = Duration::from_secs(180);
const POLL_INTERVAL: Duration = Duration::from_millis(500);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// How many lines of each log stream an error shows.
const LOG_LINES: usize = 30;

/// A MySQL or MariaDB server in a container that this process created, with `noila_fixture` loaded.
///
/// Dropping it removes the container, as [`TestServer::stop`] does; `stop` also reports errors.
pub struct TestServer {
    inner: Arc<Inner>,
}

/// The state behind a [`TestServer`]. The endpoint registry holds a weak reference to it (`guard.rs`).
pub(crate) struct Inner {
    image: ServerImage,
    name: String,
    endpoint: Endpoint,
    password: Secret,
    version_text: String,
    // Declared before `container`, so the endpoint is unregistered before the container is removed.
    registration: Registration,
    container: ContainerAsync<GenericImage>,
}

impl TestServer {
    /// Starts `image` in a new container with the image's own TLS setup ([`ServerTls::ImageDefault`]), waits until
    /// it accepts connections and loads `noila_fixture`. See [`TestServer::start_with`].
    ///
    /// # Errors
    ///
    /// The errors of [`TestServer::start_with`].
    pub async fn start(image: ServerImage) -> Result<Self, HarnessError> {
        Self::start_with(image, ServerTls::ImageDefault).await
    }

    /// Starts `image` in a new container with the TLS setup `tls`, waits until it accepts connections and loads
    /// `noila_fixture`.
    ///
    /// The container is labeled [`LABEL`], keeps its data in memory, publishes the server's port on
    /// `127.0.0.1` only, and has a random root password that exists only in this process and in the container.
    ///
    /// # Errors
    ///
    /// [`HarnessError::Docker`] if Docker is not running or the image is missing and cannot be pulled,
    /// [`HarnessError::NotReady`] with the end of the container's log if the server did not start, and
    /// [`HarnessError::Client`] if the fixture did not load.
    pub async fn start_with(image: ServerImage, tls: ServerTls<'_>) -> Result<Self, HarnessError> {
        let password = random_hex(32)?;
        let name = format!("{LABEL}-{}-{}", image.slug(), random_hex(4)?);
        let option_file = format!("[client]\nuser=root\npassword={password}\n");
        let mut request = GenericImage::new(image.repository(), image.tag())
            .with_label(LABEL, LABEL_VALUE)
            .with_container_name(name.clone())
            .with_env_var(image.root_password_variable(), password.clone())
            .with_mount(Mount::tmpfs_mount(DATA_DIR))
            .with_copy_to(
                CopyTargetOptions::new(OPTION_FILE).with_mode(0o600),
                option_file.into_bytes(),
            )
            .with_copy_to(SEED_FILE, SEED.as_bytes().to_vec())
            .with_host_config_modifier(publish_on_loopback_only);
        if image.flavor() == ServerFlavor::MariaDb {
            request = request.with_copy_to(MARIADB_SEED_FILE, MARIADB_SEED.as_bytes().to_vec());
        }
        let server_options: Vec<String> = match tls {
            ServerTls::ImageDefault => Vec::new(),
            ServerTls::Off => image
                .tls_off_options()
                .iter()
                .map(|option| (*option).to_owned())
                .collect(),
            ServerTls::Certificates(certificates) => {
                // Readable by everyone in the container: the server runs as its own user, and the files belong to
                // root. The key is a throwaway test key.
                for (path, bytes) in certificates.server_files() {
                    request =
                        request.with_copy_to(CopyTargetOptions::new(path).with_mode(0o644), bytes);
                }
                vec![
                    format!("--ssl-ca={CA_FILE}"),
                    format!("--ssl-cert={CERT_FILE}"),
                    format!("--ssl-key={KEY_FILE}"),
                ]
            }
        };
        // The official images pass arguments that start with `-` on to the server.
        let request = request.with_cmd(server_options);
        // From here on, an error drops `container`, which removes it.
        let container = request.start().await?;
        let port = container
            .get_host_port_ipv4(ContainerPort::Tcp(SERVER_PORT))
            .await?;
        wait_until_ready(&container, image).await?;
        run_client(
            &container,
            image,
            &["--execute", &format!("source {SEED_FILE}")],
        )
        .await?;
        if image.flavor() == ServerFlavor::MariaDb {
            run_client(
                &container,
                image,
                &["--execute", &format!("source {MARIADB_SEED_FILE}")],
            )
            .await?;
        }
        let version_text = run_client(&container, image, &["--execute", "SELECT VERSION()"])
            .await?
            .trim()
            .to_owned();
        let endpoint = Endpoint {
            host: LOOPBACK.to_owned(),
            port,
        };
        let inner = Arc::new_cyclic(|weak| Inner {
            image,
            name,
            endpoint,
            password: Secret::new(password),
            version_text,
            registration: guard::register(port, weak.clone()),
            container,
        });
        Ok(Self { inner })
    }

    /// The server image.
    pub fn image(&self) -> ServerImage {
        self.inner.image
    }

    /// The container's name: `noila-test-<server>-<random>`.
    pub fn container_name(&self) -> &str {
        &self.inner.name
    }

    /// The container's id.
    pub fn container_id(&self) -> &str {
        self.inner.container.id()
    }

    /// The server's `SELECT VERSION()`, read once it was ready.
    pub fn version_text(&self) -> &str {
        &self.inner.version_text
    }

    /// The endpoint on `127.0.0.1` that the server's port is published on. To connect, use
    /// [`TestServer::connection_config`], which checks it first.
    pub fn endpoint(&self) -> &Endpoint {
        &self.inner.endpoint
    }

    /// The configuration for connecting to this server as `root`, with TLS preferred and no default database.
    ///
    /// # Errors
    ///
    /// The errors of [`ensure_harness_endpoint`], which runs first.
    pub async fn connection_config(&self) -> Result<ConnectionConfig, HarnessError> {
        ensure_harness_endpoint(&self.inner.endpoint).await?;
        Ok(ConnectionConfig {
            dial: self.inner.endpoint.clone(),
            server_host: LOOPBACK.to_owned(),
            user: "root".to_owned(),
            database: None,
            tls: TlsConfig {
                mode: TlsMode::Preferred,
                ca_file: None,
                client_cert_file: None,
            },
            connect_timeout: Duration::from_secs(10),
        })
    }

    /// The server's address on Docker's default bridge network, where the SSH server of the harness reaches it
    /// ([`TestSshServer::start_forwarding_to`]). Tests never connect to it directly: they connect through a tunnel,
    /// with [`TestServer::connection_config_through`].
    ///
    /// [`TestSshServer::start_forwarding_to`]: crate::TestSshServer::start_forwarding_to
    ///
    /// # Errors
    ///
    /// [`HarnessError::Docker`] if Docker does not report the address.
    pub async fn network_endpoint(&self) -> Result<Endpoint, HarnessError> {
        let address = self.inner.container.get_bridge_ip_address().await?;
        Ok(Endpoint {
            host: address.to_string(),
            port: SERVER_PORT,
        })
    }

    /// Like [`TestServer::connection_config`], but connecting to `local`, the local end of a tunnel, after
    /// checking that it reaches this server's container: the host must be `127.0.0.1`, and a connection to it must
    /// show up in this container's process list (R3).
    ///
    /// # Errors
    ///
    /// [`HarnessError::Refused`] if `local` is not on `127.0.0.1` or does not reach this container, and the errors
    /// of [`TestServer::connection_config`].
    pub async fn connection_config_through(
        &self,
        local: &Endpoint,
    ) -> Result<ConnectionConfig, HarnessError> {
        if local.host != LOOPBACK {
            return Err(guard::refused(local, Refusal::NotLoopback));
        }
        self.inner.prove_reached_through(local).await?;
        Ok(ConnectionConfig {
            dial: local.clone(),
            ..self.connection_config().await?
        })
    }

    /// The root password, for [`TestServer::connection_config`].
    pub fn secrets(&self) -> SecretBundle {
        SecretBundle {
            password: Some(self.inner.password.clone()),
            client_key_pem: None,
        }
    }

    /// Runs SQL as `root` with the server's own command-line client inside the container, and returns its
    /// output: one line per row, values separated by tabs, special characters escaped, no column names.
    ///
    /// # Errors
    ///
    /// [`HarnessError::Client`] with the client's error message if the SQL fails.
    pub async fn query(&self, sql: &str) -> Result<String, HarnessError> {
        self.inner.query(sql).await
    }

    /// Replaces `noila_fixture.big_rows` with `rows` generated rows, `id` 1 to `rows`; 1,000,000 is the size that
    /// MASTER.md §11.2 asks for. Columns: `id`, `n`, `label`, `amount`, `created_at`, and `note`, NULL in every
    /// tenth row.
    ///
    /// # Errors
    ///
    /// [`HarnessError::InvalidArgument`] for 0 rows or more than 10,000,000, and the errors of
    /// [`TestServer::query`].
    pub async fn generate_rows(&self, rows: u64) -> Result<(), HarnessError> {
        let sql = generator::sql(rows)?;
        self.inner.query(&sql).await.map(drop)
    }

    /// Unregisters the endpoint and removes the container.
    ///
    /// # Errors
    ///
    /// [`HarnessError::Docker`] if the container could not be removed, and [`HarnessError::InUse`] if an
    /// endpoint check still runs; then the container is removed when that check ends.
    pub async fn stop(self) -> Result<(), HarnessError> {
        let inner = Arc::try_unwrap(self.inner).map_err(|_| HarnessError::InUse)?;
        let Inner {
            registration,
            container,
            ..
        } = inner;
        drop(registration);
        container.rm().await?;
        Ok(())
    }
}

impl fmt::Debug for TestServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TestServer")
            .field("image", &self.inner.image)
            .field("container", &self.inner.name)
            .field("endpoint", &self.inner.endpoint)
            .finish_non_exhaustive()
    }
}

impl Inner {
    async fn query(&self, sql: &str) -> Result<String, HarnessError> {
        run_client(&self.container, self.image, &["--execute", sql]).await
    }

    /// Proves that `endpoint` reaches this container: opens a TCP connection, reads the handshake's connection id,
    /// and asks the server inside the container whether that connection is waiting to log in. The harness never
    /// answers the handshake.
    pub(crate) async fn prove_reached_through(
        &self,
        endpoint: &Endpoint,
    ) -> Result<(), HarnessError> {
        let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, endpoint.port);
        let mut stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(address))
            .await
            .map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    format!("connecting to {address}"),
                )
            })??;
        let handshake =
            handshake::read(&mut stream)
                .await
                .map_err(|reason| HarnessError::Handshake {
                    endpoint: address.to_string(),
                    reason,
                })?;
        let waiting = self
            .query(&format!(
                "SELECT COUNT(*) FROM information_schema.PROCESSLIST \
                 WHERE ID = {} AND USER = 'unauthenticated user'",
                handshake.connection_id
            ))
            .await?;
        drop(stream);
        if waiting.trim() == "1" {
            Ok(())
        } else {
            Err(guard::refused(endpoint, Refusal::NotThisContainer))
        }
    }
}

/// Publishes the server's port on `127.0.0.1` only, on a port Docker picks; `testcontainers` would publish every
/// exposed port on all addresses.
fn publish_on_loopback_only(host_config: &mut HostConfig) {
    host_config.publish_all_ports = Some(false);
    host_config.port_bindings = Some(HashMap::from([(
        format!("{SERVER_PORT}/tcp"),
        Some(vec![PortBinding {
            host_ip: Some(LOOPBACK.to_owned()),
            host_port: Some(String::new()),
        }]),
    )]));
}

/// Waits until the server accepts a TCP login inside the container. The image's first start runs a temporary
/// server without networking, so this succeeds only once the real server runs.
async fn wait_until_ready(
    container: &ContainerAsync<GenericImage>,
    image: ServerImage,
) -> Result<(), HarnessError> {
    let deadline = Instant::now() + READY_TIMEOUT;
    loop {
        if !container.is_running().await? {
            return Err(not_ready(container, image, "the container stopped".to_owned()).await);
        }
        let error = match run_client(
            container,
            image,
            &["--connect-timeout=2", "--execute", "SELECT 1"],
        )
        .await
        {
            Ok(_) => return Ok(()),
            Err(error) => error,
        };
        if Instant::now() >= deadline {
            let reason = format!(
                "no login after {} s; the last attempt: {error}",
                READY_TIMEOUT.as_secs()
            );
            return Err(not_ready(container, image, reason).await);
        }
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

async fn not_ready(
    container: &ContainerAsync<GenericImage>,
    image: ServerImage,
    reason: String,
) -> HarnessError {
    let mut log = String::new();
    for (stream, bytes) in [
        ("stdout", container.stdout_to_vec().await),
        ("stderr", container.stderr_to_vec().await),
    ] {
        match bytes {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                let lines: Vec<&str> = text.lines().collect();
                log.push_str(&format!(
                    "--- the last lines of the container's {stream}:\n"
                ));
                for line in &lines[lines.len().saturating_sub(LOG_LINES)..] {
                    log.push_str(line);
                    log.push('\n');
                }
            }
            Err(error) => log.push_str(&format!(
                "--- the container's {stream} could not be read: {error}\n"
            )),
        }
    }
    HarnessError::NotReady { image, reason, log }
}

/// Runs the image's command-line client in the container with the root option file and `arguments`.
async fn run_client(
    container: &ContainerAsync<GenericImage>,
    image: ServerImage,
    arguments: &[&str],
) -> Result<String, HarnessError> {
    let mut command = vec![
        image.client().to_owned(),
        format!("--defaults-extra-file={OPTION_FILE}"),
    ];
    command.extend(
        CLIENT_OPTIONS
            .iter()
            .chain(image.client_options())
            .chain(arguments)
            .map(|argument| (*argument).to_owned()),
    );
    let mut exec = container.exec(ExecCommand::new(command)).await?;
    // The streams are buffered without a limit by testcontainers, so reading one after the other cannot block.
    let stdout = exec.stdout_to_vec().await?;
    let stderr = exec.stderr_to_vec().await?;
    let client_error = |status: String| HarnessError::Client {
        client: image.client(),
        status,
        stderr: String::from_utf8_lossy(&stderr).trim().to_owned(),
    };
    match exit_code(&exec).await? {
        Some(0) => String::from_utf8(stdout)
            .map_err(|_| client_error("0, but its output is not UTF-8".to_owned())),
        Some(code) => Err(client_error(format!("code {code}"))),
        None => Err(client_error("no exit code".to_owned())),
    }
}

/// Docker sets the exit code shortly after the output ends.
pub(crate) async fn exit_code(exec: &ExecResult) -> Result<Option<i64>, HarnessError> {
    for _ in 0..100 {
        if let Some(code) = exec.exit_code().await? {
            return Ok(Some(code));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Ok(None)
}

/// A random password for a test account: 32 random bytes from the operating system, as 64 lowercase hex digits.
///
/// # Errors
///
/// [`HarnessError::Random`] if the operating system gives no random numbers.
pub fn random_password() -> Result<Secret, HarnessError> {
    random_hex(32).map(Secret::new)
}

/// `bytes` random bytes from the operating system, as lowercase hex.
pub(crate) fn random_hex(bytes: usize) -> Result<String, HarnessError> {
    let mut buffer = vec![0_u8; bytes];
    getrandom::fill(&mut buffer).map_err(|error| HarnessError::Random(error.to_string()))?;
    Ok(buffer.iter().map(|byte| format!("{byte:02x}")).collect())
}
