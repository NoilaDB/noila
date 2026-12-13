//! Noila's secrets: database passwords, private keys and API keys (MASTER.md §7.8, R6).
//!
//! - [`OsStore`] keeps them in the operating system's credential store: Windows Credential Manager, the macOS
//!   Keychain, or the Secret Service on Linux. It is the first choice.
//! - [`Vault`] keeps them in one file encrypted with XChaCha20-Poly1305, under a key that Argon2id derives from a
//!   master password. It is for systems without a credential store, such as Linux without a Secret Service.
//! - There is no third place: a secret is never written anywhere in plaintext.
//!
//! The app database keeps only [`SecretId`]s (§7.7). Both stores implement [`SecretStore`]; ADR-0020 records the
//! design.
//!
//! Rules for this crate:
//! - No message, log line or `Debug` output contains a secret, a master password or a key.
//! - Every buffer that holds a secret is wiped when it is dropped.
//! - Every method blocks; async code calls it on a blocking thread, such as `tokio::task::spawn_blocking`.

#![deny(missing_docs)]

mod error;
mod id;
mod os;
mod vault;

#[cfg(test)]
mod tests;

pub use error::Error;
pub use id::SecretId;
pub use noila_core::Secret;
pub use os::{APP_SERVICE, OsStore};
pub use vault::Vault;

/// The longest secret that either store keeps, in bytes of UTF-8: 64 KiB. Larger values are refused with
/// [`Error::TooLarge`]. A 4,096-bit RSA private key in PEM is about 3.3 KB.
pub const MAX_SECRET_LEN: usize = 64 * 1024;

/// A place that keeps secrets under their [`SecretId`].
///
/// Each call blocks, and each one reads from or writes to the store itself, so two Noila instances see each
/// other's changes. Two writes to the same ID at the same time are not supported; the last one wins.
pub trait SecretStore: Send + Sync {
    /// The secret stored under `id`, or `None` if there is none.
    ///
    /// # Errors
    ///
    /// When the store cannot be read, or what it holds under `id` is damaged ([`Error::Damaged`]).
    fn get(&self, id: &SecretId) -> Result<Option<Secret>, Error>;

    /// Stores `secret` under `id`, replacing the secret stored there before.
    ///
    /// # Errors
    ///
    /// [`Error::TooLarge`] for a secret longer than [`MAX_SECRET_LEN`], or when the store cannot be written.
    fn set(&self, id: &SecretId, secret: &Secret) -> Result<(), Error>;

    /// Removes the secret stored under `id`. Removing a secret that does not exist succeeds.
    ///
    /// # Errors
    ///
    /// When the store cannot be written.
    fn delete(&self, id: &SecretId) -> Result<(), Error>;
}
