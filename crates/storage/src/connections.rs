//! Saved connections and their groups (MASTER.md §7.7, ADR-0021).
//!
//! A connection row holds settings and the IDs of its secrets, never a secret (R6). The values are plain text and
//! numbers: the app crate checks them and turns them into its own types, and the table's CHECK constraints refuse
//! what slips past it.

use rusqlite::{ErrorCode, OptionalExtension, Row, ToSql, ffi, params};

use crate::{Error, Result, Storage};

#[cfg(test)]
mod tests;

/// A group of connections in the sidebar. Groups do not nest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupRecord {
    /// 32 lowercase hexadecimal characters.
    pub id: String,
    /// Unique among the groups, ignoring the case of ASCII letters.
    pub name: String,
}

/// A saved connection: its ID and its fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionRecord {
    /// 32 lowercase hexadecimal characters.
    pub id: String,
    /// Everything else.
    pub fields: ConnectionFields,
}

/// The fields of a saved connection. None is a secret: the password and the client key are referenced by the IDs
/// of the credential store or the vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionFields {
    /// The group, or `None` outside any group.
    pub group_id: Option<String>,
    /// The name in the sidebar, 1 to 100 characters without surrounding spaces.
    pub name: String,
    /// One of the palette's color names, or `None`.
    pub color: Option<String>,
    /// Whether the connection is marked as production.
    pub production: bool,
    /// The driver, such as `mysql`.
    pub engine: String,
    /// The server's host name or IP address.
    pub host: String,
    /// The server's TCP port.
    pub port: u16,
    /// The user name.
    pub user: String,
    /// The database to use after connecting.
    pub database: Option<String>,
    /// The TLS mode in snake case, such as `verify_identity`.
    pub tls_mode: String,
    /// The path of a PEM file with CA certificates.
    pub tls_ca_file: Option<String>,
    /// The path of the client certificate's PEM file.
    pub tls_client_cert_file: Option<String>,
    /// The ID of the password's secret.
    pub password_secret: Option<String>,
    /// The ID of the client key's secret.
    pub client_key_secret: Option<String>,
    /// The SSH tunnel, or `None` for a direct connection (migration 3).
    pub ssh: Option<SshFields>,
}

/// The SSH tunnel of a saved connection. None is a secret: the password, the private key and its passphrase are
/// referenced by the IDs of the credential store or the vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshFields {
    /// The SSH server's host name or IP address.
    pub host: String,
    /// The SSH server's TCP port.
    pub port: u16,
    /// The user name on the SSH server.
    pub user: String,
    /// The login method: `password` or `private_key`.
    pub auth: String,
    /// The ID of the SSH password's secret; only with `password`.
    pub password_secret: Option<String>,
    /// The ID of the private key's secret; only with `private_key`.
    pub key_secret: Option<String>,
    /// The ID of the private key's passphrase; only with a key.
    pub passphrase_secret: Option<String>,
}

const CONNECTION_COLUMNS: &str = "id, group_id, name, color, production, engine, host, port, user_name, \
     database_name, tls_mode, tls_ca_file, tls_client_cert_file, password_secret, client_key_secret, ssh_host, \
     ssh_port, ssh_user_name, ssh_auth, ssh_password_secret, ssh_key_secret, ssh_passphrase_secret";

fn connection_from_row(row: &Row<'_>) -> rusqlite::Result<ConnectionRecord> {
    Ok(ConnectionRecord {
        id: row.get(0)?,
        fields: ConnectionFields {
            group_id: row.get(1)?,
            name: row.get(2)?,
            color: row.get(3)?,
            production: row.get(4)?,
            engine: row.get(5)?,
            host: row.get(6)?,
            port: row.get(7)?,
            user: row.get(8)?,
            database: row.get(9)?,
            tls_mode: row.get(10)?,
            tls_ca_file: row.get(11)?,
            tls_client_cert_file: row.get(12)?,
            password_secret: row.get(13)?,
            client_key_secret: row.get(14)?,
            ssh: ssh_from_row(row)?,
        },
    })
}

/// The SSH columns, which the table's checks keep all set or all NULL.
fn ssh_from_row(row: &Row<'_>) -> rusqlite::Result<Option<SshFields>> {
    let host: Option<String> = row.get(15)?;
    let Some(host) = host else {
        return Ok(None);
    };
    Ok(Some(SshFields {
        host,
        port: row.get(16)?,
        user: row.get(17)?,
        auth: row.get(18)?,
        password_secret: row.get(19)?,
        key_secret: row.get(20)?,
        passphrase_secret: row.get(21)?,
    }))
}

/// The extended result code of a failed constraint, if `error` is one.
fn constraint(error: &rusqlite::Error) -> Option<i32> {
    match error {
        rusqlite::Error::SqliteFailure(failure, _)
            if failure.code == ErrorCode::ConstraintViolation =>
        {
            Some(failure.extended_code)
        }
        _ => None,
    }
}

/// Turns a refused group name or an unknown group into their own errors.
fn group_error(error: rusqlite::Error, name: &str, group_id: Option<&str>) -> Error {
    match constraint(&error) {
        Some(ffi::SQLITE_CONSTRAINT_UNIQUE) => Error::GroupNameTaken {
            name: name.to_owned(),
        },
        Some(ffi::SQLITE_CONSTRAINT_FOREIGNKEY) => Error::GroupNotFound {
            id: group_id.unwrap_or_default().to_owned(),
        },
        _ => Error::Sqlite(error),
    }
}

/// The SSH columns as values: all `None` for a connection without a tunnel.
struct SshParams<'a> {
    host: Option<&'a String>,
    port: Option<u16>,
    user: Option<&'a String>,
    auth: Option<&'a String>,
    password_secret: Option<&'a String>,
    key_secret: Option<&'a String>,
    passphrase_secret: Option<&'a String>,
}

impl<'a> SshParams<'a> {
    fn of(fields: &'a ConnectionFields) -> Self {
        let ssh = fields.ssh.as_ref();
        Self {
            host: ssh.map(|ssh| &ssh.host),
            port: ssh.map(|ssh| ssh.port),
            user: ssh.map(|ssh| &ssh.user),
            auth: ssh.map(|ssh| &ssh.auth),
            password_secret: ssh.and_then(|ssh| ssh.password_secret.as_ref()),
            key_secret: ssh.and_then(|ssh| ssh.key_secret.as_ref()),
            passphrase_secret: ssh.and_then(|ssh| ssh.passphrase_secret.as_ref()),
        }
    }
}

/// The fields as named parameters, for the INSERT and the UPDATE.
fn named_fields<'a>(
    fields: &'a ConnectionFields,
    ssh: &'a SshParams<'a>,
) -> Vec<(&'static str, &'a dyn ToSql)> {
    vec![
        (":group_id", &fields.group_id),
        (":name", &fields.name),
        (":color", &fields.color),
        (":production", &fields.production),
        (":engine", &fields.engine),
        (":host", &fields.host),
        (":port", &fields.port),
        (":user_name", &fields.user),
        (":database_name", &fields.database),
        (":tls_mode", &fields.tls_mode),
        (":tls_ca_file", &fields.tls_ca_file),
        (":tls_client_cert_file", &fields.tls_client_cert_file),
        (":password_secret", &fields.password_secret),
        (":client_key_secret", &fields.client_key_secret),
        (":ssh_host", &ssh.host),
        (":ssh_port", &ssh.port),
        (":ssh_user_name", &ssh.user),
        (":ssh_auth", &ssh.auth),
        (":ssh_password_secret", &ssh.password_secret),
        (":ssh_key_secret", &ssh.key_secret),
        (":ssh_passphrase_secret", &ssh.passphrase_secret),
    ]
}

impl Storage {
    /// Every group, by name.
    pub fn groups(&self) -> Result<Vec<GroupRecord>> {
        let connection = self.lock();
        let mut statement =
            connection.prepare("SELECT id, name FROM connection_groups ORDER BY name, id")?;
        let groups = statement
            .query_map([], |row| {
                Ok(GroupRecord {
                    id: row.get(0)?,
                    name: row.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(groups)
    }

    /// Adds a group.
    ///
    /// # Errors
    ///
    /// [`Error::GroupNameTaken`] if another group has the name, ignoring the case of ASCII letters.
    pub fn create_group(&self, name: &str) -> Result<GroupRecord> {
        let id: String = self
            .lock()
            .query_row(
                "INSERT INTO connection_groups (name) VALUES (?1) RETURNING id",
                params![name],
                |row| row.get(0),
            )
            .map_err(|error| group_error(error, name, None))?;
        Ok(GroupRecord {
            id,
            name: name.to_owned(),
        })
    }

    /// Renames a group.
    ///
    /// # Errors
    ///
    /// [`Error::GroupNotFound`], or [`Error::GroupNameTaken`] if another group has the name.
    pub fn rename_group(&self, id: &str, name: &str) -> Result<GroupRecord> {
        let changed = self
            .lock()
            .execute(
                "UPDATE connection_groups SET name = ?1 WHERE id = ?2",
                params![name, id],
            )
            .map_err(|error| group_error(error, name, None))?;
        if changed == 0 {
            return Err(Error::GroupNotFound { id: id.to_owned() });
        }
        Ok(GroupRecord {
            id: id.to_owned(),
            name: name.to_owned(),
        })
    }

    /// Removes a group. Its connections stay, outside any group.
    ///
    /// # Errors
    ///
    /// [`Error::GroupNotFound`].
    pub fn delete_group(&self, id: &str) -> Result<()> {
        let removed = self
            .lock()
            .execute("DELETE FROM connection_groups WHERE id = ?1", params![id])?;
        if removed == 0 {
            return Err(Error::GroupNotFound { id: id.to_owned() });
        }
        Ok(())
    }

    /// Every saved connection, by name.
    pub fn connections(&self) -> Result<Vec<ConnectionRecord>> {
        let connection = self.lock();
        let mut statement = connection.prepare(&format!(
            "SELECT {CONNECTION_COLUMNS} FROM connections ORDER BY name, id"
        ))?;
        let connections = statement
            .query_map([], connection_from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(connections)
    }

    /// The saved connection with this ID, or `None`.
    pub fn connection(&self, id: &str) -> Result<Option<ConnectionRecord>> {
        let record = self
            .lock()
            .query_row(
                &format!("SELECT {CONNECTION_COLUMNS} FROM connections WHERE id = ?1"),
                params![id],
                connection_from_row,
            )
            .optional()?;
        Ok(record)
    }

    /// Saves a new connection and returns it with its new ID.
    ///
    /// # Errors
    ///
    /// [`Error::GroupNotFound`] if `fields.group_id` names no group, and a SQLite error for a value that the
    /// table's constraints refuse.
    pub fn create_connection(&self, fields: &ConnectionFields) -> Result<ConnectionRecord> {
        let id: String = self
            .lock()
            .query_row(
                "INSERT INTO connections (group_id, name, color, production, engine, host, port, user_name, \
                 database_name, tls_mode, tls_ca_file, tls_client_cert_file, password_secret, client_key_secret, \
                 ssh_host, ssh_port, ssh_user_name, ssh_auth, ssh_password_secret, ssh_key_secret, \
                 ssh_passphrase_secret) \
                 VALUES (:group_id, :name, :color, :production, :engine, :host, :port, :user_name, \
                 :database_name, :tls_mode, :tls_ca_file, :tls_client_cert_file, :password_secret, \
                 :client_key_secret, :ssh_host, :ssh_port, :ssh_user_name, :ssh_auth, :ssh_password_secret, \
                 :ssh_key_secret, :ssh_passphrase_secret) \
                 RETURNING id",
                named_fields(fields, &SshParams::of(fields)).as_slice(),
                |row| row.get(0),
            )
            .map_err(|error| group_error(error, &fields.name, fields.group_id.as_deref()))?;
        Ok(ConnectionRecord {
            id,
            fields: fields.clone(),
        })
    }

    /// Replaces every field of a saved connection.
    ///
    /// # Errors
    ///
    /// [`Error::ConnectionNotFound`], [`Error::GroupNotFound`] if `fields.group_id` names no group, and a SQLite
    /// error for a value that the table's constraints refuse.
    pub fn update_connection(
        &self,
        id: &str,
        fields: &ConnectionFields,
    ) -> Result<ConnectionRecord> {
        let ssh = SshParams::of(fields);
        let mut values = named_fields(fields, &ssh);
        values.push((":id", &id));
        let changed = self
            .lock()
            .execute(
                "UPDATE connections SET group_id = :group_id, name = :name, color = :color, \
                 production = :production, engine = :engine, host = :host, port = :port, \
                 user_name = :user_name, database_name = :database_name, tls_mode = :tls_mode, \
                 tls_ca_file = :tls_ca_file, tls_client_cert_file = :tls_client_cert_file, \
                 password_secret = :password_secret, client_key_secret = :client_key_secret, \
                 ssh_host = :ssh_host, ssh_port = :ssh_port, ssh_user_name = :ssh_user_name, \
                 ssh_auth = :ssh_auth, ssh_password_secret = :ssh_password_secret, \
                 ssh_key_secret = :ssh_key_secret, ssh_passphrase_secret = :ssh_passphrase_secret \
                 WHERE id = :id",
                values.as_slice(),
            )
            .map_err(|error| group_error(error, &fields.name, fields.group_id.as_deref()))?;
        if changed == 0 {
            return Err(Error::ConnectionNotFound { id: id.to_owned() });
        }
        Ok(ConnectionRecord {
            id: id.to_owned(),
            fields: fields.clone(),
        })
    }

    /// Removes a saved connection. Its secrets are the caller's to remove.
    ///
    /// # Errors
    ///
    /// [`Error::ConnectionNotFound`].
    pub fn delete_connection(&self, id: &str) -> Result<()> {
        let removed = self
            .lock()
            .execute("DELETE FROM connections WHERE id = ?1", params![id])?;
        if removed == 0 {
            return Err(Error::ConnectionNotFound { id: id.to_owned() });
        }
        Ok(())
    }
}
