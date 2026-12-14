//! Where the app keeps secrets (MASTER.md §7.8, ADR-0020, ADR-0021): the operating system's credential store, or,
//! where there is none, the encrypted vault in the app-data directory, unlocked with a master password.
//!
//! The store is chosen at its first use in a run: the operating system's store if it opens, the vault if the
//! system has none ([`noila_secrets::Error::Unavailable`]). Every method blocks; commands call them on a blocking
//! thread.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use noila_secrets::{OsStore, Secret, SecretId, SecretStore, Vault};
use serde::{Deserialize, Deserializer, Serialize};

use crate::error::CommandError;

/// The vault's file name in the app-data directory.
pub const VAULT_FILE_NAME: &str = "secrets.vault";

/// The shortest master password that a new vault accepts, in characters.
pub const MIN_MASTER_PASSWORD_CHARS: usize = 8;

/// A secret typed in the UI, on its way to the credential store: a password or a master password. Its `Debug` output
/// is redacted, it is never serialized, and its memory is wiped when it is dropped.
#[derive(Debug, Clone, specta::Type)]
#[specta(transparent)]
pub struct Password(#[specta(type = String)] Secret);

impl Password {
    /// The secret.
    pub fn secret(&self) -> &Secret {
        &self.0
    }
}

impl<'de> Deserialize<'de> for Password {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(|value| Self(Secret::new(value)))
    }
}

#[cfg(test)]
impl Password {
    pub fn new(value: &str) -> Self {
        Self(Secret::new(value))
    }
}

/// The state of the vault, when the app uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum VaultState {
    /// There is no vault file yet: the first secret needs a new master password.
    Missing,
    /// The vault exists and is not unlocked in this run.
    Locked,
    /// The vault is unlocked until Noila exits.
    Unlocked,
}

/// Where this run keeps secrets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SecretStoreStatus {
    /// The operating system's credential store.
    Os,
    /// The encrypted vault.
    Vault {
        /// Whether it exists and is unlocked.
        state: VaultState,
    },
}

enum Backend {
    /// Nothing chosen yet: the first use opens the operating system's store.
    Unchosen,
    Os(Arc<dyn SecretStore>),
    /// The vault, when it is unlocked.
    Vault(Option<Arc<Vault>>),
}

/// The app's secret store, managed as Tauri state.
pub struct Credentials {
    vault_path: PathBuf,
    backend: Mutex<Backend>,
}

impl Credentials {
    /// The operating system's store if there is one, otherwise the vault at `vault_path`.
    pub fn new(vault_path: PathBuf) -> Self {
        Self {
            vault_path,
            backend: Mutex::new(Backend::Unchosen),
        }
    }

    /// Uses `store` as if it were the operating system's store.
    #[cfg(test)]
    pub fn with_store(store: Arc<dyn SecretStore>) -> Self {
        Self {
            vault_path: PathBuf::new(),
            backend: Mutex::new(Backend::Os(store)),
        }
    }

    /// Uses the vault at `vault_path`, as on a system without a credential store.
    #[cfg(test)]
    pub fn vault_only(vault_path: PathBuf) -> Self {
        Self {
            vault_path,
            backend: Mutex::new(Backend::Vault(None)),
        }
    }

    /// The backend, chosen on first use. A poisoned lock is taken over: the backend is replaced whole, never left
    /// half-changed.
    fn backend(&self) -> Result<MutexGuard<'_, Backend>, CommandError> {
        let mut backend = self.backend.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(*backend, Backend::Unchosen) {
            *backend = match OsStore::open() {
                Ok(store) => {
                    tracing::info!("secrets are kept in the operating system's credential store");
                    Backend::Os(Arc::new(store))
                }
                Err(noila_secrets::Error::Unavailable { reason }) => {
                    tracing::info!(
                        "no credential store is available ({reason}); secrets are kept in the vault {}",
                        self.vault_path.display()
                    );
                    Backend::Vault(None)
                }
                Err(error) => return Err(secrets_error(&error)),
            };
        }
        Ok(backend)
    }

    /// Where secrets are kept, and whether the vault is unlocked.
    pub fn status(&self) -> Result<SecretStoreStatus, CommandError> {
        Ok(match &*self.backend()? {
            Backend::Unchosen | Backend::Os(_) => SecretStoreStatus::Os,
            Backend::Vault(Some(_)) => SecretStoreStatus::Vault {
                state: VaultState::Unlocked,
            },
            Backend::Vault(None) => SecretStoreStatus::Vault {
                state: if self.vault_path.exists() {
                    VaultState::Locked
                } else {
                    VaultState::Missing
                },
            },
        })
    }

    /// Creates the vault with a new master password and keeps it unlocked.
    pub fn create_vault(&self, master_password: &Secret) -> Result<(), CommandError> {
        let mut backend = self.backend()?;
        let Backend::Vault(slot) = &mut *backend else {
            return Err(no_vault());
        };
        if master_password.expose().chars().count() < MIN_MASTER_PASSWORD_CHARS {
            return Err(CommandError::new(
                "SECRETS_MASTER_PASSWORD_TOO_SHORT",
                format!(
                    "The master password must have at least {MIN_MASTER_PASSWORD_CHARS} characters."
                ),
            ));
        }
        let vault = Vault::create(&self.vault_path, master_password)
            .map_err(|error| secrets_error(&error))?;
        tracing::info!("created the vault {}", self.vault_path.display());
        *slot = Some(Arc::new(vault));
        Ok(())
    }

    /// Unlocks the vault until Noila exits.
    pub fn unlock_vault(&self, master_password: &Secret) -> Result<(), CommandError> {
        let mut backend = self.backend()?;
        let Backend::Vault(slot) = &mut *backend else {
            return Err(no_vault());
        };
        let vault = Vault::open(&self.vault_path, master_password)
            .map_err(|error| secrets_error(&error))?;
        tracing::info!("unlocked the vault {}", self.vault_path.display());
        *slot = Some(Arc::new(vault));
        Ok(())
    }

    /// The store to read and write secrets in. Fails while the vault is missing or locked.
    fn store(&self) -> Result<Arc<dyn SecretStore>, CommandError> {
        match &*self.backend()? {
            Backend::Os(store) => Ok(Arc::clone(store)),
            Backend::Vault(Some(vault)) => Ok(Arc::clone(vault) as Arc<dyn SecretStore>),
            Backend::Vault(None) if self.vault_path.exists() => Err(vault_locked()),
            Backend::Vault(None) | Backend::Unchosen => Err(CommandError::new(
                "SECRETS_VAULT_MISSING",
                "This system has no credential store. Create a master password to keep secrets in an \
                 encrypted vault.",
            )),
        }
    }

    /// Runs `call` on the store. A vault that another file replaced is locked again, so the UI asks for its master
    /// password.
    fn call_store<T>(
        &self,
        call: impl FnOnce(&dyn SecretStore) -> Result<T, noila_secrets::Error>,
    ) -> Result<T, CommandError> {
        let store = self.store()?;
        call(store.as_ref()).map_err(|error| {
            if matches!(error, noila_secrets::Error::VaultReplaced { .. }) {
                let mut backend = self.backend.lock().unwrap_or_else(PoisonError::into_inner);
                if let Backend::Vault(slot) = &mut *backend {
                    *slot = None;
                }
                return vault_locked();
            }
            secrets_error(&error)
        })
    }

    /// Stores `secret` under a new ID and returns the ID.
    pub fn add(&self, secret: &Secret) -> Result<SecretId, CommandError> {
        let id = SecretId::generate().map_err(|error| secrets_error(&error))?;
        self.call_store(|store| store.set(&id, secret))?;
        Ok(id)
    }

    /// Replaces the secret stored under `id`.
    pub fn replace(&self, id: &SecretId, secret: &Secret) -> Result<(), CommandError> {
        self.call_store(|store| store.set(id, secret))
    }

    /// The secret stored under `id`, or `None`.
    pub fn get(&self, id: &SecretId) -> Result<Option<Secret>, CommandError> {
        self.call_store(|store| store.get(id))
    }

    /// Removes the secret stored under `id`.
    pub fn remove(&self, id: &SecretId) -> Result<(), CommandError> {
        self.call_store(|store| store.delete(id))
    }
}

/// Runs `work` with the app's credentials on a blocking thread.
async fn blocking<T: Send + 'static>(
    app: tauri::AppHandle,
    work: impl FnOnce(&Credentials) -> Result<T, CommandError> + Send + 'static,
) -> Result<T, CommandError> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || work(&app.state::<Credentials>()))
        .await
        .unwrap_or_else(|error| {
            Err(
                CommandError::new("TASK_FAILED", "The operation stopped unexpectedly.")
                    .with_detail(error.to_string()),
            )
        })
}

/// Where this run keeps secrets, and whether the vault is unlocked.
#[tauri::command]
#[specta::specta]
pub async fn get_secret_store_status(
    app: tauri::AppHandle,
) -> Result<SecretStoreStatus, CommandError> {
    blocking(app, Credentials::status).await
}

/// Creates the vault with a new master password, on a system without a credential store.
#[tauri::command]
#[specta::specta]
pub async fn create_vault(
    app: tauri::AppHandle,
    master_password: Password,
) -> Result<(), CommandError> {
    blocking(app, move |credentials| {
        credentials.create_vault(master_password.secret())
    })
    .await
}

/// Unlocks the vault until Noila exits.
#[tauri::command]
#[specta::specta]
pub async fn unlock_vault(
    app: tauri::AppHandle,
    master_password: Password,
) -> Result<(), CommandError> {
    blocking(app, move |credentials| {
        credentials.unlock_vault(master_password.secret())
    })
    .await
}

fn no_vault() -> CommandError {
    CommandError::new(
        "SECRETS_NO_VAULT",
        "Secrets are kept in the operating system's credential store; there is no vault to create or unlock.",
    )
}

fn vault_locked() -> CommandError {
    CommandError::new(
        "SECRETS_VAULT_LOCKED",
        "The vault is locked. Enter the master password to unlock it.",
    )
}

/// The command error for a secrets error. The crate's messages never contain a secret (ADR-0020).
pub fn secrets_error(error: &noila_secrets::Error) -> CommandError {
    use noila_secrets::Error;
    let code = match error {
        Error::WrongMasterPassword { .. } => "SECRETS_WRONG_MASTER_PASSWORD",
        Error::EmptyMasterPassword => "SECRETS_MASTER_PASSWORD_TOO_SHORT",
        Error::VaultExists { .. } => "SECRETS_VAULT_EXISTS",
        Error::StoreLocked { .. } => "SECRETS_STORE_LOCKED",
        Error::TooLarge { .. } => "SECRETS_TOO_LARGE",
        Error::Damaged { .. } => "SECRETS_DAMAGED",
        Error::DamagedVault { .. } | Error::NotAVault { .. } | Error::UnsupportedVault { .. } => {
            "SECRETS_VAULT_UNREADABLE"
        }
        _ => "SECRETS_FAILED",
    };
    CommandError::new(code, error.to_string())
}

#[cfg(test)]
mod tests;
