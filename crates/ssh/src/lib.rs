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
