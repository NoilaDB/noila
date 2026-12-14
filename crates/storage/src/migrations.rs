//! Forward-only schema migrations (MASTER.md §7.7).
//!
//! The schema version is SQLite's `user_version`. Migration `n` takes the schema from version `n - 1` to `n`.
//! Each migration runs in its own transaction, together with the update of `user_version`, so a failed
//! migration leaves the file at the previous version.
//!
//! Rules for changing the schema:
//! - Add a new migration with the next version. Never edit or remove one that has been committed.
//! - Add the schema snapshot `schema/vNNNN.sql` for the new version; the tests compare against it.
//! - Migration SQL contains no `BEGIN` or `COMMIT`; the runner owns the transaction.

use rusqlite::{Connection, TransactionBehavior};

use crate::{APPLICATION_ID, Error, Result};

pub(crate) struct Migration {
    pub(crate) version: u32,
    pub(crate) name: &'static str,
    pub(crate) sql: &'static str,
}

pub(crate) const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "settings",
        sql: include_str!("../migrations/0001_settings.sql"),
    },
    Migration {
        version: 2,
        name: "connections",
        sql: include_str!("../migrations/0002_connections.sql"),
    },
    Migration {
        version: 3,
        name: "ssh",
        sql: include_str!("../migrations/0003_ssh.sql"),
    },
];

/// The schema version this build of Noila writes: the version of the last migration.
pub const SCHEMA_VERSION: u32 = 3;

pub(crate) fn schema_version(connection: &Connection) -> Result<u32> {
    let found: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    u32::try_from(found).map_err(|_| Error::InvalidSchemaVersion { found })
}

/// Applies the migrations after the file's current version, up to and including `target`, one by one.
/// Returns the versions that were applied.
///
/// The version is read inside each migration's write transaction, so two app instances that open the same
/// new file at the same time cannot both apply a migration: the second one waits for the lock and then sees
/// the new version.
pub(crate) fn migrate(
    connection: &mut Connection,
    migrations: &[Migration],
    target: u32,
) -> Result<Vec<u32>> {
    let supported = migrations.last().map_or(0, |migration| migration.version);
    let mut applied = Vec::new();
    loop {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = schema_version(&transaction)?;
        if current > supported {
            return Err(Error::NewerSchema {
                found: current,
                supported,
            });
        }
        let next = migrations
            .iter()
            .find(|migration| migration.version == current + 1 && migration.version <= target);
        let Some(migration) = next else {
            // Nothing was written; dropping the transaction ends it.
            break;
        };
        transaction
            .execute_batch(migration.sql)
            .map_err(|source| Error::Migration {
                version: migration.version,
                name: migration.name,
                source,
            })?;
        transaction.pragma_update(None, "user_version", migration.version)?;
        // The first migration also marks the file as Noila's; later ones write the same value.
        transaction.pragma_update(None, "application_id", APPLICATION_ID)?;
        transaction.commit()?;
        applied.push(migration.version);
    }
    Ok(applied)
}
