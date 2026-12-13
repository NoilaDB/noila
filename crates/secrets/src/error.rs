//! Errors. None of them carries a secret, a master password or a key, in its message or its fields.

use std::io;
use std::path::PathBuf;

/// What went wrong with a secret or a store.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// This system has no credential store that Noila can use. The app uses the [`Vault`](crate::Vault) instead.
    #[error("no credential store is available on this system: {reason}")]
    Unavailable {
        /// Why, as the platform reports it.
        reason: String,
    },
    /// The credential store exists but refused access, for example because it is locked.
    #[error("the credential store refused access: {reason}")]
    StoreLocked {
        /// Why, as the platform reports it.
        reason: String,
    },
    /// The credential store failed.
    #[error("the credential store failed: {reason}")]
    Store {
        /// Why, as the platform reports it.
        reason: String,
    },
    /// What is stored under an ID is not a secret that this crate wrote, or a part of it is missing.
    #[error("the secret {id} is damaged: {reason}")]
    Damaged {
        /// The ID; not secret.
        id: String,
        /// What is wrong.
        reason: &'static str,
    },
    /// The secret is longer than [`MAX_SECRET_LEN`](crate::MAX_SECRET_LEN).
    #[error("the secret is {len} bytes long; at most {max} bytes can be stored")]
    TooLarge {
        /// Its length in bytes.
        len: usize,
        /// The limit in bytes.
        max: usize,
    },
    /// The text is not a secret ID. It is not quoted, in case it is a secret pasted in the wrong place.
    #[error("a secret ID is 32 lowercase hexadecimal characters")]
    InvalidId,
    /// A vault cannot have an empty master password.
    #[error("the master password is empty")]
    EmptyMasterPassword,
    /// The master password does not open the vault. A damaged vault file gives the same error, because
    /// authenticated encryption cannot tell the two apart.
    #[error("the master password is wrong, or the vault {path} is damaged")]
    WrongMasterPassword {
        /// The vault file.
        path: PathBuf,
    },
    /// The vault decrypted with the master password, but what it holds is malformed.
    #[error("the vault {path} is damaged: {reason}")]
    DamagedVault {
        /// The vault file.
        path: PathBuf,
        /// What is wrong.
        reason: &'static str,
    },
    /// [`Vault::create`](crate::Vault::create) found a file at the path.
    #[error("a file already exists at {path}")]
    VaultExists {
        /// The vault file.
        path: PathBuf,
    },
    /// The file does not start like a Noila vault.
    #[error("{path} is not a Noila vault")]
    NotAVault {
        /// The file.
        path: PathBuf,
    },
    /// The vault has a format version, or key derivation settings, that this version of Noila does not read.
    #[error("the vault {path} cannot be read by this version of Noila: {reason}")]
    UnsupportedVault {
        /// The vault file.
        path: PathBuf,
        /// What is not supported.
        reason: String,
    },
    /// Another vault file replaced the one that was unlocked. It must be unlocked again.
    #[error("the vault {path} was replaced by another file since it was unlocked; unlock it again")]
    VaultReplaced {
        /// The vault file.
        path: PathBuf,
    },
    /// A file operation failed.
    #[error("{action} {path} failed: {source}")]
    Io {
        /// What was being done, such as "reading".
        action: &'static str,
        /// The file.
        path: PathBuf,
        /// The operating system's error.
        #[source]
        source: io::Error,
    },
    /// The operating system's random number generator failed.
    #[error("the operating system's random number generator failed: {reason}")]
    Random {
        /// Why.
        reason: String,
    },
}

impl Error {
    pub(crate) fn io(action: &'static str, path: &std::path::Path, source: io::Error) -> Self {
        Self::Io {
            action,
            path: path.to_owned(),
            source,
        }
    }
}

/// A credential store error, without the data that some variants carry: `BadEncoding` and `BadDataFormat` hold
/// the stored bytes, which are a secret or part of one.
pub(crate) fn store_error(error: keyring_core::Error) -> Error {
    use keyring_core::Error as Keyring;
    match error {
        Keyring::NoStorageAccess(platform) => Error::StoreLocked {
            reason: platform.to_string(),
        },
        Keyring::PlatformFailure(platform) => Error::Store {
            reason: platform.to_string(),
        },
        Keyring::NoDefaultStore => Error::Unavailable {
            reason: "no credential store was set up".to_owned(),
        },
        Keyring::NoEntry => Error::Store {
            reason: "the credential does not exist".to_owned(),
        },
        Keyring::BadEncoding(_) | Keyring::BadDataFormat(..) => Error::Store {
            reason: "the store returned data in a format it should not have".to_owned(),
        },
        Keyring::BadStoreFormat(_) => Error::Store {
            reason: "the store itself is not in the format it should have".to_owned(),
        },
        Keyring::TooLong(attribute, limit) => Error::Store {
            reason: format!("the {attribute} is longer than the store allows ({limit})"),
        },
        Keyring::Invalid(parameter, problem) => Error::Store {
            reason: format!("{parameter}: {problem}"),
        },
        Keyring::Ambiguous(entries) => Error::Store {
            reason: format!("{} credentials match one name", entries.len()),
        },
        Keyring::NotSupportedByStore(what) => Error::Store {
            reason: format!("not supported by the store: {what}"),
        },
        _ => Error::Store {
            reason: "an error that this version of Noila does not know".to_owned(),
        },
    }
}
