//! The tunnel: an SSH connection, and a port on `127.0.0.1` whose connections it forwards to the database server.

use std::borrow::Cow;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use noila_core::Endpoint;
use russh::client::{self, AuthResult, DisconnectReason, Handle, Handler};
use russh::keys::{Algorithm, PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::{ChannelOpenFailure, Disconnect, Preferred};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, watch};
use tokio::task::{JoinHandle, JoinSet};

use crate::config::endpoint_text;
use crate::known_hosts::HostKeyStatus;
use crate::{AuthMethod, HostKey, KnownHosts, SshConfig, SshError, SshSecrets, key};

/// How long [`Tunnel::close`] waits for the connections through the tunnel to end by themselves. A client that has
/// just closed its connection needs it: its last bytes, such as a database session's goodbye, may still be on their
/// way. The app waits 3 seconds for all its connections when it quits (ADR-0026), so this is shorter.
const DRAIN_TIMEOUT: Duration = Duration::from_secs(1);
/// How long [`Tunnel::close`] waits for the server to end the connection.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
/// How long the forwarder waits after the operating system refused to accept a connection, for example because
/// the process has too many open files.
const ACCEPT_RETRY: Duration = Duration::from_millis(100);

/// An open SSH tunnel: an authenticated SSH connection, and a port on `127.0.0.1` that forwards each connection
/// to the database server through it (MASTER.md §7.9).
///
/// The tunnel lives as long as the session that uses it: [`Tunnel::close`] or dropping it closes the port and
/// the SSH connection. Keepalives run while it is open; when the SSH connection ends, the port closes and
/// [`Tunnel::closed_reason`] says why.
pub struct Tunnel {
    local: Endpoint,
    host_key: HostKey,
    shared: Arc<Shared>,
    handle: Arc<Handle<Client>>,
    forwarder: JoinHandle<()>,
}

/// What the tunnel, its forwarder and the SSH connection's handler share.
struct Shared {
    endpoint: String,
    /// The result of the host key check, kept for the error when the key is refused.
    host_key: Mutex<Option<Result<HostKey, SshError>>>,
    /// The last connection that the SSH server did not forward.
    forward_error: Mutex<Option<SshError>>,
    /// Tells the forwarder that the tunnel is closing.
    closing: Notify,
    /// Set once, with the reason, when the SSH connection ends.
    closed: watch::Sender<Option<SshError>>,
}

/// The SSH connection's handler: it checks the host key and notes when the connection ends.
struct Client {
    host: String,
    port: u16,
    known_hosts: KnownHosts,
    shared: Arc<Shared>,
}

impl Tunnel {
    /// Connects to the SSH server in `config`, checks its host key against `known_hosts`, logs in with
    /// `secrets`, and opens a port on `127.0.0.1` that forwards to `target`, the database server as the SSH server
    /// sees it.
    ///
    /// Must be called inside a Tokio runtime, which runs the connection and the forwarder.
    ///
    /// # Errors
    ///
    /// - [`SshError::InvalidConfig`], [`SshError::KeyInvalid`], [`SshError::KeyPassphraseRequired`] and
    ///   [`SshError::KeyPassphraseWrong`] before anything is sent over the network;
    /// - [`SshError::Unreachable`], [`SshError::Timeout`] and [`SshError::Handshake`] for the connection;
    /// - [`SshError::HostKeyUnknown`] (the user may trust the key and connect again), [`SshError::HostKeyChanged`],
    ///   [`SshError::HostKeyRevoked`] and [`SshError::KnownHosts`] for the host key;
    /// - [`SshError::AuthenticationFailed`] and [`SshError::Listener`].
    ///
    /// Forwarding to `target` is tried only when a client connects to the local port; see
    /// [`Tunnel::forward_error`].
    pub async fn open(
        config: &SshConfig,
        secrets: &SshSecrets,
        known_hosts: &KnownHosts,
        target: &Endpoint,
    ) -> Result<Self, SshError> {
        config.validate(secrets, target)?;
        let private_key = match (config.auth, &secrets.private_key) {
            (AuthMethod::PrivateKey, Some(private_key)) => {
                Some(key::decode(private_key, secrets.passphrase.as_ref())?)
            }
            _ => None,
        };
        let endpoint = config.endpoint_text();
        let (handle, host_key, shared) = tokio::time::timeout(
            config.connect_timeout,
            connect(config, secrets, known_hosts, private_key, &endpoint),
        )
        .await
        .map_err(|_| SshError::Timeout {
            endpoint: endpoint.clone(),
            seconds: config.connect_timeout.as_secs(),
        })??;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|error| SshError::Listener {
                reason: error.to_string(),
            })?;
        // The address the operating system gave the listener.
        let local = listener.local_addr().map_err(|error| SshError::Listener {
            reason: error.to_string(),
        })?;
        let handle = Arc::new(handle);
        let forwarder = tokio::spawn(forward(
            listener,
            Arc::clone(&handle),
            target.clone(),
            Arc::clone(&shared),
        ));
        Ok(Self {
            local: Endpoint {
                host: local.ip().to_string(),
                port: local.port(),
            },
            host_key,
            shared,
            handle,
            forwarder,
        })
    }

    /// The local end of the tunnel, on `127.0.0.1`: the address a driver connects to instead of the database
    /// server.
    pub fn local_endpoint(&self) -> &Endpoint {
        &self.local
    }

    /// The SSH server's host key, which a `known_hosts` file records.
    pub fn host_key(&self) -> &HostKey {
        &self.host_key
    }

    /// Why the SSH server last refused to forward a connection to the database server, if it did. A driver whose
    /// connection through the tunnel closed at once reports this instead of its own error.
    pub fn forward_error(&self) -> Option<SshError> {
        lock(&self.shared.forward_error).clone()
    }

    /// Why the SSH connection ended ([`SshError::ConnectionLost`]), or `None` while it is open.
    pub fn closed_reason(&self) -> Option<SshError> {
        self.shared.closed.borrow().clone()
    }

    /// Waits until the SSH connection ends, and returns why.
    pub async fn closed(&self) -> SshError {
        let mut closed = self.shared.closed.subscribe();
        match closed.wait_for(Option::is_some).await {
            Ok(reason) => reason.clone().unwrap_or_else(lost_without_reason),
            // The sender lives in `self.shared`, so it outlives this wait.
            Err(_) => lost_without_reason(),
        }
    }

    /// Closes the local port, waits up to a second for the connections through it to end, and ends the SSH
    /// connection. What a client wrote before it closed its connection reaches the database server; a connection
    /// that is still open after the wait is closed.
    pub async fn close(mut self) {
        self.shared.closing.notify_one();
        // The forwarder ends by itself, after the wait at the latest. An error means that it panicked.
        let _ = (&mut self.forwarder).await;
        self.shared.mark_closed(SshError::ConnectionLost {
            reason: "the tunnel was closed".to_owned(),
        });
        // An error means that the connection has already ended.
        let _ = self
            .handle
            .disconnect(Disconnect::ByApplication, "", "en")
            .await;
        let _ = tokio::time::timeout(CLOSE_TIMEOUT, async {
            while !self.handle.is_closed() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
    }
}

impl Drop for Tunnel {
    /// Stops the forwarder; the SSH connection ends when its last handle is gone.
    fn drop(&mut self) {
        self.forwarder.abort();
    }
}

impl std::fmt::Debug for Tunnel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tunnel")
            .field("ssh_server", &self.shared.endpoint)
            .field("local", &self.local)
            .field("host_key", &self.host_key.fingerprint)
            .finish_non_exhaustive()
    }
}

impl Shared {
    fn mark_closed(&self, reason: SshError) {
        self.closed.send_if_modified(|closed| {
            if closed.is_none() {
                *closed = Some(reason);
                true
            } else {
                false
            }
        });
    }
}

impl Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let outcome = match server_key {
            PublicKeyOrCertificate::PublicKey { key, .. } => {
                let host_key = HostKey::new(&self.host, self.port, key);
                match self.known_hosts.check(&self.host, self.port, key) {
                    Ok(HostKeyStatus::Known) => Ok(host_key),
                    Ok(HostKeyStatus::Unknown { other_types }) => Err(SshError::HostKeyUnknown {
                        key: Box::new(host_key),
                        other_types,
                    }),
                    Ok(HostKeyStatus::Changed { known }) => Err(SshError::HostKeyChanged {
                        key: Box::new(host_key),
                        known,
                    }),
                    Ok(HostKeyStatus::Revoked { entry }) => Err(SshError::HostKeyRevoked {
                        key: Box::new(host_key),
                        entry: Box::new(entry),
                    }),
                    Err(error) => Err(error),
                }
            }
            // Certificate algorithms are not offered, so a server that sends a certificate breaks the protocol.
            PublicKeyOrCertificate::Certificate(_) => Err(SshError::Handshake {
                endpoint: self.shared.endpoint.clone(),
                reason: "the server presented a host certificate, which is not supported"
                    .to_owned(),
            }),
        };
        let accepted = outcome.is_ok();
        *lock(&self.shared.host_key) = Some(outcome);
        Ok(accepted)
    }

    async fn disconnected(
        &mut self,
        reason: DisconnectReason<Self::Error>,
    ) -> Result<(), Self::Error> {
        match reason {
            DisconnectReason::ReceivedDisconnect(info) => {
                let reason = if info.message.is_empty() {
                    format!(
                        "the SSH server closed the connection ({:?})",
                        info.reason_code
                    )
                } else {
                    format!("the SSH server closed the connection: {}", info.message)
                };
                self.shared.mark_closed(SshError::ConnectionLost { reason });
                Ok(())
            }
            DisconnectReason::Error(error) => {
                let reason = match &error {
                    russh::Error::KeepaliveTimeout => {
                        "the SSH server stopped answering keepalives".to_owned()
                    }
                    other => other.to_string(),
                };
                self.shared.mark_closed(SshError::ConnectionLost { reason });
                Err(error)
            }
        }
    }
}

/// Connects, checks the host key and logs in.
async fn connect(
    config: &SshConfig,
    secrets: &SshSecrets,
    known_hosts: &KnownHosts,
    private_key: Option<PrivateKey>,
    endpoint: &str,
) -> Result<(Handle<Client>, HostKey, Arc<Shared>), SshError> {
    let host = config.server.host.to_ascii_lowercase();
    let port = config.server.port;
    let russh_config = client::Config {
        preferred: preferred(&known_hosts.known_key_types(&host, port)?),
        keepalive_interval: Some(config.keepalive_interval),
        keepalive_max: config.keepalive_max,
        inactivity_timeout: None,
        nodelay: true,
        ..client::Config::default()
    };
    let stream = TcpStream::connect((config.server.host.as_str(), port))
        .await
        .map_err(|error| SshError::Unreachable {
            endpoint: endpoint.to_owned(),
            reason: error.to_string(),
        })?;
    // Without it each small packet may wait for the previous one's acknowledgement; not fatal if refused.
    let _ = stream.set_nodelay(true);
    let (closed, _) = watch::channel(None);
    let shared = Arc::new(Shared {
        endpoint: endpoint.to_owned(),
        host_key: Mutex::new(None),
        forward_error: Mutex::new(None),
        closing: Notify::new(),
        closed,
    });
    let client = Client {
        host,
        port,
        known_hosts: known_hosts.clone(),
        shared: Arc::clone(&shared),
    };
    let mut handle = client::connect_stream(Arc::new(russh_config), stream, client)
        .await
        .map_err(|error| handshake_error(&error, &shared))?;
    let host_key = match lock(&shared.host_key).take() {
        Some(Ok(host_key)) => host_key,
        Some(Err(error)) => return Err(error),
        None => {
            return Err(SshError::Handshake {
                endpoint: endpoint.to_owned(),
                reason: "the server's host key was not checked".to_owned(),
            });
        }
    };
    let result = match private_key {
        Some(private_key) => {
            let hash = if private_key.algorithm().is_rsa() {
                handle
                    .best_supported_rsa_hash()
                    .await
                    .map_err(|error| handshake_failed(endpoint, &error))?
                    .flatten()
            } else {
                None
            };
            handle
                .authenticate_publickey(
                    config.user.as_str(),
                    PrivateKeyWithHashAlg::new(Arc::new(private_key), hash),
                )
                .await
        }
        None => {
            let password = secrets.password.as_ref().map_or("", |p| p.expose());
            handle
                .authenticate_password(config.user.as_str(), password)
                .await
        }
    }
    .map_err(|error| handshake_failed(endpoint, &error))?;
    match result {
        AuthResult::Success => Ok((handle, host_key, shared)),
        AuthResult::Failure {
            remaining_methods, ..
        } => Err(SshError::AuthenticationFailed {
            user: config.user.clone(),
            methods: remaining_methods
                .iter()
                .map(|method| <&str>::from(method).to_owned())
                .collect(),
        }),
    }
}

/// The server's host key algorithms, with the types that a `known_hosts` file records for the server first, so
/// that a server with several keys presents a known one. Within each group the library's order stays. RSA with
/// SHA-1 (`ssh-rsa`) is not offered for host keys, as in OpenSSH since 8.8.
pub(crate) fn preferred(known_types: &[String]) -> Preferred {
    let mut keys: Vec<Algorithm> = Preferred::DEFAULT
        .key
        .iter()
        .filter(|algorithm| **algorithm != Algorithm::Rsa { hash: None })
        .cloned()
        .collect();
    keys.sort_by_key(|algorithm| {
        let key_type = match algorithm {
            Algorithm::Rsa { .. } => "ssh-rsa",
            other => other.as_str(),
        };
        known_types
            .iter()
            .position(|known| known == key_type)
            .unwrap_or(usize::MAX)
    });
    Preferred {
        key: Cow::Owned(keys),
        ..Preferred::DEFAULT
    }
}

/// Accepts connections on the local port and forwards each one, until the SSH connection ends or the tunnel closes.
/// Dropping the listener closes the port; dropping the set ends the connections through it.
async fn forward(
    listener: TcpListener,
    handle: Arc<Handle<Client>>,
    target: Endpoint,
    shared: Arc<Shared>,
) {
    let mut connections = JoinSet::new();
    let mut closed = shared.closed.subscribe();
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((socket, peer)) => {
                    connections.spawn(forward_one(
                        socket,
                        peer,
                        Arc::clone(&handle),
                        target.clone(),
                        Arc::clone(&shared),
                    ));
                }
                Err(_) => tokio::time::sleep(ACCEPT_RETRY).await,
            },
            () = wait_until_closed(&mut closed) => break,
            () = shared.closing.notified() => {
                drop(listener);
                drain(&mut connections, &mut closed).await;
                break;
            }
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
        }
    }
}

/// Waits until every connection has ended, the SSH connection has ended, or [`DRAIN_TIMEOUT`] has passed. A
/// connection ends when both sides have closed it, so the server has then read everything that the client sent.
async fn drain(connections: &mut JoinSet<()>, closed: &mut watch::Receiver<Option<SshError>>) {
    let ended = async { while connections.join_next().await.is_some() {} };
    tokio::select! {
        () = ended => {}
        () = wait_until_closed(closed) => {}
        () = tokio::time::sleep(DRAIN_TIMEOUT) => {}
    }
}

/// Waits until the SSH connection has ended. The guard that `wait_for` returns is dropped here, so the forwarder
/// does not hold it across an await.
async fn wait_until_closed(closed: &mut watch::Receiver<Option<SshError>>) {
    let _ = closed.wait_for(Option::is_some).await.map(drop);
}

/// Forwards one local connection through a new `direct-tcpip` channel, until either side closes it.
async fn forward_one(
    mut socket: TcpStream,
    peer: SocketAddr,
    handle: Arc<Handle<Client>>,
    target: Endpoint,
    shared: Arc<Shared>,
) {
    let _ = socket.set_nodelay(true);
    let channel = match handle
        .channel_open_direct_tcpip(
            target.host.as_str(),
            u32::from(target.port),
            peer.ip().to_string(),
            u32::from(peer.port()),
        )
        .await
    {
        Ok(channel) => channel,
        Err(error) => {
            *lock(&shared.forward_error) = Some(SshError::ForwardingFailed {
                target: endpoint_text(&target),
                reason: forward_reason(&error),
            });
            return;
        }
    };
    let mut stream = channel.into_stream();
    // Ends when both directions have ended; an error means that one side broke off, which closes both.
    let _ = tokio::io::copy_bidirectional(&mut socket, &mut stream).await;
}

fn forward_reason(error: &russh::Error) -> String {
    match error {
        russh::Error::ChannelOpenFailure(ChannelOpenFailure::AdministrativelyProhibited) => {
            "the SSH server does not allow forwarding there".to_owned()
        }
        russh::Error::ChannelOpenFailure(ChannelOpenFailure::ConnectFailed) => {
            "the SSH server could not connect to it".to_owned()
        }
        russh::Error::ChannelOpenFailure(ChannelOpenFailure::UnknownChannelType) => {
            "the SSH server does not support forwarding".to_owned()
        }
        russh::Error::ChannelOpenFailure(ChannelOpenFailure::ResourceShortage) => {
            "the SSH server is out of resources".to_owned()
        }
        other => other.to_string(),
    }
}

/// The error for a failed handshake: the host key check's own error if the key was refused.
fn handshake_error(error: &russh::Error, shared: &Shared) -> SshError {
    if let Some(Err(refused)) = lock(&shared.host_key).take() {
        return refused;
    }
    handshake_failed(&shared.endpoint, error)
}

fn handshake_failed(endpoint: &str, error: &russh::Error) -> SshError {
    SshError::Handshake {
        endpoint: endpoint.to_owned(),
        reason: error.to_string(),
    }
}

fn lost_without_reason() -> SshError {
    SshError::ConnectionLost {
        reason: "the SSH connection ended".to_owned(),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
