//! Saved connections: create, edit, clone and delete them, sort them into groups, and test them (MASTER.md §4.1,
//! §7.7, §7.8, T2.5, ADR-0021).
//!
//! The app database keeps a connection's settings and the IDs of its secrets; the password and the client key live
//! in the credential store or the vault (R6). Two rules keep the two in step:
//! - a secret is written before a row refers to it, and removed again if the row cannot be written;
//! - a secret is removed before the row stops referring to it.
//!
//! A failure between the two steps leaves at worst a row that refers to a missing secret, which reads as no
//! secret. The webview sends a password only to store it or to test it, and never gets one back.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use noila_core::{ConnectionConfig, DbError, Endpoint, Secret, SecretBundle, TlsConfig, TlsMode};
use noila_driver_mysql::MySqlDriver;
use noila_secrets::SecretId;
use noila_storage::{ConnectionFields, ConnectionRecord, Storage};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::credentials::{Credentials, Password};
use crate::error::{CommandError, chain};
use crate::files::PendingKeys;

/// The driver of every connection until PostgreSQL arrives (MASTER.md Phase 7).
const ENGINE_MYSQL: &str = "mysql";

/// The longest a connection test may take to connect, including TLS and signing in.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// The longest name of a connection or a group, in characters.
pub const MAX_NAME_CHARS: usize = 100;

/// The colors a connection can be marked with. The UI draws each one in both themes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionColor {
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
}

impl ConnectionColor {
    const ALL: [Self; 8] = [
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Teal,
        Self::Blue,
        Self::Purple,
        Self::Pink,
    ];

    fn as_str(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Teal => "teal",
            Self::Blue => "blue",
            Self::Purple => "purple",
            Self::Pink => "pink",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|color| color.as_str() == text)
    }
}

/// How a connection uses TLS, as the MySQL client's `--ssl-mode` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum TlsModeSetting {
    /// No TLS.
    Disabled,
    /// TLS if the server offers it; the certificate is not verified.
    Preferred,
    /// TLS or no connection; the certificate is not verified.
    Required,
    /// TLS, and the certificate must chain to a trusted root.
    VerifyCa,
    /// As `verifyCa`, and the certificate must name the host.
    VerifyIdentity,
}

impl TlsModeSetting {
    const ALL: [Self; 5] = [
        Self::Disabled,
        Self::Preferred,
        Self::Required,
        Self::VerifyCa,
        Self::VerifyIdentity,
    ];

    fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Preferred => "preferred",
            Self::Required => "required",
            Self::VerifyCa => "verify_ca",
            Self::VerifyIdentity => "verify_identity",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.as_str() == text)
    }

    fn mode(self) -> TlsMode {
        match self {
            Self::Disabled => TlsMode::Disabled,
            Self::Preferred => TlsMode::Preferred,
            Self::Required => TlsMode::Required,
            Self::VerifyCa => TlsMode::VerifyCa,
            Self::VerifyIdentity => TlsMode::VerifyIdentity,
        }
    }
}

/// A connection's settings, without its secrets. Paths are as the native file dialog returned them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionSettings {
    /// The name in the sidebar.
    pub name: String,
    /// The group, or `null` outside any group.
    pub group_id: Option<String>,
    /// The color mark, or `null`.
    pub color: Option<ConnectionColor>,
    /// Whether the connection is marked as production.
    pub production: bool,
    /// The server's host name or IP address.
    pub host: String,
    /// The server's TCP port.
    pub port: u16,
    /// The user name.
    pub user: String,
    /// The database to use after connecting, or `null`.
    pub database: Option<String>,
    /// How TLS is used.
    pub tls_mode: TlsModeSetting,
    /// A PEM file with CA certificates to trust besides the operating system's.
    pub tls_ca_file: Option<String>,
    /// The client certificate's PEM file, for servers that require one.
    pub tls_client_cert_file: Option<String>,
}

/// A saved connection, as the sidebar and the connection dialog show it. It says whether secrets are stored, never
/// what they are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SavedConnection {
    /// 32 lowercase hexadecimal characters.
    pub id: String,
    /// Its settings.
    pub settings: ConnectionSettings,
    /// Whether a password is stored.
    pub has_password: bool,
    /// Whether a client key is stored.
    pub has_client_key: bool,
}

/// A group of connections.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionGroup {
    /// 32 lowercase hexadecimal characters.
    pub id: String,
    /// Unique among the groups, ignoring the case of ASCII letters.
    pub name: String,
}

/// Every group and every saved connection, each sorted by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionList {
    pub groups: Vec<ConnectionGroup>,
    pub connections: Vec<SavedConnection>,
}

/// What to do with the stored password.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PasswordChange {
    /// Keep the stored password, or none for a new connection.
    Keep,
    /// Store this password.
    Set { value: Password },
    /// Remove the stored password.
    Clear,
}

/// What to do with the stored client key.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ClientKeyChange {
    /// Keep the stored key, or none for a new connection.
    Keep,
    /// Store the key that `choose_client_key` read; `token` is what it returned.
    Set { token: String },
    /// Remove the stored key.
    Clear,
}

/// The connection dialog's content: settings, and what to do with each secret.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionDraft {
    pub settings: ConnectionSettings,
    pub password: PasswordChange,
    pub client_key: ClientKeyChange,
}

/// What a successful connection test found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TestReport {
    /// "MySQL" or "MariaDB".
    pub server: String,
    /// The version as the server reports it, such as "8.4.3".
    pub version: String,
    /// The TLS protocol version, or `null` when the connection is not encrypted.
    pub tls_version: Option<String>,
    /// The TLS cipher, or `null` when the connection is not encrypted.
    pub tls_cipher: Option<String>,
    /// How long connecting and signing in took, in milliseconds.
    pub elapsed_ms: u32,
}

fn invalid(field: &'static str, message: &str) -> CommandError {
    CommandError::new("CONNECTION_INVALID", message).with_detail(field)
}

/// A name of 1 to [`MAX_NAME_CHARS`] characters, without surrounding white space.
fn checked_name(name: &str, field: &'static str) -> Result<String, CommandError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(invalid(field, "The name is empty."));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(invalid(
            field,
            &format!("The name is longer than {MAX_NAME_CHARS} characters."),
        ));
    }
    Ok(name.to_owned())
}

fn checked_length(
    value: &str,
    max: usize,
    field: &'static str,
    what: &str,
) -> Result<(), CommandError> {
    if value.is_empty() {
        return Err(invalid(field, &format!("The {what} is empty.")));
    }
    if value.chars().count() > max {
        return Err(invalid(
            field,
            &format!("The {what} is longer than {max} characters."),
        ));
    }
    Ok(())
}

fn checked_row_id(id: &str, field: &'static str) -> Result<(), CommandError> {
    if id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        Ok(())
    } else {
        Err(invalid(field, "The ID is not valid."))
    }
}

impl ConnectionSettings {
    /// The settings with the name and the host trimmed and an empty database dropped, or the first problem found.
    /// The UI checks the same rules first; this check is for anything that gets past it.
    fn checked(&self) -> Result<Self, CommandError> {
        let name = checked_name(&self.name, "name")?;
        let host = self.host.trim().to_owned();
        checked_length(&host, 255, "host", "host")?;
        if self.port == 0 {
            return Err(invalid("port", "The port must be between 1 and 65535."));
        }
        checked_length(&self.user, 255, "user", "user name")?;
        let database = self
            .database
            .as_deref()
            .map(str::trim)
            .filter(|database| !database.is_empty());
        if let Some(database) = database {
            checked_length(database, 255, "database", "database name")?;
        }
        if let Some(group_id) = &self.group_id {
            checked_row_id(group_id, "groupId")?;
        }
        for (path, field) in [
            (&self.tls_ca_file, "tlsCaFile"),
            (&self.tls_client_cert_file, "tlsClientCertFile"),
        ] {
            if let Some(path) = path {
                checked_length(path, 4096, field, "file path")?;
            }
        }
        Ok(Self {
            name,
            host,
            database: database.map(str::to_owned),
            ..self.clone()
        })
    }

    fn from_record(record: &ConnectionRecord) -> Result<Self, CommandError> {
        let fields = &record.fields;
        let damaged = |what: &str| {
            CommandError::new(
                "CONNECTION_DAMAGED",
                format!("The saved connection {} has an unknown {what}.", record.id),
            )
        };
        if fields.engine != ENGINE_MYSQL {
            return Err(damaged("engine"));
        }
        Ok(Self {
            name: fields.name.clone(),
            group_id: fields.group_id.clone(),
            color: match &fields.color {
                Some(color) => Some(ConnectionColor::parse(color).ok_or_else(|| damaged("color"))?),
                None => None,
            },
            production: fields.production,
            host: fields.host.clone(),
            port: fields.port,
            user: fields.user.clone(),
            database: fields.database.clone(),
            tls_mode: TlsModeSetting::parse(&fields.tls_mode).ok_or_else(|| damaged("TLS mode"))?,
            tls_ca_file: fields.tls_ca_file.clone(),
            tls_client_cert_file: fields.tls_client_cert_file.clone(),
        })
    }

    fn fields(
        &self,
        password_secret: Option<&SecretId>,
        client_key_secret: Option<&SecretId>,
    ) -> ConnectionFields {
        ConnectionFields {
            group_id: self.group_id.clone(),
            name: self.name.clone(),
            color: self.color.map(|color| color.as_str().to_owned()),
            production: self.production,
            engine: ENGINE_MYSQL.to_owned(),
            host: self.host.clone(),
            port: self.port,
            user: self.user.clone(),
            database: self.database.clone(),
            tls_mode: self.tls_mode.as_str().to_owned(),
            tls_ca_file: self.tls_ca_file.clone(),
            tls_client_cert_file: self.tls_client_cert_file.clone(),
            password_secret: password_secret.map(|id| id.as_str().to_owned()),
            client_key_secret: client_key_secret.map(|id| id.as_str().to_owned()),
        }
    }

    /// What the driver needs to connect. The settings are already checked.
    pub fn config(&self) -> ConnectionConfig {
        ConnectionConfig {
            dial: Endpoint {
                host: self.host.clone(),
                port: self.port,
            },
            server_host: self.host.clone(),
            user: self.user.clone(),
            database: self.database.clone(),
            tls: TlsConfig {
                mode: self.tls_mode.mode(),
                ca_file: self.tls_ca_file.as_ref().map(PathBuf::from),
                client_cert_file: self.tls_client_cert_file.as_ref().map(PathBuf::from),
            },
            connect_timeout: CONNECT_TIMEOUT,
        }
    }
}

/// The command error for an app-database error.
pub fn storage_error(error: &noila_storage::Error) -> CommandError {
    use noila_storage::Error;
    match error {
        Error::ConnectionNotFound { .. } => CommandError::new(
            "CONNECTION_NOT_FOUND",
            "The connection does not exist any more.",
        ),
        Error::GroupNotFound { .. } => {
            CommandError::new("GROUP_NOT_FOUND", "The group does not exist any more.")
        }
        Error::GroupNameTaken { name } => CommandError::new(
            "GROUP_NAME_TAKEN",
            format!("A group named \"{name}\" already exists."),
        ),
        _ => CommandError::new("STORAGE_FAILED", "The app database could not be used.")
            .with_detail(chain(error)),
    }
}

/// The ID of a stored secret, from the app database.
fn stored_id(id: Option<&String>) -> Result<Option<SecretId>, CommandError> {
    id.map(|id| {
        SecretId::parse(id).map_err(|_| {
            CommandError::new(
                "CONNECTION_DAMAGED",
                "A saved connection refers to a secret with an invalid ID.",
            )
        })
    })
    .transpose()
}

/// Secrets written for a row that is not saved yet. Dropped before [`commit`](Self::commit), it removes them again.
struct NewSecrets<'a> {
    credentials: &'a Credentials,
    ids: Vec<SecretId>,
}

impl<'a> NewSecrets<'a> {
    fn new(credentials: &'a Credentials) -> Self {
        Self {
            credentials,
            ids: Vec::new(),
        }
    }

    fn add(&mut self, secret: &Secret) -> Result<SecretId, CommandError> {
        let id = self.credentials.add(secret)?;
        self.ids.push(id.clone());
        Ok(id)
    }

    fn commit(mut self) {
        self.ids.clear();
    }
}

impl Drop for NewSecrets<'_> {
    fn drop(&mut self) {
        for id in &self.ids {
            if let Err(error) = self.credentials.remove(id) {
                // The ID is not secret. The secret stays in the store, unreferenced.
                tracing::warn!(
                    "could not remove the secret {id} of a connection that was not saved: {}",
                    error.message
                );
            }
        }
    }
}

/// The operations behind the commands, on the app's state. Every method blocks.
pub struct Service<'a> {
    pub storage: &'a Storage,
    pub credentials: &'a Credentials,
    pub keys: &'a PendingKeys,
}

impl Service<'_> {
    fn saved(&self, record: &ConnectionRecord) -> Result<SavedConnection, CommandError> {
        Ok(SavedConnection {
            id: record.id.clone(),
            settings: ConnectionSettings::from_record(record)?,
            has_password: record.fields.password_secret.is_some(),
            has_client_key: record.fields.client_key_secret.is_some(),
        })
    }

    fn record(&self, id: &str) -> Result<ConnectionRecord, CommandError> {
        self.storage
            .connection(id)
            .map_err(|error| storage_error(&error))?
            .ok_or_else(|| {
                storage_error(&noila_storage::Error::ConnectionNotFound { id: id.to_owned() })
            })
    }

    /// The pending client key for `token`.
    fn pending_key(&self, token: &str) -> Result<Secret, CommandError> {
        self.keys.get(token).ok_or_else(|| {
            CommandError::new(
                "CLIENT_KEY_EXPIRED",
                "The chosen client key is no longer available. Choose the key file again.",
            )
        })
    }

    /// Refuses a client certificate without a key, and a key without a certificate.
    fn check_client_pair(settings: &ConnectionSettings, has_key: bool) -> Result<(), CommandError> {
        match (settings.tls_client_cert_file.is_some(), has_key) {
            (true, false) => Err(invalid(
                "clientKey",
                "A client certificate needs its private key.",
            )),
            (false, true) => Err(invalid(
                "tlsClientCertFile",
                "A client key needs its certificate.",
            )),
            _ => Ok(()),
        }
    }

    pub fn list(&self) -> Result<ConnectionList, CommandError> {
        let groups = self
            .storage
            .groups()
            .map_err(|error| storage_error(&error))?
            .into_iter()
            .map(|group| ConnectionGroup {
                id: group.id,
                name: group.name,
            })
            .collect();
        let connections = self
            .storage
            .connections()
            .map_err(|error| storage_error(&error))?
            .iter()
            .map(|record| self.saved(record))
            .collect::<Result<_, _>>()?;
        Ok(ConnectionList {
            groups,
            connections,
        })
    }

    pub fn create(&self, draft: &ConnectionDraft) -> Result<SavedConnection, CommandError> {
        let settings = draft.settings.checked()?;
        let key_token = match &draft.client_key {
            ClientKeyChange::Set { token } => Some(token.as_str()),
            ClientKeyChange::Keep | ClientKeyChange::Clear => None,
        };
        Self::check_client_pair(&settings, key_token.is_some())?;
        let new_key = key_token.map(|token| self.pending_key(token)).transpose()?;
        let mut new_secrets = NewSecrets::new(self.credentials);
        let password_secret = match &draft.password {
            PasswordChange::Set { value } => Some(new_secrets.add(value.secret())?),
            PasswordChange::Keep | PasswordChange::Clear => None,
        };
        let client_key_secret = new_key.map(|key| new_secrets.add(&key)).transpose()?;
        let record = self
            .storage
            .create_connection(
                &settings.fields(password_secret.as_ref(), client_key_secret.as_ref()),
            )
            .map_err(|error| storage_error(&error))?;
        new_secrets.commit();
        if let Some(token) = key_token {
            self.keys.remove(token);
        }
        tracing::info!("saved the new connection {}", record.id);
        self.saved(&record)
    }

    pub fn update(
        &self,
        id: &str,
        draft: &ConnectionDraft,
    ) -> Result<SavedConnection, CommandError> {
        let existing = self.record(id)?;
        let settings = draft.settings.checked()?;
        let old_password = stored_id(existing.fields.password_secret.as_ref())?;
        let old_key = stored_id(existing.fields.client_key_secret.as_ref())?;
        let key_token = match &draft.client_key {
            ClientKeyChange::Set { token } => Some(token.as_str()),
            ClientKeyChange::Keep | ClientKeyChange::Clear => None,
        };
        let has_key = match &draft.client_key {
            ClientKeyChange::Keep => old_key.is_some(),
            ClientKeyChange::Set { .. } => true,
            ClientKeyChange::Clear => false,
        };
        Self::check_client_pair(&settings, has_key)?;
        // Read before anything is written, so that an expired key changes nothing.
        let new_key = key_token.map(|token| self.pending_key(token)).transpose()?;

        // A changed secret replaces the stored one under the same ID; a new one is written before the row
        // refers to it; a cleared one is removed before the row stops referring to it.
        let mut new_secrets = NewSecrets::new(self.credentials);
        let password_secret = match (&draft.password, old_password) {
            (PasswordChange::Keep, old) => old,
            (PasswordChange::Set { value }, Some(old)) => {
                self.credentials.replace(&old, value.secret())?;
                Some(old)
            }
            (PasswordChange::Set { value }, None) => Some(new_secrets.add(value.secret())?),
            (PasswordChange::Clear, old) => {
                if let Some(old) = old {
                    self.credentials.remove(&old)?;
                }
                None
            }
        };
        let client_key_secret = match (&draft.client_key, new_key, old_key) {
            (ClientKeyChange::Set { .. }, Some(key), Some(old)) => {
                self.credentials.replace(&old, &key)?;
                Some(old)
            }
            (ClientKeyChange::Set { .. }, Some(key), None) => Some(new_secrets.add(&key)?),
            (ClientKeyChange::Clear, _, old) => {
                if let Some(old) = old {
                    self.credentials.remove(&old)?;
                }
                None
            }
            (ClientKeyChange::Keep | ClientKeyChange::Set { .. }, _, old) => old,
        };
        let record = self
            .storage
            .update_connection(
                id,
                &settings.fields(password_secret.as_ref(), client_key_secret.as_ref()),
            )
            .map_err(|error| storage_error(&error))?;
        new_secrets.commit();
        if let Some(token) = key_token {
            self.keys.remove(token);
        }
        tracing::info!("saved the connection {id}");
        self.saved(&record)
    }

    /// Saves a copy of a connection under `name`, with copies of its secrets under new IDs, so that deleting one
    /// never removes the other's password.
    pub fn clone_connection(&self, id: &str, name: &str) -> Result<SavedConnection, CommandError> {
        let source = self.record(id)?;
        let name = checked_name(name, "name")?;
        let mut new_secrets = NewSecrets::new(self.credentials);
        let mut copy = |stored: Option<&String>| -> Result<Option<SecretId>, CommandError> {
            let Some(old) = stored_id(stored)? else {
                return Ok(None);
            };
            match self.credentials.get(&old)? {
                Some(secret) => Ok(Some(new_secrets.add(&secret)?)),
                None => Ok(None),
            }
        };
        let password_secret = copy(source.fields.password_secret.as_ref())?;
        let client_key_secret = copy(source.fields.client_key_secret.as_ref())?;
        let fields = ConnectionFields {
            name,
            password_secret: password_secret.map(|id| id.as_str().to_owned()),
            client_key_secret: client_key_secret.map(|id| id.as_str().to_owned()),
            ..source.fields
        };
        let record = self
            .storage
            .create_connection(&fields)
            .map_err(|error| storage_error(&error))?;
        new_secrets.commit();
        tracing::info!("saved the connection {} as a copy of {id}", record.id);
        self.saved(&record)
    }

    /// Deletes a connection and its secrets. The secrets go first, so none is left behind without its row.
    pub fn delete(&self, id: &str) -> Result<(), CommandError> {
        let existing = self.record(id)?;
        for stored in [
            &existing.fields.password_secret,
            &existing.fields.client_key_secret,
        ] {
            if let Some(secret_id) = stored_id(stored.as_ref())? {
                self.credentials.remove(&secret_id)?;
            }
        }
        self.storage
            .delete_connection(id)
            .map_err(|error| storage_error(&error))?;
        tracing::info!("deleted the connection {id}");
        Ok(())
    }

    pub fn create_group(&self, name: &str) -> Result<ConnectionGroup, CommandError> {
        let name = checked_name(name, "name")?;
        let group = self
            .storage
            .create_group(&name)
            .map_err(|error| storage_error(&error))?;
        Ok(ConnectionGroup {
            id: group.id,
            name: group.name,
        })
    }

    pub fn rename_group(&self, id: &str, name: &str) -> Result<ConnectionGroup, CommandError> {
        let name = checked_name(name, "name")?;
        let group = self
            .storage
            .rename_group(id, &name)
            .map_err(|error| storage_error(&error))?;
        Ok(ConnectionGroup {
            id: group.id,
            name: group.name,
        })
    }

    pub fn delete_group(&self, id: &str) -> Result<(), CommandError> {
        self.storage
            .delete_group(id)
            .map_err(|error| storage_error(&error))
    }

    /// The driver's configuration and secrets for a test of `draft`. A kept secret is read from the store for the
    /// saved connection `existing`, if there is one.
    pub fn test_input(
        &self,
        draft: &ConnectionDraft,
        existing: Option<&str>,
    ) -> Result<(ConnectionConfig, SecretBundle), CommandError> {
        let settings = draft.settings.checked()?;
        let record = existing.map(|id| self.record(id)).transpose()?;
        let stored = |pick: fn(&ConnectionFields) -> Option<&String>| -> Result<Option<Secret>, CommandError> {
            match record.as_ref().map(|record| stored_id(pick(&record.fields))) {
                Some(Ok(Some(id))) => self.credentials.get(&id),
                Some(Err(error)) => Err(error),
                Some(Ok(None)) | None => Ok(None),
            }
        };
        let password = match &draft.password {
            PasswordChange::Keep => stored(|fields| fields.password_secret.as_ref())?,
            PasswordChange::Set { value } => Some(value.secret().clone()),
            PasswordChange::Clear => None,
        };
        let client_key_pem = match &draft.client_key {
            ClientKeyChange::Keep => stored(|fields| fields.client_key_secret.as_ref())?,
            ClientKeyChange::Set { token } => Some(self.pending_key(token)?),
            ClientKeyChange::Clear => None,
        };
        Ok((
            settings.config(),
            SecretBundle {
                password,
                client_key_pem,
            },
        ))
    }
}

/// The command error for a driver error: its stable code, its message, and the server's error code if the server
/// sent one (MASTER.md §7.6).
pub fn db_error(error: &DbError) -> CommandError {
    let command_error = CommandError::new(error.code(), error.to_string());
    match error.server_error() {
        Some(server) => command_error.with_server_code(server.code.clone()),
        None => command_error,
    }
}

/// Connects with `config` and `secrets`, reads what the report shows, and disconnects.
pub async fn run_test(
    config: &ConnectionConfig,
    secrets: SecretBundle,
) -> Result<TestReport, DbError> {
    let started = Instant::now();
    let mut session = MySqlDriver::new().open(config, &secrets).await?;
    drop(secrets);
    let elapsed = started.elapsed();
    let result = async {
        let info = noila_core::DbSession::server_info(&mut session).await?;
        let details = session.details().await?;
        Ok(TestReport {
            server: info.flavor.to_string(),
            version: info.version_text,
            tls_version: details.tls_version,
            tls_cipher: details.tls_cipher,
            elapsed_ms: u32::try_from(elapsed.as_millis()).unwrap_or(u32::MAX),
        })
    }
    .await;
    if let Err(error) = noila_core::DbSession::close(Box::new(session)).await {
        tracing::debug!("closing the test connection failed: {error}");
    }
    result
}

/// Runs `work` with the app's state on a blocking thread: the app database, the credential store and the vault all
/// block, and the credential store can wait for the user.
async fn blocking<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(&Service<'_>) -> Result<T, CommandError> + Send + 'static,
) -> Result<T, CommandError> {
    tauri::async_runtime::spawn_blocking(move || {
        let storage = app.state::<Storage>();
        let credentials = app.state::<Credentials>();
        let keys = app.state::<PendingKeys>();
        work(&Service {
            storage: &storage,
            credentials: &credentials,
            keys: &keys,
        })
    })
    .await
    .unwrap_or_else(|error| {
        Err(
            CommandError::new("TASK_FAILED", "The operation stopped unexpectedly.")
                .with_detail(error.to_string()),
        )
    })
}

/// Every group and every saved connection.
#[tauri::command]
#[specta::specta]
pub async fn list_connections(app: AppHandle) -> Result<ConnectionList, CommandError> {
    blocking(app, |service| service.list()).await
}

/// Saves a new connection and its secrets.
#[tauri::command]
#[specta::specta]
pub async fn create_connection(
    app: AppHandle,
    draft: ConnectionDraft,
) -> Result<SavedConnection, CommandError> {
    blocking(app, move |service| service.create(&draft)).await
}

/// Saves the changes to a connection and its secrets.
#[tauri::command]
#[specta::specta]
pub async fn update_connection(
    app: AppHandle,
    id: String,
    draft: ConnectionDraft,
) -> Result<SavedConnection, CommandError> {
    blocking(app, move |service| service.update(&id, &draft)).await
}

/// Saves a copy of a connection under `name`, with copies of its secrets.
#[tauri::command]
#[specta::specta]
pub async fn clone_connection(
    app: AppHandle,
    id: String,
    name: String,
) -> Result<SavedConnection, CommandError> {
    blocking(app, move |service| service.clone_connection(&id, &name)).await
}

/// Deletes a connection and its secrets.
#[tauri::command]
#[specta::specta]
pub async fn delete_connection(app: AppHandle, id: String) -> Result<(), CommandError> {
    blocking(app, move |service| service.delete(&id)).await
}

/// Adds a group.
#[tauri::command]
#[specta::specta]
pub async fn create_connection_group(
    app: AppHandle,
    name: String,
) -> Result<ConnectionGroup, CommandError> {
    blocking(app, move |service| service.create_group(&name)).await
}

/// Renames a group.
#[tauri::command]
#[specta::specta]
pub async fn rename_connection_group(
    app: AppHandle,
    id: String,
    name: String,
) -> Result<ConnectionGroup, CommandError> {
    blocking(app, move |service| service.rename_group(&id, &name)).await
}

/// Deletes a group. Its connections stay, outside any group.
#[tauri::command]
#[specta::specta]
pub async fn delete_connection_group(app: AppHandle, id: String) -> Result<(), CommandError> {
    blocking(app, move |service| service.delete_group(&id)).await
}

/// Connects with the dialog's settings and reports the server and its TLS, or the structured error. `existing` is
/// the saved connection whose kept secrets the test uses.
#[tauri::command]
#[specta::specta]
pub async fn test_connection(
    app: AppHandle,
    draft: ConnectionDraft,
    existing: Option<String>,
) -> Result<TestReport, CommandError> {
    let (config, secrets) = blocking(app, move |service| {
        service.test_input(&draft, existing.as_deref())
    })
    .await?;
    tracing::info!(
        "testing a connection to {}:{}",
        config.dial.host,
        config.dial.port
    );
    run_test(&config, secrets).await.map_err(|error| {
        tracing::info!("the connection test failed: {error}");
        db_error(&error)
    })
}

#[cfg(test)]
mod tests;
