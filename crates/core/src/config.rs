//! What a driver needs to open a session: where to connect, as whom, and how to secure the connection.

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use zeroize::Zeroizing;

/// A host and a TCP port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// A host name or an IP address.
    pub host: String,
    /// The TCP port.
    pub port: u16,
}

/// How a connection uses TLS. The names follow the MySQL client's `--ssl-mode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TlsMode {
    /// No TLS.
    Disabled,
    /// TLS if the server offers it, otherwise none. The server's certificate is not verified.
    Preferred,
    /// TLS, or no connection. The server's certificate is not verified.
    Required,
    /// TLS, and the server's certificate must chain to a trusted root. The host name is not checked.
    VerifyCa,
    /// As [`VerifyCa`](TlsMode::VerifyCa), and the certificate must also name
    /// [`ConnectionConfig::server_host`].
    VerifyIdentity,
}

/// The TLS settings of a connection. Certificates are public, so they are referenced by file path; the
/// client certificate's private key is a secret and comes in [`SecretBundle::client_key_pem`] (R6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlsConfig {
    /// How TLS is used.
    pub mode: TlsMode,
    /// A PEM file with CA certificates to trust in addition to the operating system's trust store.
    pub ca_file: Option<PathBuf>,
    /// A PEM file with the client certificate, for servers that require one.
    pub client_cert_file: Option<PathBuf>,
}

/// Everything a driver needs to connect, except secrets, which come separately in a [`SecretBundle`]. It
/// holds nothing secret, so it may be logged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionConfig {
    /// Where the driver opens its TCP connection: the server itself, or the local end of an SSH tunnel
    /// (`127.0.0.1` and an ephemeral port) that the app layer opened. The driver never knows which.
    pub dial: Endpoint,
    /// The server's own host name, for TLS: the name sent in SNI and checked in
    /// [`TlsMode::VerifyIdentity`]. Behind a tunnel it differs from `dial.host`.
    pub server_host: String,
    /// The user name.
    pub user: String,
    /// The database to use after connecting, if any.
    pub database: Option<String>,
    /// The TLS settings.
    pub tls: TlsConfig,
    /// The longest time that connecting may take, including TLS and authentication.
    pub connect_timeout: Duration,
}

/// A secret, such as a password or a private key. Its `Debug` output is redacted, it has no `Display`, and
/// its memory is wiped when it is dropped (R6). Read it with [`expose`](Secret::expose), only where it is
/// sent to the server.
#[derive(Clone)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    /// Wraps a secret value.
    pub fn new(value: impl Into<String>) -> Self {
        Self(Zeroizing::new(value.into()))
    }

    /// The secret value.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret(<redacted>)")
    }
}

/// The secrets of one connection. The app layer resolves them from the credential store (§7.8) just before
/// connecting; a driver uses them in [`DbDriver::connect`](crate::DbDriver::connect) and keeps no copy.
#[derive(Debug, Clone, Default)]
pub struct SecretBundle {
    /// The user's password, if the server asks for one.
    pub password: Option<Secret>,
    /// The private key of [`TlsConfig::client_cert_file`], in PEM.
    pub client_key_pem: Option<Secret>,
}
