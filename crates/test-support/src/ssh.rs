//! An SSH server in a container, for the SSH tunnel tests (T2.6, ADR-0022).
//!
//! The image is built from `docker/sshd`: Alpine with OpenSSH, the user `noila`, and an echo service on the
//! container's own `127.0.0.1:7`, reachable only through a tunnel. Rule R3 holds as for the database servers: the
//! container carries the label `noila-test`, publishes port 22 on `127.0.0.1` only, and a test reaches it only
//! through [`TestSshServer::endpoint`], which proves that the port reaches this container.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use noila_core::{Endpoint, Secret};
use testcontainers::bollard::models::{HostConfig, PortBinding};
use testcontainers::core::{BuildImageOptions, ContainerPort, ExecCommand};
use testcontainers::runners::{AsyncBuilder, AsyncRunner};
use testcontainers::{ContainerAsync, GenericBuildableImage, GenericImage, ImageExt};
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;
use tokio::sync::OnceCell;

use crate::server::{LABEL, LOOPBACK, exit_code, random_hex};
use crate::{HarnessError, Refusal, TestServer};

const DOCKERFILE: &str = include_str!("../docker/sshd/Dockerfile");
const ENTRYPOINT: &str = include_str!("../docker/sshd/entrypoint.sh");
const IMAGE_NAME: &str = "noila-test-sshd";
const LABEL_VALUE: &str = "harness";
const SSH_PORT: u16 = 22;
/// The user that tests log in as.
const USER: &str = "noila";
const KEYS_DIR: &str = "/noila/keys";
const READY_TIMEOUT: Duration = Duration::from_secs(60);
const POLL_INTERVAL: Duration = Duration::from_millis(250);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// The image is built once per process; [`OnceCell`] makes parallel tests wait for the first build.
static IMAGE: OnceCell<GenericImage> = OnceCell::const_new();
/// The running SSH servers of this process, by the port they publish on `127.0.0.1`.
static SERVERS: Mutex<BTreeMap<u16, Weak<Inner>>> = Mutex::new(BTreeMap::new());

/// A private key that [`TestSshServer`] made with `ssh-keygen` in its container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestKey {
    /// Ed25519 in OpenSSH format, not encrypted.
    Ed25519,
    /// Ed25519 in OpenSSH format, encrypted with [`TestSshServer::passphrase`].
    Ed25519Encrypted,
    /// RSA (3072 bits) in PEM format (PKCS#1), not encrypted.
    RsaPem,
    /// RSA (3072 bits) in PEM format (PKCS#1), encrypted with [`TestSshServer::passphrase`] (AES-128-CBC).
    RsaPemEncrypted,
    /// RSA (3072 bits) in PKCS#8 format, encrypted with [`TestSshServer::passphrase`].
    RsaPkcs8Encrypted,
    /// ECDSA on NIST P-256 in OpenSSH format, not encrypted.
    EcdsaP256,
    /// Ed25519 that the server does not accept.
    Unauthorized,
}

impl TestKey {
    /// Every key.
    pub const ALL: [Self; 7] = [
        Self::Ed25519,
        Self::Ed25519Encrypted,
        Self::RsaPem,
        Self::RsaPemEncrypted,
        Self::RsaPkcs8Encrypted,
        Self::EcdsaP256,
        Self::Unauthorized,
    ];

    fn file(self) -> &'static str {
        match self {
            Self::Ed25519 => "ed25519",
            Self::Ed25519Encrypted => "ed25519_encrypted",
            Self::RsaPem => "rsa_pem",
            Self::RsaPemEncrypted => "rsa_pem_encrypted",
            Self::RsaPkcs8Encrypted => "rsa_pkcs8_encrypted",
            Self::EcdsaP256 => "ecdsa_p256",
            Self::Unauthorized => "unauthorized",
        }
    }

    /// The `ssh-keygen` options that make the key, besides the file and the passphrase.
    fn options(self) -> &'static [&'static str] {
        match self {
            Self::Ed25519 | Self::Ed25519Encrypted | Self::Unauthorized => &["-t", "ed25519"],
            Self::RsaPem | Self::RsaPemEncrypted => &["-t", "rsa", "-b", "3072", "-m", "PEM"],
            Self::RsaPkcs8Encrypted => &["-t", "rsa", "-b", "3072", "-m", "PKCS8"],
            Self::EcdsaP256 => &["-t", "ecdsa", "-b", "256"],
        }
    }

    fn encrypted(self) -> bool {
        matches!(
            self,
            Self::Ed25519Encrypted | Self::RsaPemEncrypted | Self::RsaPkcs8Encrypted
        )
    }
}

/// A forwarding target inside the SSH server's container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestTarget {
    /// `127.0.0.1:7`, a service that echoes what it receives.
    Echo,
    /// `127.0.0.1:8`: the server allows forwarding there, but nothing listens.
    Closed,
    /// `127.0.0.1:22`: the server refuses to forward there.
    Forbidden,
}

impl TestTarget {
    /// The target as the SSH server sees it.
    pub fn endpoint(self) -> Endpoint {
        let port = match self {
            Self::Echo => 7,
            Self::Closed => 8,
            Self::Forbidden => 22,
        };
        Endpoint {
            host: LOOPBACK.to_owned(),
            port,
        }
    }
}

/// An OpenSSH server in a container that this process created.
///
/// Dropping it removes the container, as [`TestSshServer::stop`] does.
pub struct TestSshServer {
    inner: Arc<Inner>,
}

struct Inner {
    name: String,
    endpoint: Endpoint,
    /// The end of the server's version line, which proves that a port reaches this container.
    mark: String,
    password: Secret,
    passphrase: Secret,
    openssh_version: String,
    // Declared before `container`, so the endpoint is unregistered before the container is removed.
    registration: Registration,
    container: ContainerAsync<GenericImage>,
}

struct Registration {
    port: u16,
}

impl Drop for Registration {
    fn drop(&mut self) {
        lock(&SERVERS).remove(&self.port);
    }
}

impl TestSshServer {
    /// Builds the image if this process has not yet, starts a container, waits until the server answers, and
    /// makes the test keys ([`TestKey`]).
    ///
    /// The container is labeled [`LABEL`](crate::LABEL) and publishes port 22 on `127.0.0.1` only. The user's
    /// password and the keys' passphrase are random, and exist only in this process and in the container.
    ///
    /// # Errors
    ///
    /// [`HarnessError::Docker`] if Docker is not running or the image cannot be built, [`HarnessError::SshServer`]
    /// if the server did not start or a key could not be made.
    pub async fn start() -> Result<Self, HarnessError> {
        Self::start_forwarding_to(&[]).await
    }

    /// Like [`TestSshServer::start`], and the server also forwards to these test servers, at their addresses on
    /// Docker's bridge network ([`TestServer::network_endpoint`]). Forwarding stays refused to every other target,
    /// so a tunnel through this server reaches only containers of the harness (R3).
    ///
    /// # Errors
    ///
    /// The errors of [`TestSshServer::start`] and of [`TestServer::network_endpoint`].
    pub async fn start_forwarding_to(servers: &[&TestServer]) -> Result<Self, HarnessError> {
        let mut targets = Vec::with_capacity(servers.len());
        for server in servers {
            let endpoint = server.network_endpoint().await?;
            targets.push(permit_open(&endpoint));
        }
        let image = IMAGE.get_or_try_init(build_image).await?.clone();
        let password = random_hex(32)?;
        let passphrase = random_hex(16)?;
        let mark = format!("{LABEL}-{}", random_hex(8)?);
        let name = format!("{LABEL}-sshd-{}", random_hex(4)?);
        let container = image
            .with_label(LABEL, LABEL_VALUE)
            .with_container_name(name.clone())
            .with_env_var("NOILA_SSH_PASSWORD", password.clone())
            .with_env_var("NOILA_SSH_MARK", mark.clone())
            .with_env_var("NOILA_SSH_PERMIT_OPEN", targets.join(" "))
            .with_host_config_modifier(publish_on_loopback_only)
            .start()
            .await?;
        let port = container
            .get_host_port_ipv4(ContainerPort::Tcp(SSH_PORT))
            .await?;
        let endpoint = Endpoint {
            host: LOOPBACK.to_owned(),
            port,
        };
        let banner = wait_until_ready(&container, &endpoint).await?;
        let openssh_version = banner
            .strip_prefix("SSH-2.0-")
            .and_then(|rest| rest.split(' ').next())
            .unwrap_or_default()
            .to_owned();
        make_keys(&container, &passphrase).await?;
        let inner = Arc::new_cyclic(|weak| Inner {
            name,
            endpoint,
            mark,
            password: Secret::new(password),
            passphrase: Secret::new(passphrase),
            openssh_version,
            registration: register(port, weak.clone()),
            container,
        });
        Ok(Self { inner })
    }

    /// The container's name: `noila-test-sshd-<random>`.
    pub fn container_name(&self) -> &str {
        &self.inner.name
    }

    /// The container's id.
    pub fn container_id(&self) -> &str {
        self.inner.container.id()
    }

    /// The server's OpenSSH version, as its version line names it, such as `OpenSSH_10.2`.
    pub fn openssh_version(&self) -> &str {
        &self.inner.openssh_version
    }

    /// The endpoint on `127.0.0.1` that port 22 is published on, after [`ensure_harness_ssh_endpoint`] has
    /// checked it.
    ///
    /// # Errors
    ///
    /// The errors of [`ensure_harness_ssh_endpoint`].
    pub async fn endpoint(&self) -> Result<Endpoint, HarnessError> {
        ensure_harness_ssh_endpoint(&self.inner.endpoint).await?;
        Ok(self.inner.endpoint.clone())
    }

    /// The user that tests log in as.
    pub fn user(&self) -> &'static str {
        USER
    }

    /// The user's password.
    pub fn password(&self) -> Secret {
        self.inner.password.clone()
    }

    /// The passphrase of the encrypted keys.
    pub fn passphrase(&self) -> Secret {
        self.inner.passphrase.clone()
    }

    /// The private key `key`, as `ssh-keygen` wrote it.
    ///
    /// # Errors
    ///
    /// [`HarnessError::SshServer`] if the file cannot be read.
    pub async fn private_key(&self, key: TestKey) -> Result<Secret, HarnessError> {
        let text = run(
            &self.inner.container,
            &["cat", &format!("{KEYS_DIR}/{}", key.file())],
        )
        .await?;
        Ok(Secret::new(text))
    }

    /// The server's host keys in OpenSSH format, `<type> <Base64>`, one per type.
    ///
    /// # Errors
    ///
    /// [`HarnessError::SshServer`] if the files cannot be read.
    pub async fn host_public_keys(&self) -> Result<Vec<String>, HarnessError> {
        let text = run(
            &self.inner.container,
            &["sh", "-c", "cat /etc/ssh/ssh_host_*_key.pub"],
        )
        .await?;
        Ok(text
            .lines()
            .filter_map(|line| {
                let mut fields = line.split_whitespace();
                Some(format!("{} {}", fields.next()?, fields.next()?))
            })
            .collect())
    }

    /// The SHA-256 fingerprints of the server's host keys, as `ssh-keygen -l` shows them in the container: the
    /// key type in capitals, such as `ED25519`, and `SHA256:…`.
    ///
    /// # Errors
    ///
    /// [`HarnessError::SshServer`] if `ssh-keygen` fails.
    pub async fn host_key_fingerprints(&self) -> Result<Vec<(String, String)>, HarnessError> {
        let text = run(
            &self.inner.container,
            &[
                "sh",
                "-c",
                "for f in /etc/ssh/ssh_host_*_key.pub; do ssh-keygen -l -E sha256 -f \"$f\"; done",
            ],
        )
        .await?;
        // Each line: bits, fingerprint, comment, and the type in parentheses.
        Ok(text
            .lines()
            .filter_map(|line| {
                let fields: Vec<&str> = line.split_whitespace().collect();
                let fingerprint = (*fields.get(1)?).to_owned();
                let key_type = fields.last()?.trim_matches(|c| c == '(' || c == ')');
                Some((key_type.to_owned(), fingerprint))
            })
            .collect())
    }

    /// Replaces the server's host keys with new ones and makes it load them, as when a server is reinstalled or
    /// someone else answers in its place. Existing connections stay.
    ///
    /// # Errors
    ///
    /// [`HarnessError::SshServer`] if a command fails or the server does not answer again in time.
    pub async fn replace_host_keys(&self) -> Result<(), HarnessError> {
        run(
            &self.inner.container,
            &[
                "sh",
                "-c",
                "rm /etc/ssh/ssh_host_*_key /etc/ssh/ssh_host_*_key.pub && ssh-keygen -A && kill -HUP 1",
            ],
        )
        .await?;
        // sshd starts itself again on SIGHUP; wait until it answers.
        wait_until_ready(&self.inner.container, &self.inner.endpoint)
            .await
            .map(drop)
    }

    /// `known_hosts` lines hashed by OpenSSH: writes `text` to a file in the container, runs `ssh-keygen -H` on
    /// it, and returns the result.
    ///
    /// # Errors
    ///
    /// [`HarnessError::SshServer`] if `ssh-keygen` fails.
    pub async fn hash_known_hosts(&self, text: &str) -> Result<String, HarnessError> {
        let file = format!("/tmp/known_hosts_{}", random_hex(4)?);
        run(
            &self.inner.container,
            &[
                "sh",
                "-c",
                &format!(
                    "printf '%s' \"$0\" > {file} && ssh-keygen -H -f {file} >/dev/null 2>&1 && cat {file} && rm -f {file} {file}.old"
                ),
                text,
            ],
        )
        .await
    }

    /// The number of logged-in SSH connections of the test user that the server holds open: each has a privileged
    /// process named `sshd-session: noila [postauth]` (OpenSSH 9.8 and later) or `sshd: noila [priv]` (earlier).
    ///
    /// # Errors
    ///
    /// [`HarnessError::SshServer`] if `ps` fails.
    pub async fn open_sessions(&self) -> Result<usize, HarnessError> {
        let text = run(&self.inner.container, &["ps", "-o", "args"]).await?;
        Ok(text
            .lines()
            .map(str::trim)
            .filter(|line| {
                (line.starts_with(&format!("sshd-session: {USER} "))
                    || line.starts_with(&format!("sshd: {USER} ")))
                    && (line.ends_with("[postauth]") || line.ends_with("[priv]"))
            })
            .count())
    }

    /// Freezes the container, so the server stops answering without closing anything.
    ///
    /// # Errors
    ///
    /// [`HarnessError::Docker`] if Docker refuses.
    pub async fn pause(&self) -> Result<(), HarnessError> {
        Ok(self.inner.container.pause().await?)
    }

    /// Lets a frozen container run again.
    ///
    /// # Errors
    ///
    /// [`HarnessError::Docker`] if Docker refuses.
    pub async fn unpause(&self) -> Result<(), HarnessError> {
        Ok(self.inner.container.unpause().await?)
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

impl fmt::Debug for TestSshServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TestSshServer")
            .field("container", &self.inner.name)
            .field("endpoint", &self.inner.endpoint)
            .finish_non_exhaustive()
    }
}

/// Checks that `endpoint` belongs to an SSH server that this process started and still runs, and that it reaches
/// that server's container. [`TestSshServer::endpoint`] calls it.
///
/// It refuses, in this order:
/// - a host other than `127.0.0.1`;
/// - a port that no running [`TestSshServer`] of this process publishes;
/// - a port whose version line does not end with that container's random mark.
///
/// # Errors
///
/// [`HarnessError::Refused`] with the [`Refusal`], and [`HarnessError::Io`] if the port does not answer.
pub async fn ensure_harness_ssh_endpoint(endpoint: &Endpoint) -> Result<(), HarnessError> {
    if endpoint.host != LOOPBACK {
        return Err(refused(endpoint, Refusal::NotLoopback));
    }
    let server = lock(&SERVERS)
        .get(&endpoint.port)
        .and_then(Weak::upgrade)
        .ok_or_else(|| refused(endpoint, Refusal::NotCreatedHere))?;
    let banner = read_banner(endpoint).await?;
    if banner.ends_with(&format!(" {}", server.mark)) {
        Ok(())
    } else {
        Err(refused(endpoint, Refusal::NotThisContainer))
    }
}

fn register(port: u16, server: Weak<Inner>) -> Registration {
    lock(&SERVERS).insert(port, server);
    Registration { port }
}

fn refused(endpoint: &Endpoint, refusal: Refusal) -> HarnessError {
    HarnessError::Refused {
        endpoint: format!("{}:{}", endpoint.host, endpoint.port),
        refusal,
    }
}

/// A target as sshd's `PermitOpen` names it: `host:port`, with an IPv6 address in brackets.
fn permit_open(endpoint: &Endpoint) -> String {
    if endpoint.host.contains(':') {
        format!("[{}]:{}", endpoint.host, endpoint.port)
    } else {
        format!("{}:{}", endpoint.host, endpoint.port)
    }
}

/// Builds the image, tagged with a hash of its files, unless Docker already has that tag.
async fn build_image() -> Result<GenericImage, HarnessError> {
    let tag = format!("{:016x}", fnv1a(&[DOCKERFILE, ENTRYPOINT]));
    let image = GenericBuildableImage::new(IMAGE_NAME, tag)
        .with_dockerfile_string(DOCKERFILE)
        .with_data(ENTRYPOINT.as_bytes().to_vec(), "./entrypoint.sh")
        .build_image_with(BuildImageOptions::new().with_skip_if_exists(true))
        .await?;
    Ok(image)
}

/// FNV-1a, 64 bits: stable across Rust versions, unlike the standard library's hasher.
fn fnv1a(parts: &[&str]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.bytes().chain(std::iter::once(0)) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

/// Publishes port 22 on `127.0.0.1` only, on a port Docker picks.
fn publish_on_loopback_only(host_config: &mut HostConfig) {
    host_config.publish_all_ports = Some(false);
    host_config.port_bindings = Some(HashMap::from([(
        format!("{SSH_PORT}/tcp"),
        Some(vec![PortBinding {
            host_ip: Some(LOOPBACK.to_owned()),
            host_port: Some(String::new()),
        }]),
    )]));
}

/// Waits until the server's version line arrives on `endpoint`, and returns it.
async fn wait_until_ready(
    container: &ContainerAsync<GenericImage>,
    endpoint: &Endpoint,
) -> Result<String, HarnessError> {
    let deadline = Instant::now() + READY_TIMEOUT;
    loop {
        if !container.is_running().await? {
            return Err(HarnessError::SshServer(format!(
                "the container stopped: {}",
                log_tail(container).await
            )));
        }
        match read_banner(endpoint).await {
            Ok(banner) if banner.starts_with("SSH-2.0-") => return Ok(banner),
            Ok(_) | Err(_) if Instant::now() < deadline => tokio::time::sleep(POLL_INTERVAL).await,
            Ok(banner) => {
                return Err(HarnessError::SshServer(format!(
                    "unexpected version line {banner:?}"
                )));
            }
            Err(error) => {
                return Err(HarnessError::SshServer(format!(
                    "no version line after {} s: {error}; {}",
                    READY_TIMEOUT.as_secs(),
                    log_tail(container).await
                )));
            }
        }
    }
}

/// Reads the server's version line without answering it, so no session starts.
async fn read_banner(endpoint: &Endpoint) -> Result<String, HarnessError> {
    let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, endpoint.port);
    let read = async {
        let mut stream = TcpStream::connect(address).await?;
        let mut line = Vec::new();
        let mut byte = [0_u8; 1];
        while line.len() < 255 {
            if stream.read(&mut byte).await? == 0 {
                break;
            }
            if byte[0] == b'\n' {
                break;
            }
            line.push(byte[0]);
        }
        Ok::<_, std::io::Error>(String::from_utf8_lossy(&line).trim_end().to_owned())
    };
    tokio::time::timeout(CONNECT_TIMEOUT, read)
        .await
        .map_err(|_| {
            std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("reading the version line of {address}"),
            )
        })?
        .map_err(HarnessError::Io)
}

/// Makes every [`TestKey`] and lets the test user log in with each one except [`TestKey::Unauthorized`].
async fn make_keys(
    container: &ContainerAsync<GenericImage>,
    passphrase: &str,
) -> Result<(), HarnessError> {
    for key in TestKey::ALL {
        let file = format!("{KEYS_DIR}/{}", key.file());
        let mut command = vec!["ssh-keygen", "-q", "-C", "", "-f", file.as_str(), "-N"];
        command.push(if key.encrypted() { passphrase } else { "" });
        command.extend(key.options());
        run(container, &command).await?;
        if key != TestKey::Unauthorized {
            run(
                container,
                &[
                    "sh",
                    "-c",
                    &format!("cat {file}.pub >> /home/{USER}/.ssh/authorized_keys"),
                ],
            )
            .await?;
        }
    }
    run(
        container,
        &[
            "sh",
            "-c",
            &format!(
                "chown {USER}:{USER} /home/{USER}/.ssh/authorized_keys && chmod 0600 /home/{USER}/.ssh/authorized_keys"
            ),
        ],
    )
    .await
    .map(drop)
}

/// Runs `command` in the container and returns its standard output.
async fn run(
    container: &ContainerAsync<GenericImage>,
    command: &[&str],
) -> Result<String, HarnessError> {
    let mut exec = container
        .exec(ExecCommand::new(
            command.iter().map(|part| (*part).to_owned()),
        ))
        .await?;
    let stdout = exec.stdout_to_vec().await?;
    let stderr = exec.stderr_to_vec().await?;
    match exit_code(&exec).await? {
        Some(0) => Ok(String::from_utf8_lossy(&stdout).into_owned()),
        status => Err(HarnessError::SshServer(format!(
            "`{}` exited with {status:?}: {}",
            command.first().copied().unwrap_or_default(),
            String::from_utf8_lossy(&stderr).trim()
        ))),
    }
}

async fn log_tail(container: &ContainerAsync<GenericImage>) -> String {
    match container.stderr_to_vec().await {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            let lines: Vec<&str> = text.lines().collect();
            format!(
                "the container's last log lines:\n{}",
                lines[lines.len().saturating_sub(30)..].join("\n")
            )
        }
        Err(error) => format!("the container's log could not be read: {error}"),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
