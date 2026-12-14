//! Noila's app database (MASTER.md §7.7): one SQLite file in the OS app-data directory, with
//! forward-only migrations, a settings table, and saved connections with their groups. Later tasks add query
//! history, AI threads and the audit log. Secrets never enter this database; they are referenced by ID only (R6).

mod connections;
mod error;
mod migrations;
mod settings;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

pub use connections::{ConnectionFields, ConnectionRecord, GroupRecord, SshFields};
pub use error::{Error, Result};
pub use migrations::SCHEMA_VERSION;

/// The file name of the app database inside the app-data directory.
pub const DATABASE_FILE_NAME: &str = "noila.sqlite3";

/// SQLite's `application_id` for Noila's database: "NOIL" in ASCII. It tells a Noila database apart from
/// any other SQLite file.
pub const APPLICATION_ID: i32 = 0x4E4F_494C;

/// How long a write waits for a lock held by another connection, for example a second app instance.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// The open app database. All access goes through one connection behind a lock.
pub struct Storage {
    connection: Mutex<Connection>,
    path: PathBuf,
}

impl std::fmt::Debug for Storage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Storage")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl Storage {
    /// Opens the app database in `directory`, creating the directory and the file if needed, and migrates
    /// it to [`SCHEMA_VERSION`].
    pub fn open_in_dir(directory: &Path) -> Result<Self> {
        std::fs::create_dir_all(directory).map_err(|source| Error::CreateDirectory {
            path: directory.to_owned(),
            source,
        })?;
        Self::open(&directory.join(DATABASE_FILE_NAME))
    }

    /// Opens the app database at `path`, creating the file if needed, and migrates it to
    /// [`SCHEMA_VERSION`].
    ///
    /// Refuses, without changing the file, a SQLite file that is not a Noila database and a database
    /// written by a newer version of Noila.
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with(path, migrations::MIGRATIONS, SCHEMA_VERSION)
    }

    fn open_with(path: &Path, migrations: &[migrations::Migration], target: u32) -> Result<Self> {
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(BUSY_TIMEOUT)?;
        check_identity(&connection, path)?;
        connection.pragma_update(None, "foreign_keys", true)?;
        migrations::migrate(&mut connection, migrations, target)?;
        Ok(Self {
            connection: Mutex::new(connection),
            path: path.to_owned(),
        })
    }

    /// The path of the database file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The schema version of the open database.
    pub fn schema_version(&self) -> Result<u32> {
        migrations::schema_version(&self.lock())
    }

    /// Reads a setting. Returns `None` if it was never set.
    pub fn setting<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        settings::validate_key(key)?;
        let stored: Option<String> = self
            .lock()
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        stored
            .map(|json| {
                serde_json::from_str(&json).map_err(|source| Error::SettingValue {
                    key: key.to_owned(),
                    source,
                })
            })
            .transpose()
    }

    /// Stores a setting, replacing any earlier value.
    pub fn set_setting<T: Serialize + ?Sized>(&self, key: &str, value: &T) -> Result<()> {
        settings::validate_key(key)?;
        let json = serde_json::to_string(value).map_err(|source| Error::SettingValue {
            key: key.to_owned(),
            source,
        })?;
        self.lock().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, json],
        )?;
        Ok(())
    }

    /// Removes a setting. Returns whether it existed.
    pub fn remove_setting(&self, key: &str) -> Result<bool> {
        settings::validate_key(key)?;
        let removed = self
            .lock()
            .execute("DELETE FROM settings WHERE key = ?1", params![key])?;
        Ok(removed > 0)
    }

    /// The connection. A panic in another thread cannot leave a transaction open, because rusqlite rolls
    /// back an unfinished transaction when it is dropped, so a poisoned lock is safe to take over.
    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// Accepts a Noila database, or a new file (no schema, version 0, no application ID). Refuses anything else
/// before a single byte is written.
///
/// The three values are read in one statement, so they come from one snapshot. Another app instance may
/// commit migration 1 at any moment; with separate reads, this one could see no application ID yet but
/// already a schema version, and refuse a Noila database. The statement ends before `migrate` starts, so
/// no read lock is held when it asks for the write lock.
fn check_identity(connection: &Connection, path: &Path) -> Result<()> {
    let not_noila = || Error::NotNoilaDatabase {
        path: path.to_owned(),
    };
    let (application_id, version, objects): (i32, i64, i64) = connection
        .query_row(
            "SELECT (SELECT application_id FROM pragma_application_id),
                    (SELECT user_version FROM pragma_user_version),
                    (SELECT count(*) FROM sqlite_schema)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|error| {
            if error.sqlite_error_code() == Some(rusqlite::ErrorCode::NotADatabase) {
                not_noila()
            } else {
                Error::Sqlite(error)
            }
        })?;
    if application_id == APPLICATION_ID || (application_id == 0 && version == 0 && objects == 0) {
        return Ok(());
    }
    Err(not_noila())
}
