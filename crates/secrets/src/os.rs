//! The operating system's credential store (MASTER.md §7.8, ADR-0006 point 5).
//!
//! One credential holds at most 2,560 bytes on Windows. A secret that fits in one credential, with a one-byte
//! header, is stored in the credential named after its ID ("inline"). A longer one is split into parts of
//! 2,560 bytes, each in its own credential, and the credential named after the ID holds only a header that
//! names the parts ("chunked"). The same limit applies on every platform, so the code is the same everywhere.
//!
//! The credential names (the "user" of a keyring entry, all under one service):
//! - `<id>`: the header, then the secret itself if it is inline;
//! - `<id>.<generation>.<index>`: the parts of a chunked secret. The generation is 16 random hexadecimal
//!   characters, new for every write.
//!
//! Replacing a chunked secret writes the new parts first, then the header that names them, then removes the old
//! parts. A failed write therefore leaves the old secret readable. A failed removal of old parts leaves them in
//! the store under a generation that no header names; it is logged.
//!
//! Calls are made one at a time in the process, through one lock for every [`OsStore`]. Windows Credential
//! Manager does not keep the order of calls made at the same time: measured in T2.4, eight threads that each
//! stored and deleted 30 credentials left 31 to 37 deleted credentials back in the store, and none with the
//! lock (ADR-0020). Other processes are not covered by the lock; see KI-23.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use keyring_core::{CredentialStore, Entry};
use noila_core::Secret;
use zeroize::Zeroizing;

use crate::error::store_error;
use crate::id::{hex, random};
use crate::{Error, MAX_SECRET_LEN, SecretId, SecretStore};

/// The service that Noila's credentials are stored under: the app identifier.
pub const APP_SERVICE: &str = "dev.noiladb.noila";

/// The largest value one credential holds on Windows: `CRED_MAX_CREDENTIAL_BLOB_SIZE`, 2,560 bytes.
pub(crate) const ENTRY_MAX: usize = 2_560;

const INLINE: u8 = 1;
const CHUNKED: u8 = 2;
const GENERATION_BYTES: usize = 8;
/// kind, generation, number of parts (u16), length (u32)
const CHUNKED_HEADER_LEN: usize = 1 + GENERATION_BYTES + 2 + 4;

/// Held for every call on the credential store; see the module documentation.
static CALLS: Mutex<()> = Mutex::new(());

/// Waits for the other calls on the credential store in this process. The lock guards no data, so a call that
/// panicked leaves nothing to repair.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    CALLS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The operating system's credential store.
pub struct OsStore {
    store: Arc<CredentialStore>,
    service: String,
}

impl OsStore {
    /// Opens the platform's store for Noila's service, [`APP_SERVICE`].
    ///
    /// # Errors
    ///
    /// [`Error::Unavailable`] if the platform has no store that Noila can use, for example Linux without a
    /// running Secret Service. The app then uses the [`Vault`](crate::Vault).
    pub fn open() -> Result<Self, Error> {
        Self::open_for(APP_SERVICE)
    }

    /// Opens the platform's store for another service name, so that tests never touch the app's credentials.
    ///
    /// # Errors
    ///
    /// As [`OsStore::open`].
    pub fn open_for(service: &str) -> Result<Self, Error> {
        Ok(Self::with_store(platform_store()?, service))
    }

    /// Uses the given store, such as `keyring_core`'s mock store in tests.
    pub fn with_store(store: Arc<CredentialStore>, service: &str) -> Self {
        Self {
            store,
            service: service.to_owned(),
        }
    }

    fn entry(&self, user: &str) -> Result<Entry, Error> {
        Entry::new_in_store(&self.store, &self.service, user).map_err(store_error)
    }

    /// The header and, for an inline secret, the secret. `None` if there is no credential.
    fn read_head(&self, id: &SecretId) -> Result<Option<Head>, Error> {
        let bytes = match self.entry(id.as_str())?.get_secret() {
            Ok(bytes) => Zeroizing::new(bytes),
            Err(keyring_core::Error::NoEntry) => return Ok(None),
            Err(error) => return Err(store_error(error)),
        };
        Head::parse(bytes)
            .map(Some)
            .map_err(|reason| damaged(id, reason))
    }

    fn write_parts(&self, id: &SecretId, chunked: &Chunked, secret: &[u8]) -> Result<(), Error> {
        for (index, part) in secret.chunks(ENTRY_MAX).enumerate() {
            let written = self
                .entry(&chunked.part_name(id, index))
                .and_then(|entry| entry.set_secret(part).map_err(store_error));
            if let Err(error) = written {
                self.remove_parts(id, chunked, index);
                return Err(error);
            }
        }
        Ok(())
    }

    /// Removes the first `count` parts of a chunked secret, ignoring parts that do not exist. Returns how many
    /// could not be removed.
    fn remove_parts(&self, id: &SecretId, chunked: &Chunked, count: usize) -> usize {
        (0..count)
            .filter(|&index| {
                self.entry(&chunked.part_name(id, index))
                    .and_then(|entry| remove(&entry))
                    .is_err()
            })
            .count()
    }

    /// Removes the parts of the secret that a write replaced. A failure is logged, not returned: the new secret
    /// is stored.
    fn remove_old(&self, id: &SecretId, old: Option<&Head>) {
        if let Some(Head::Chunked(old)) = old {
            let left = self.remove_parts(id, old, old.parts);
            if left > 0 {
                tracing::warn!(
                    left,
                    "parts of a replaced secret could not be removed from the credential store"
                );
            }
        }
    }

    /// The header, ignoring one that cannot be read: its parts, if any, cannot be found.
    fn read_head_for_replacing(&self, id: &SecretId) -> Result<Option<Head>, Error> {
        match self.read_head(id) {
            Err(Error::Damaged { .. }) => Ok(None),
            other => other,
        }
    }
}

impl SecretStore for OsStore {
    fn get(&self, id: &SecretId) -> Result<Option<Secret>, Error> {
        let _calls = one_at_a_time();
        let bytes = match self.read_head(id)? {
            None => return Ok(None),
            Some(Head::Inline(secret)) => secret,
            Some(Head::Chunked(chunked)) => {
                let mut secret = Zeroizing::new(Vec::with_capacity(chunked.len));
                for index in 0..chunked.parts {
                    let part = match self.entry(&chunked.part_name(id, index))?.get_secret() {
                        Ok(part) => Zeroizing::new(part),
                        Err(keyring_core::Error::NoEntry) => {
                            return Err(damaged(id, "a part of it is missing"));
                        }
                        Err(error) => return Err(store_error(error)),
                    };
                    let expected = (chunked.len - secret.len()).min(ENTRY_MAX);
                    if part.len() != expected {
                        return Err(damaged(id, "a part of it has the wrong length"));
                    }
                    secret.extend_from_slice(&part);
                }
                secret
            }
        };
        text(id, bytes).map(Some)
    }

    fn set(&self, id: &SecretId, secret: &Secret) -> Result<(), Error> {
        let bytes = secret.expose().as_bytes();
        if bytes.len() > MAX_SECRET_LEN {
            return Err(Error::TooLarge {
                len: bytes.len(),
                max: MAX_SECRET_LEN,
            });
        }
        let _calls = one_at_a_time();
        let old = self.read_head_for_replacing(id)?;
        if bytes.len() < ENTRY_MAX {
            let mut head = Zeroizing::new(Vec::with_capacity(1 + bytes.len()));
            head.push(INLINE);
            head.extend_from_slice(bytes);
            self.entry(id.as_str())?
                .set_secret(&head)
                .map_err(store_error)?;
        } else {
            let chunked = Chunked {
                generation: new_generation(old.as_ref())?,
                parts: bytes.len().div_ceil(ENTRY_MAX),
                len: bytes.len(),
            };
            self.write_parts(id, &chunked, bytes)?;
            let head = self
                .entry(id.as_str())
                .and_then(|entry| entry.set_secret(&chunked.encode()).map_err(store_error));
            if let Err(error) = head {
                self.remove_parts(id, &chunked, chunked.parts);
                return Err(error);
            }
        }
        self.remove_old(id, old.as_ref());
        Ok(())
    }

    fn delete(&self, id: &SecretId) -> Result<(), Error> {
        let _calls = one_at_a_time();
        if let Some(Head::Chunked(chunked)) = self.read_head_for_replacing(id)? {
            // The parts go first: if one cannot be removed, the header still names it, and deleting again
            // retries.
            for index in 0..chunked.parts {
                remove(&self.entry(&chunked.part_name(id, index))?)?;
            }
        }
        remove(&self.entry(id.as_str())?)
    }
}

impl fmt::Debug for OsStore {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OsStore")
            .field("service", &self.service)
            .finish_non_exhaustive()
    }
}

/// What the credential named after an ID holds.
enum Head {
    Inline(Zeroizing<Vec<u8>>),
    Chunked(Chunked),
}

struct Chunked {
    generation: [u8; GENERATION_BYTES],
    parts: usize,
    len: usize,
}

impl Head {
    fn parse(mut bytes: Zeroizing<Vec<u8>>) -> Result<Self, &'static str> {
        match bytes.first() {
            Some(&INLINE) => {
                bytes.remove(0);
                Ok(Self::Inline(bytes))
            }
            Some(&CHUNKED) => Chunked::decode(&bytes).map(Self::Chunked),
            _ => Err("it was not written by Noila"),
        }
    }
}

impl Chunked {
    fn part_name(&self, id: &SecretId, index: usize) -> String {
        format!("{id}.{}.{index}", hex(&self.generation))
    }

    fn encode(&self) -> Vec<u8> {
        let mut head = Vec::with_capacity(CHUNKED_HEADER_LEN);
        head.push(CHUNKED);
        head.extend_from_slice(&self.generation);
        // Both fit: MAX_SECRET_LEN bounds them.
        head.extend_from_slice(&u16::try_from(self.parts).unwrap_or(u16::MAX).to_le_bytes());
        head.extend_from_slice(&u32::try_from(self.len).unwrap_or(u32::MAX).to_le_bytes());
        head
    }

    fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        let malformed = "its header is malformed";
        let [CHUNKED, rest @ ..] = bytes else {
            return Err(malformed);
        };
        let (generation, rest) = rest
            .split_first_chunk::<GENERATION_BYTES>()
            .ok_or(malformed)?;
        let [p0, p1, l0, l1, l2, l3] = rest else {
            return Err(malformed);
        };
        let parts = usize::from(u16::from_le_bytes([*p0, *p1]));
        let len =
            usize::try_from(u32::from_le_bytes([*l0, *l1, *l2, *l3])).map_err(|_| malformed)?;
        if !(ENTRY_MAX..=MAX_SECRET_LEN).contains(&len) || parts != len.div_ceil(ENTRY_MAX) {
            return Err(malformed);
        }
        Ok(Self {
            generation: *generation,
            parts,
            len,
        })
    }
}

/// A generation that differs from the replaced secret's, so that its parts are never overwritten in place.
fn new_generation(old: Option<&Head>) -> Result<[u8; GENERATION_BYTES], Error> {
    loop {
        let generation = random::<GENERATION_BYTES>()?;
        if !matches!(old, Some(Head::Chunked(old)) if old.generation == generation) {
            return Ok(generation);
        }
    }
}

/// Deletes a credential; one that does not exist counts as deleted.
fn remove(entry: &Entry) -> Result<(), Error> {
    match entry.delete_credential() {
        Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
        Err(error) => Err(store_error(error)),
    }
}

fn damaged(id: &SecretId, reason: &'static str) -> Error {
    Error::Damaged {
        id: id.to_string(),
        reason,
    }
}

/// The secret as text, reusing the buffer so that no unwiped copy is made.
pub(crate) fn text(id: &SecretId, mut bytes: Zeroizing<Vec<u8>>) -> Result<Secret, Error> {
    let owned = std::mem::take(&mut *bytes);
    match String::from_utf8(owned) {
        Ok(text) => Ok(Secret::new(text)),
        Err(error) => {
            // Wipe the bytes that the error hands back.
            drop(Zeroizing::new(error.into_bytes()));
            Err(damaged(id, "it is not UTF-8 text"))
        }
    }
}

/// The platform's credential store.
fn platform_store() -> Result<Arc<CredentialStore>, Error> {
    let unavailable = |error: keyring_core::Error| Error::Unavailable {
        reason: crate::error::store_error(error).to_string(),
    };
    #[cfg(windows)]
    {
        let store: Arc<CredentialStore> =
            windows_native_keyring_store::Store::new().map_err(unavailable)?;
        Ok(store)
    }
    #[cfg(target_os = "linux")]
    {
        let store: Arc<CredentialStore> =
            zbus_secret_service_keyring_store::Store::new().map_err(unavailable)?;
        Ok(store)
    }
    #[cfg(target_os = "macos")]
    {
        let store: Arc<CredentialStore> =
            apple_native_keyring_store::keychain::Store::new().map_err(unavailable)?;
        Ok(store)
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = unavailable;
        Err(Error::Unavailable {
            reason: "Noila has no credential store for this platform".to_owned(),
        })
    }
}
