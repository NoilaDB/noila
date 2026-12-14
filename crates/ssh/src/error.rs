//! The errors of SSH tunnels. Each variant has a stable code ([`SshError::code`]) that the app passes on to the UI.

use crate::{HostKey, KnownKey};

/// Why a tunnel could not be opened, or stopped working.
///
/// Messages never contain a password, a private key or a passphrase (R6).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SshError {
    /// The SSH settings are incomplete or do not fit together.
    #[error("the SSH settings are not valid: {0}")]
    InvalidConfig(String),
    /// The SSH server could not be reached: the name did not resolve, or the TCP connection was refused or failed.
    #[error("the SSH server {endpoint} could not be reached: {reason}")]
    Unreachable {
        /// The SSH server, as `host:port`.
        endpoint: String,
        /// What went wrong.
        reason: String,
    },
    /// Connecting, the handshake and authentication together took longer than the connect timeout.
    #[error("the SSH server {endpoint} did not finish connecting within {seconds} s")]
    Timeout {
        /// The SSH server, as `host:port`.
        endpoint: String,
        /// The connect timeout in seconds.
        seconds: u64,
    },
    /// The SSH handshake failed: no common algorithm, a protocol error, or the server closed the connection.
    #[error("the SSH handshake with {endpoint} failed: {reason}")]
    Handshake {
        /// The SSH server, as `host:port`.
        endpoint: String,
        /// What went wrong.
        reason: String,
    },
    /// No `known_hosts` file records a key of this type for the server. The user may trust the key after comparing
    /// its fingerprint ([`KnownHosts::trust`](crate::KnownHosts::trust)), and connect again.
    #[error("the host key of {} is not known: {} {}", key.display_host(), key.key_type, key.fingerprint)]
    HostKeyUnknown {
        /// The key the server presented.
        key: Box<HostKey>,
        /// Keys of other types that the files record for the server. The server presented none of them.
        other_types: Vec<KnownKey>,
    },
    /// A `known_hosts` file records a different key of the same type for the server. Either the server's key was
    /// replaced, or someone is between the app and the server. The connection is refused.
    #[error(
        "the host key of {} has changed: it is now {} {}, but {} records another key of that type",
        key.display_host(),
        key.key_type,
        key.fingerprint,
        known.iter().map(KnownKey::location).collect::<Vec<_>>().join(", ")
    )]
    HostKeyChanged {
        /// The key the server presented.
        key: Box<HostKey>,
        /// The recorded keys of the same type.
        known: Vec<KnownKey>,
    },
    /// A `known_hosts` file marks the server's key `@revoked`. The connection is refused.
    #[error("the host key of {} is revoked in {}", key.display_host(), entry.location())]
    HostKeyRevoked {
        /// The key the server presented.
        key: Box<HostKey>,
        /// The `@revoked` line.
        entry: Box<KnownKey>,
    },
    /// A `known_hosts` file could not be read or written.
    #[error("the known_hosts file {path} could not be {action}: {reason}")]
    KnownHosts {
        /// The file.
        path: String,
        /// `read` or `written`.
        action: &'static str,
        /// What went wrong.
        reason: String,
    },
    /// The private key could not be read: it is damaged or in a format that is not supported.
    #[error("the private key could not be read: {reason}")]
    KeyInvalid {
        /// What went wrong.
        reason: String,
    },
    /// The private key is encrypted, and no passphrase was given.
    #[error("the private key is encrypted: its passphrase is needed")]
    KeyPassphraseRequired,
    /// The passphrase did not decrypt the private key: it is wrong, or the key is damaged.
    #[error("the passphrase does not decrypt the private key")]
    KeyPassphraseWrong,
    /// The server refused the password or the key.
    #[error("the SSH server refused the login of {user}{}", methods_note(methods))]
    AuthenticationFailed {
        /// The SSH user.
        user: String,
        /// The methods the server still accepts, such as `publickey`, as it reported them.
        methods: Vec<String>,
    },
    /// The SSH server refused to forward a connection to the database server, or could not reach it.
    #[error("the SSH server did not forward the connection to {target}: {reason}")]
    ForwardingFailed {
        /// The database server, as `host:port`, as the SSH server sees it.
        target: String,
        /// What the SSH server reported.
        reason: String,
    },
    /// The SSH connection ended: the server closed it, the network failed, or the server stopped answering
    /// keepalives.
    #[error("the SSH connection was lost: {reason}")]
    ConnectionLost {
        /// What ended it.
        reason: String,
    },
    /// The tunnel's local port could not be opened.
    #[error("the tunnel's local port could not be opened: {reason}")]
    Listener {
        /// What went wrong.
        reason: String,
    },
}

impl SshError {
    /// The stable code of this error, for the UI. A code never changes once released.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidConfig(_) => "SSH_INVALID_CONFIG",
            Self::Unreachable { .. } => "SSH_UNREACHABLE",
            Self::Timeout { .. } => "SSH_TIMEOUT",
            Self::Handshake { .. } => "SSH_HANDSHAKE_FAILED",
            Self::HostKeyUnknown { .. } => "SSH_HOST_KEY_UNKNOWN",
            Self::HostKeyChanged { .. } => "SSH_HOST_KEY_CHANGED",
            Self::HostKeyRevoked { .. } => "SSH_HOST_KEY_REVOKED",
            Self::KnownHosts { .. } => "SSH_KNOWN_HOSTS_FAILED",
            Self::KeyInvalid { .. } => "SSH_KEY_INVALID",
            Self::KeyPassphraseRequired => "SSH_KEY_PASSPHRASE_REQUIRED",
            Self::KeyPassphraseWrong => "SSH_KEY_PASSPHRASE_WRONG",
            Self::AuthenticationFailed { .. } => "SSH_AUTHENTICATION_FAILED",
            Self::ForwardingFailed { .. } => "SSH_FORWARDING_FAILED",
            Self::ConnectionLost { .. } => "SSH_CONNECTION_LOST",
            Self::Listener { .. } => "SSH_LISTENER_FAILED",
        }
    }
}

fn methods_note(methods: &[String]) -> String {
    if methods.is_empty() {
        String::new()
    } else {
        format!("; it accepts: {}", methods.join(", "))
    }
}
