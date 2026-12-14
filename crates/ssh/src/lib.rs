//! Noila's SSH tunnels (MASTER.md §7.9).
//!
//! [`Tunnel::open`] connects to an SSH server, checks its host key against `known_hosts` files ([`KnownHosts`]),
//! logs in with a password or a private key ([`AuthMethod`], [`SshSecrets`]), and opens a port on `127.0.0.1`
//! that forwards each connection to the database server. The app's session manager opens the tunnel and gives the
//! driver the tunnel's local end as its dial address, so the driver never knows about SSH (ADR-0017).
//!
//! - An unknown host key fails with [`SshError::HostKeyUnknown`], which carries the key's fingerprint. After the
//!   user has compared and trusted it, [`KnownHosts::trust`] records it in the app's own file, and the next
//!   connection accepts it without asking.
//! - A changed key fails with [`SshError::HostKeyChanged`] and cannot be trusted here; neither can a key that a
//!   file marks `@revoked`.
//! - Keepalives are always on. The tunnel lives as long as the session that owns it: closing or dropping it
//!   closes the local port and the SSH connection.
//!
//! The design is ADR-0022.
#![deny(missing_docs)]

mod config;
mod error;
mod key;
mod known_hosts;
#[cfg(test)]
mod tests;
mod tunnel;

pub use config::{
    AuthMethod, DEFAULT_KEEPALIVE_INTERVAL, DEFAULT_KEEPALIVE_MAX, SshConfig, SshSecrets,
};
pub use error::SshError;
pub use known_hosts::{HostKey, HostKeyStatus, KnownHosts, KnownKey};
pub use tunnel::Tunnel;

/// Checks that `key` is a private key that a tunnel can use (OpenSSH, PEM, PKCS#8 or PuTTY format), and returns
/// whether it is encrypted, so that the user is asked for its passphrase. Nothing is decrypted.
///
/// # Errors
///
/// [`SshError::KeyInvalid`] if the text is not a private key in a known format; its reason names the format
/// problem and never quotes the key.
pub fn private_key_is_encrypted(key: &noila_core::Secret) -> Result<bool, SshError> {
    key::is_encrypted(key)
}
