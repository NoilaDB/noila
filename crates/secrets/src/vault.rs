//! The encrypted vault (MASTER.md §7.8): for systems without a credential store.
//!
//! One file. Every write replaces it whole, through a temporary file in the same directory that is renamed over
//! it, so a crash leaves either the old or the new vault. A lock file next to it (`<file>.lock`) keeps two Noila
//! instances from writing at the same time, and every call reads the file again, so each instance sees the
//! other's changes. Only the derived key stays in memory while the vault is unlocked; secrets are decrypted for
//! one call and wiped afterwards.
//!
//! The file, all numbers little-endian:
//!
//! | Bytes | Field |
//! |---|---|
//! | 8 | `NOILAVLT` |
//! | 2 | format version, 1 |
//! | 1 | key derivation, 1 = Argon2id version 0x13 |
//! | 4 | Argon2id memory in KiB |
//! | 4 | Argon2id passes |
//! | 4 | Argon2id lanes |
//! | 16 | salt |
//! | 24 | nonce |
//! | rest | XChaCha20-Poly1305 ciphertext and tag; the bytes above are its associated data |
//!
//! The plaintext: the number of secrets (u32), then for each one its ID (32 bytes), its length (u32) and its
//! bytes. A new nonce is drawn for every write; the salt and the key stay until the vault is created again.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{AeadInOut, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use noila_core::Secret;
use zeroize::Zeroizing;

use crate::id::random;
use crate::os::text;
use crate::{Error, MAX_SECRET_LEN, SecretId, SecretStore};

const MAGIC: &[u8; 8] = b"NOILAVLT";
const VERSION: u16 = 1;
const KDF_ARGON2ID: u8 = 1;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 24;
const KEY_LEN: usize = 32;
const TAG_LEN: usize = 16;
const HEADER_LEN: usize = 8 + 2 + 1 + 4 + 4 + 4 + SALT_LEN + NONCE_LEN;
const ID_LEN: usize = 32;

/// The Argon2id settings of new vaults: 64 MiB, 3 passes, 1 lane (RFC 9106's second recommendation, with one
/// lane because the `argon2` crate computes lanes one after another).
pub(crate) const DEFAULT_KDF: Kdf = Kdf {
    memory_kib: 64 * 1024,
    passes: 3,
    lanes: 1,
};

/// The weakest settings a vault may have: OWASP's minimum for Argon2id, 19 MiB and 2 passes. A vault with
/// weaker settings was not made by Noila and is refused. The crate's own tests use cheap settings.
const MIN_MEMORY_KIB: u32 = if cfg!(test) { 8 } else { 19 * 1024 };
const MIN_PASSES: u32 = if cfg!(test) { 1 } else { 2 };
/// The strongest settings a vault may have, so that a crafted file cannot make unlocking take all memory or
/// hours: 1 GiB, 16 passes, 8 lanes.
const MAX_MEMORY_KIB: u32 = 1024 * 1024;
const MAX_PASSES: u32 = 16;
const MAX_LANES: u32 = 8;

/// Argon2id settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Kdf {
    pub(crate) memory_kib: u32,
    pub(crate) passes: u32,
    pub(crate) lanes: u32,
}

/// The encrypted vault, unlocked.
pub struct Vault {
    path: PathBuf,
    lock_path: PathBuf,
    kdf: Kdf,
    salt: [u8; SALT_LEN],
    key: Zeroizing<[u8; KEY_LEN]>,
}

impl Vault {
    /// Creates an empty vault at `path`, encrypted under a key derived from `master_password`, and returns it
    /// unlocked.
    ///
    /// # Errors
    ///
    /// [`Error::EmptyMasterPassword`]; [`Error::VaultExists`] if a file is already at `path`; [`Error::Io`].
    pub fn create(path: &Path, master_password: &Secret) -> Result<Self, Error> {
        Self::create_with(path, master_password, DEFAULT_KDF)
    }

    pub(crate) fn create_with(
        path: &Path,
        master_password: &Secret,
        kdf: Kdf,
    ) -> Result<Self, Error> {
        if master_password.expose().is_empty() {
            return Err(Error::EmptyMasterPassword);
        }
        let lock_path = lock_path(path);
        let _lock = FileLock::exclusive(&lock_path)?;
        if fs::exists(path).map_err(|error| Error::io("checking", path, error))? {
            return Err(Error::VaultExists {
                path: path.to_owned(),
            });
        }
        let salt = random::<SALT_LEN>()?;
        let key = derive_key(path, master_password, kdf, &salt)?;
        let vault = Self {
            path: path.to_owned(),
            lock_path,
            kdf,
            salt,
            key,
        };
        vault.write(&Entries::default())?;
        Ok(vault)
    }

    /// Unlocks the vault at `path` with `master_password`.
    ///
    /// # Errors
    ///
    /// - [`Error::WrongMasterPassword`] if the password does not open it, or the file is damaged;
    /// - [`Error::NotAVault`] or [`Error::UnsupportedVault`] for a file that this version cannot read;
    /// - [`Error::EmptyMasterPassword`]; [`Error::Io`].
    pub fn open(path: &Path, master_password: &Secret) -> Result<Self, Error> {
        if master_password.expose().is_empty() {
            return Err(Error::EmptyMasterPassword);
        }
        let lock_path = lock_path(path);
        let bytes = {
            let _lock = FileLock::shared(&lock_path)?;
            fs::read(path).map_err(|error| Error::io("reading", path, error))?
        };
        let header = Header::parse(path, &bytes)?;
        let key = derive_key(path, master_password, header.kdf, &header.salt)?;
        let vault = Self {
            path: path.to_owned(),
            lock_path,
            kdf: header.kdf,
            salt: header.salt,
            key,
        };
        // Proves the password, and that the contents can be read.
        vault.decrypt(&header, &bytes)?;
        Ok(vault)
    }

    /// The vault file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn lock(&self) -> Result<FileLock, Error> {
        FileLock::exclusive(&self.lock_path)
    }

    /// Reads and decrypts the file. Call with the lock held.
    fn read(&self) -> Result<Entries, Error> {
        let bytes =
            fs::read(&self.path).map_err(|error| Error::io("reading", &self.path, error))?;
        let header = Header::parse(&self.path, &bytes)?;
        if header.kdf != self.kdf || header.salt != self.salt {
            return Err(Error::VaultReplaced {
                path: self.path.clone(),
            });
        }
        self.decrypt(&header, &bytes)
    }

    fn decrypt(&self, header: &Header, bytes: &[u8]) -> Result<Entries, Error> {
        let (associated, ciphertext) = bytes.split_at(HEADER_LEN);
        let mut plaintext = Zeroizing::new(Vec::from(ciphertext));
        self.cipher()?
            .decrypt_in_place(&XNonce::from(header.nonce), associated, &mut *plaintext)
            .map_err(|_| Error::WrongMasterPassword {
                path: self.path.clone(),
            })?;
        Entries::parse(&plaintext)
            .ok_or_else(|| self.damaged("it decrypted, but its contents are malformed"))
    }

    /// Encrypts `entries` and replaces the file. Call with the lock held.
    fn write(&self, entries: &Entries) -> Result<(), Error> {
        let nonce = random::<NONCE_LEN>()?;
        let mut header = Vec::with_capacity(HEADER_LEN);
        header.extend_from_slice(MAGIC);
        header.extend_from_slice(&VERSION.to_le_bytes());
        header.push(KDF_ARGON2ID);
        header.extend_from_slice(&self.kdf.memory_kib.to_le_bytes());
        header.extend_from_slice(&self.kdf.passes.to_le_bytes());
        header.extend_from_slice(&self.kdf.lanes.to_le_bytes());
        header.extend_from_slice(&self.salt);
        header.extend_from_slice(&nonce);

        // Room for the tag up front, so that the buffer with the plaintext is never reallocated.
        let mut buffer = Zeroizing::new(Vec::with_capacity(entries.encoded_len() + TAG_LEN));
        entries.encode(&mut buffer);
        self.cipher()?
            .encrypt_in_place(&XNonce::from(nonce), &header, &mut *buffer)
            .map_err(|_| self.damaged("its contents are too large to encrypt"))?;

        let temporary = temporary_path(&self.path);
        let written = (|| {
            let mut file = File::create(&temporary)?;
            file.write_all(&header)?;
            file.write_all(&buffer)?;
            file.sync_all()
        })();
        if let Err(error) = written {
            let _ = fs::remove_file(&temporary);
            return Err(Error::io("writing", &temporary, error));
        }
        fs::rename(&temporary, &self.path).map_err(|error| {
            let _ = fs::remove_file(&temporary);
            Error::io("replacing", &self.path, error)
        })
    }

    fn cipher(&self) -> Result<XChaCha20Poly1305, Error> {
        XChaCha20Poly1305::new_from_slice(&self.key[..])
            .map_err(|_| self.damaged("its key has the wrong length"))
    }

    fn damaged(&self, reason: &'static str) -> Error {
        Error::DamagedVault {
            path: self.path.clone(),
            reason,
        }
    }
}

impl SecretStore for Vault {
    fn get(&self, id: &SecretId) -> Result<Option<Secret>, Error> {
        let mut entries = {
            let _lock = FileLock::shared(&self.lock_path)?;
            self.read()?
        };
        match entries.remove(id) {
            Some(bytes) => text(id, bytes).map(Some),
            None => Ok(None),
        }
    }

    fn set(&self, id: &SecretId, secret: &Secret) -> Result<(), Error> {
        let bytes = secret.expose().as_bytes();
        if bytes.len() > MAX_SECRET_LEN {
            return Err(Error::TooLarge {
                len: bytes.len(),
                max: MAX_SECRET_LEN,
            });
        }
        let _lock = self.lock()?;
        let mut entries = self.read()?;
        entries.remove(id);
        entries.0.push((id.clone(), Zeroizing::new(bytes.to_vec())));
        self.write(&entries)
    }

    fn delete(&self, id: &SecretId) -> Result<(), Error> {
        let _lock = self.lock()?;
        let mut entries = self.read()?;
        if entries.remove(id).is_some() {
            self.write(&entries)?;
        }
        Ok(())
    }
}

impl fmt::Debug for Vault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Vault")
            .field("path", &self.path)
            .field("kdf", &self.kdf)
            .finish_non_exhaustive()
    }
}

/// The header of a vault file.
struct Header {
    kdf: Kdf,
    salt: [u8; SALT_LEN],
    nonce: [u8; NONCE_LEN],
}

impl Header {
    fn parse(path: &Path, bytes: &[u8]) -> Result<Self, Error> {
        let not_a_vault = || Error::NotAVault {
            path: path.to_owned(),
        };
        let unsupported = |reason: String| Error::UnsupportedVault {
            path: path.to_owned(),
            reason,
        };
        let (magic, rest) = bytes.split_first_chunk::<8>().ok_or_else(not_a_vault)?;
        if magic != MAGIC {
            return Err(not_a_vault());
        }
        let (version, rest) = rest.split_first_chunk::<2>().ok_or_else(not_a_vault)?;
        let version = u16::from_le_bytes(*version);
        if version != VERSION {
            return Err(unsupported(format!("format version {version}")));
        }
        if bytes.len() < HEADER_LEN + TAG_LEN {
            return Err(not_a_vault());
        }
        let mut reader = Reader { path, bytes: rest };
        let kdf_id = reader.array::<1>()?[0];
        if kdf_id != KDF_ARGON2ID {
            return Err(unsupported(format!("key derivation {kdf_id}")));
        }
        let kdf = Kdf {
            memory_kib: u32::from_le_bytes(reader.array()?),
            passes: u32::from_le_bytes(reader.array()?),
            lanes: u32::from_le_bytes(reader.array()?),
        };
        let in_range = (MIN_MEMORY_KIB..=MAX_MEMORY_KIB).contains(&kdf.memory_kib)
            && (MIN_PASSES..=MAX_PASSES).contains(&kdf.passes)
            && (1..=MAX_LANES).contains(&kdf.lanes);
        if !in_range {
            return Err(unsupported(format!(
                "Argon2id with {} KiB, {} passes and {} lanes",
                kdf.memory_kib, kdf.passes, kdf.lanes
            )));
        }
        Ok(Self {
            kdf,
            salt: reader.array()?,
            nonce: reader.array()?,
        })
    }
}

/// Reads fixed-size fields; the caller checked the length first.
struct Reader<'a> {
    path: &'a Path,
    bytes: &'a [u8],
}

impl Reader<'_> {
    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let (field, rest) =
            self.bytes
                .split_first_chunk::<N>()
                .ok_or_else(|| Error::NotAVault {
                    path: self.path.to_owned(),
                })?;
        self.bytes = rest;
        Ok(*field)
    }
}

/// The decrypted secrets, wiped when dropped.
#[derive(Default)]
struct Entries(Vec<(SecretId, Zeroizing<Vec<u8>>)>);

impl Entries {
    fn remove(&mut self, id: &SecretId) -> Option<Zeroizing<Vec<u8>>> {
        let index = self.0.iter().position(|(stored, _)| stored == id)?;
        Some(self.0.swap_remove(index).1)
    }

    fn encoded_len(&self) -> usize {
        4 + self
            .0
            .iter()
            .map(|(_, secret)| ID_LEN + 4 + secret.len())
            .sum::<usize>()
    }

    fn encode(&self, buffer: &mut Vec<u8>) {
        // Both fit: the number of secrets and each length are far below u32::MAX in practice, and set() bounds
        // each length by MAX_SECRET_LEN.
        buffer.extend_from_slice(
            &u32::try_from(self.0.len())
                .unwrap_or(u32::MAX)
                .to_le_bytes(),
        );
        for (id, secret) in &self.0 {
            buffer.extend_from_slice(id.as_str().as_bytes());
            buffer.extend_from_slice(
                &u32::try_from(secret.len())
                    .unwrap_or(u32::MAX)
                    .to_le_bytes(),
            );
            buffer.extend_from_slice(secret);
        }
    }

    fn parse(mut bytes: &[u8]) -> Option<Self> {
        let count = take_u32(&mut bytes)?;
        let mut entries = Vec::new();
        for _ in 0..count {
            let (id, rest) = bytes.split_at_checked(ID_LEN)?;
            let id = SecretId::parse(std::str::from_utf8(id).ok()?).ok()?;
            bytes = rest;
            let len = usize::try_from(take_u32(&mut bytes)?).ok()?;
            if len > MAX_SECRET_LEN {
                return None;
            }
            let (secret, rest) = bytes.split_at_checked(len)?;
            entries.push((id, Zeroizing::new(secret.to_vec())));
            bytes = rest;
        }
        bytes.is_empty().then_some(Self(entries))
    }
}

fn take_u32(bytes: &mut &[u8]) -> Option<u32> {
    let (number, rest) = bytes.split_first_chunk::<4>()?;
    *bytes = rest;
    Some(u32::from_le_bytes(*number))
}

fn derive_key(
    path: &Path,
    master_password: &Secret,
    kdf: Kdf,
    salt: &[u8; SALT_LEN],
) -> Result<Zeroizing<[u8; KEY_LEN]>, Error> {
    let unsupported = |error: argon2::Error| Error::UnsupportedVault {
        path: path.to_owned(),
        reason: format!("Argon2id: {error}"),
    };
    let params =
        Params::new(kdf.memory_kib, kdf.passes, kdf.lanes, Some(KEY_LEN)).map_err(unsupported)?;
    let mut key = Zeroizing::new([0_u8; KEY_LEN]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(master_password.expose().as_bytes(), salt, &mut key[..])
        .map_err(unsupported)?;
    Ok(key)
}

fn lock_path(path: &Path) -> PathBuf {
    with_suffix(path, ".lock")
}

fn temporary_path(path: &Path) -> PathBuf {
    with_suffix(path, ".tmp")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// A lock on the lock file, released when dropped.
struct FileLock(File);

impl FileLock {
    fn exclusive(path: &Path) -> Result<Self, Error> {
        let file = Self::open(path)?;
        file.lock()
            .map_err(|error| Error::io("locking", path, error))?;
        Ok(Self(file))
    }

    fn shared(path: &Path) -> Result<Self, Error> {
        let file = Self::open(path)?;
        file.lock_shared()
            .map_err(|error| Error::io("locking", path, error))?;
        Ok(Self(file))
    }

    fn open(path: &Path) -> Result<File, Error> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|error| Error::io("opening", path, error))
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}
