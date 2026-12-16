//! Saved connections: create, edit, clone and delete them, sort them into groups, and test them (MASTER.md §4.1,
//! §7.7, §7.8, §7.9, T2.5, T2.6b, ADR-0021, ADR-0023).
//!
//! The app database keeps a connection's settings and the IDs of its secrets; the secrets live in the credential
//! store or the vault (R6). A connection has up to five: the database password, the client key, and for an SSH
//! tunnel the SSH password or the private key and its passphrase. Each is handled the same way ([`Slot`]). Two rules
//! keep the database and the store in step:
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
use noila_ssh::{AuthMethod, SshConfig, SshError, SshSecrets, Tunnel};
use noila_storage::{ConnectionFields, ConnectionRecord, SshFields, Storage};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::credentials::{Credentials, Password};
use crate::error::{CommandError, chain};
use crate::files::PendingKeys;
use crate::sessions::Sessions;
use crate::tunnel::{HostKeyPrompt, TunnelReport, Tunnels, ssh_error};

/// The driver of every connection until PostgreSQL arrives (MASTER.md Phase 7).
const ENGINE_MYSQL: &str = "mysql";

/// The longest a connection test may take to connect, including TLS and signing in. A test through a tunnel may
/// take this long for the SSH server and again for the database server.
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

/// How the user logs in to the SSH server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum SshAuthSetting {
    /// A password.
    Password,
    /// A private key, with its passphrase if it is encrypted.
    PrivateKey,
}

impl SshAuthSetting {
    const ALL: [Self; 2] = [Self::Password, Self::PrivateKey];

    fn as_str(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::PrivateKey => "private_key",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|auth| auth.as_str() == text)
    }

    fn method(self) -> AuthMethod {
        match self {
            Self::Password => AuthMethod::Password,
            Self::PrivateKey => AuthMethod::PrivateKey,
        }
    }
}

/// The SSH tunnel of a connection: the database server is reached through this SSH server (MASTER.md §7.9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SshSettings {
    /// The SSH server's host name or IP address.
    pub host: String,
    /// The SSH server's TCP port.
    pub port: u16,
    /// The user name on the SSH server.
    pub user: String,
    /// How the user logs in.
    pub auth: SshAuthSetting,
}

impl SshSettings {
    /// What the tunnel needs, without the secrets.
    fn tunnel_config(&self) -> SshConfig {
        SshConfig::new(
            Endpoint {
                host: self.host.clone(),
                port: self.port,
            },
            self.user.clone(),
            self.auth.method(),
            CONNECT_TIMEOUT,
        )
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
    /// The SSH tunnel, or `null` to connect to the server directly. Through a tunnel, `host` and `port` are the
    /// database server as the SSH server sees it.
    pub ssh: Option<SshSettings>,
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
    /// Whether an SSH password is stored.
    pub has_ssh_password: bool,
    /// Whether an SSH private key is stored.
    pub has_ssh_key: bool,
    /// Whether the SSH private key's passphrase is stored.
    pub has_ssh_passphrase: bool,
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

/// What to do with a stored secret that the user types: a password or a passphrase.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PasswordChange {
    /// Keep the stored secret, or none for a new connection.
    Keep,
    /// Store this secret.
    Set { value: Password },
    /// Remove the stored secret.
    Clear,
}

/// What to do with a stored key that the user chooses as a file: the client key or the SSH private key.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum KeyFileChange {
    /// Keep the stored key, or none for a new connection.
    Keep,
    /// Store the key that `choose_client_key` or `choose_ssh_key` read; `token` is what it returned.
    Set { token: String },
    /// Remove the stored key.
    Clear,
}

/// The connection dialog's content: settings, and what to do with each secret. The SSH secrets that the settings do
/// not use are removed; one set for them is refused.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionDraft {
    pub settings: ConnectionSettings,
    pub password: PasswordChange,
    pub client_key: KeyFileChange,
    pub ssh_password: PasswordChange,
    pub ssh_key: KeyFileChange,
    pub ssh_passphrase: PasswordChange,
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
    /// How long connecting and signing in took, in milliseconds; through a tunnel, after the tunnel was open.
    pub elapsed_ms: u32,
    /// The SSH server and its host key, when the test went through a tunnel.
    pub ssh: Option<TunnelReport>,
}

/// What a connection test ended with, when it did not fail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TestOutcome {
    /// Connected and signed in.
    Connected { report: TestReport },
    /// The SSH server's host key is in no `known_hosts` file. The user compares its fingerprint and trusts it with
    /// `trust_ssh_host_key`, then tests again; nothing was sent to the server before this point.
    UnknownHostKey { prompt: HostKeyPrompt },
}

/// One of a connection's secrets. Every rule about secrets is written once, for all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Password,
    ClientKey,
    SshPassword,
    SshKey,
    SshPassphrase,
}

impl Slot {
    const ALL: [Self; 5] = [
        Self::Password,
        Self::ClientKey,
        Self::SshPassword,
        Self::SshKey,
        Self::SshPassphrase,
    ];

    fn index(self) -> usize {
        self as usize
    }

    /// The ID that a saved connection keeps for this secret.
    fn stored(self, fields: &ConnectionFields) -> Option<&String> {
        let ssh = fields.ssh.as_ref();
        match self {
            Self::Password => fields.password_secret.as_ref(),
            Self::ClientKey => fields.client_key_secret.as_ref(),
            Self::SshPassword => ssh.and_then(|ssh| ssh.password_secret.as_ref()),
            Self::SshKey => ssh.and_then(|ssh| ssh.key_secret.as_ref()),
            Self::SshPassphrase => ssh.and_then(|ssh| ssh.passphrase_secret.as_ref()),
        }
    }

    /// The draft's field, for errors that the dialog shows next to it.
    fn field(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::ClientKey => "clientKey",
            Self::SshPassword => "sshPassword",
            Self::SshKey => "sshKey",
            Self::SshPassphrase => "sshPassphrase",
        }
    }
}

/// The secret IDs of a connection, one per [`Slot`].
#[derive(Debug, Default)]
struct SecretIds([Option<SecretId>; Slot::ALL.len()]);

impl SecretIds {
    fn get(&self, slot: Slot) -> Option<&SecretId> {
        self.0[slot.index()].as_ref()
    }

    fn set(&mut self, slot: Slot, id: Option<SecretId>) {
        self.0[slot.index()] = id;
    }

    fn text(&self, slot: Slot) -> Option<String> {
        self.get(slot).map(|id| id.as_str().to_owned())
    }

    /// Writes the IDs into `fields`. The SSH IDs need the tunnel; the rules leave them empty without one.
    fn write_into(&self, fields: &mut ConnectionFields) {
        fields.password_secret = self.text(Slot::Password);
        fields.client_key_secret = self.text(Slot::ClientKey);
        if let Some(ssh) = &mut fields.ssh {
            ssh.password_secret = self.text(Slot::SshPassword);
            ssh.key_secret = self.text(Slot::SshKey);
            ssh.passphrase_secret = self.text(Slot::SshPassphrase);
        }
    }
}

/// What happens to one secret, with a chosen key file already read.
enum Change {
    Keep,
    Set(Secret),
    Clear,
}

fn password_change(change: &PasswordChange) -> Change {
    match change {
        PasswordChange::Keep => Change::Keep,
        PasswordChange::Set { value } => Change::Set(value.secret().clone()),
        PasswordChange::Clear => Change::Clear,
    }
}

/// The tunnel of a connection: its settings, its secrets, and the database server as the SSH server sees it.
pub struct TunnelInput {
    pub config: SshConfig,
    pub secrets: SshSecrets,
    pub target: Endpoint,
}

/// What connecting needs, for a test or for a session: the driver's configuration and secrets, and the tunnel, if
/// there is one.
pub struct ConnectInput {
    pub config: ConnectionConfig,
    pub secrets: SecretBundle,
    pub tunnel: Option<TunnelInput>,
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
        let ssh = self.ssh.as_ref().map(checked_ssh).transpose()?;
        Ok(Self {
            name,
            host,
            database: database.map(str::to_owned),
            ssh,
            ..self.clone()
        })
    }

    /// Whether the settings use a secret. The database password and the client key are always allowed; the client
    /// key also needs a certificate, which [`Service::check_required`] checks.
    fn uses(&self, slot: Slot) -> bool {
        let auth = self.ssh.as_ref().map(|ssh| ssh.auth);
        match slot {
            Slot::Password | Slot::ClientKey => true,
            Slot::SshPassword => auth == Some(SshAuthSetting::Password),
            Slot::SshKey | Slot::SshPassphrase => auth == Some(SshAuthSetting::PrivateKey),
        }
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
            ssh: match &fields.ssh {
                Some(ssh) => Some(SshSettings {
                    host: ssh.host.clone(),
                    port: ssh.port,
                    user: ssh.user.clone(),
                    auth: SshAuthSetting::parse(&ssh.auth)
                        .ok_or_else(|| damaged("SSH login method"))?,
                }),
                None => None,
            },
        })
    }

    fn fields(&self, ids: &SecretIds) -> ConnectionFields {
        let mut fields = ConnectionFields {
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
            password_secret: None,
            client_key_secret: None,
            ssh: self.ssh.as_ref().map(|ssh| SshFields {
                host: ssh.host.clone(),
                port: ssh.port,
                user: ssh.user.clone(),
                auth: ssh.auth.as_str().to_owned(),
                password_secret: None,
                key_secret: None,
                passphrase_secret: None,
            }),
        };
        ids.write_into(&mut fields);
        fields
    }

    /// What the driver needs to connect to the server directly. Through a tunnel, the caller replaces `dial` with
    /// the tunnel's local end and keeps `server_host` for TLS. The settings are already checked.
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

/// The tunnel's settings with the host trimmed, or the first problem found: the rules of the SSH crate, so that
/// settings that a tunnel would refuse are refused when they are saved.
fn checked_ssh(ssh: &SshSettings) -> Result<SshSettings, CommandError> {
    let host = ssh.host.trim().to_owned();
    checked_length(&host, 255, "sshHost", "SSH host")?;
    if ssh.port == 0 {
        return Err(invalid(
            "sshPort",
            "The SSH port must be between 1 and 65535.",
        ));
    }
    checked_length(&ssh.user, 255, "sshUser", "SSH user name")?;
    if ssh.user.chars().any(char::is_control) {
        return Err(invalid(
            "sshUser",
            "The SSH user name contains control characters.",
        ));
    }
    let checked = SshSettings {
        host,
        ..ssh.clone()
    };
    // The port and the user are checked above and the timeouts are constants, so what is left is the host.
    checked.tunnel_config().check().map_err(|_| {
        invalid(
            "sshHost",
            "The SSH host must be a host name or an IP address, without brackets, spaces, commas or the characters # * ? !",
        )
    })?;
    Ok(checked)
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
        let has = |slot: Slot| slot.stored(&record.fields).is_some();
        Ok(SavedConnection {
            id: record.id.clone(),
            settings: ConnectionSettings::from_record(record)?,
            has_password: has(Slot::Password),
            has_client_key: has(Slot::ClientKey),
            has_ssh_password: has(Slot::SshPassword),
            has_ssh_key: has(Slot::SshKey),
            has_ssh_passphrase: has(Slot::SshPassphrase),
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

    /// The pending key file for `token`.
    fn pending_key(&self, token: &str, slot: Slot) -> Result<Secret, CommandError> {
        self.keys.get(token).ok_or_else(|| match slot {
            Slot::SshKey => CommandError::new(
                "SSH_KEY_FILE_EXPIRED",
                "The chosen SSH key is no longer available. Choose the key file again.",
            ),
            _ => CommandError::new(
                "CLIENT_KEY_EXPIRED",
                "The chosen client key is no longer available. Choose the key file again.",
            ),
        })
    }

    fn key_change(&self, change: &KeyFileChange, slot: Slot) -> Result<Change, CommandError> {
        Ok(match change {
            KeyFileChange::Keep => Change::Keep,
            KeyFileChange::Set { token } => Change::Set(self.pending_key(token, slot)?),
            KeyFileChange::Clear => Change::Clear,
        })
    }

    /// The draft's change to each secret, with chosen key files read, so that an expired one fails before anything
    /// is written. A secret that the settings do not use is removed; one set for it is refused.
    fn changes(
        &self,
        draft: &ConnectionDraft,
        settings: &ConnectionSettings,
    ) -> Result<[Change; Slot::ALL.len()], CommandError> {
        for slot in Slot::ALL {
            let set = match slot {
                Slot::Password => matches!(draft.password, PasswordChange::Set { .. }),
                Slot::ClientKey => matches!(draft.client_key, KeyFileChange::Set { .. }),
                Slot::SshPassword => matches!(draft.ssh_password, PasswordChange::Set { .. }),
                Slot::SshKey => matches!(draft.ssh_key, KeyFileChange::Set { .. }),
                Slot::SshPassphrase => matches!(draft.ssh_passphrase, PasswordChange::Set { .. }),
            };
            if set && !settings.uses(slot) {
                return Err(invalid(
                    slot.field(),
                    "The settings do not use this secret: the connection has no SSH tunnel that logs in this way.",
                ));
            }
        }
        let mut changes = [
            password_change(&draft.password),
            self.key_change(&draft.client_key, Slot::ClientKey)?,
            password_change(&draft.ssh_password),
            self.key_change(&draft.ssh_key, Slot::SshKey)?,
            password_change(&draft.ssh_passphrase),
        ];
        for slot in Slot::ALL {
            if !settings.uses(slot) {
                changes[slot.index()] = Change::Clear;
            }
        }
        Ok(changes)
    }

    /// Refuses a client certificate without a key and a key without a certificate, and a tunnel without the
    /// secret its login method needs. `has` says whether a secret is there after saving.
    fn check_required(
        settings: &ConnectionSettings,
        has: impl Fn(Slot) -> bool,
    ) -> Result<(), CommandError> {
        match (
            settings.tls_client_cert_file.is_some(),
            has(Slot::ClientKey),
        ) {
            (true, false) => {
                return Err(invalid(
                    "clientKey",
                    "A client certificate needs its private key.",
                ));
            }
            (false, true) => {
                return Err(invalid(
                    "tlsClientCertFile",
                    "A client key needs its certificate.",
                ));
            }
            _ => {}
        }
        match settings.ssh.as_ref().map(|ssh| ssh.auth) {
            Some(SshAuthSetting::Password) if !has(Slot::SshPassword) => {
                Err(invalid("sshPassword", "The SSH tunnel needs a password."))
            }
            Some(SshAuthSetting::PrivateKey) if !has(Slot::SshKey) => {
                Err(invalid("sshKey", "The SSH tunnel needs a private key."))
            }
            _ => Ok(()),
        }
    }

    /// The stored secret IDs of a saved connection.
    fn stored_ids(fields: &ConnectionFields) -> Result<SecretIds, CommandError> {
        let mut ids = SecretIds::default();
        for slot in Slot::ALL {
            ids.set(slot, stored_id(slot.stored(fields))?);
        }
        Ok(ids)
    }

    /// Lets go of the key files that the draft chose: the connection now keeps them.
    fn release_key_files(&self, draft: &ConnectionDraft) {
        for change in [&draft.client_key, &draft.ssh_key] {
            if let KeyFileChange::Set { token } = change {
                self.keys.remove(token);
            }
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
        let changes = self.changes(draft, &settings)?;
        Self::check_required(&settings, |slot| {
            matches!(changes[slot.index()], Change::Set(_))
        })?;
        let mut new_secrets = NewSecrets::new(self.credentials);
        let mut ids = SecretIds::default();
        for slot in Slot::ALL {
            if let Change::Set(secret) = &changes[slot.index()] {
                ids.set(slot, Some(new_secrets.add(secret)?));
            }
        }
        let record = self
            .storage
            .create_connection(&settings.fields(&ids))
            .map_err(|error| storage_error(&error))?;
        new_secrets.commit();
        self.release_key_files(draft);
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
        let old = Self::stored_ids(&existing.fields)?;
        // Read before anything is written, so that an expired key file changes nothing.
        let changes = self.changes(draft, &settings)?;
        Self::check_required(&settings, |slot| match changes[slot.index()] {
            Change::Keep => old.get(slot).is_some(),
            Change::Set(_) => true,
            Change::Clear => false,
        })?;

        // A changed secret replaces the stored one under the same ID; a new one is written before the row
        // refers to it; a cleared one is removed before the row stops referring to it.
        let mut new_secrets = NewSecrets::new(self.credentials);
        let mut ids = SecretIds::default();
        for slot in Slot::ALL {
            let old = old.get(slot).cloned();
            let id = match (&changes[slot.index()], old) {
                (Change::Keep, old) => old,
                (Change::Set(secret), Some(old)) => {
                    self.credentials.replace(&old, secret)?;
                    Some(old)
                }
                (Change::Set(secret), None) => Some(new_secrets.add(secret)?),
                (Change::Clear, old) => {
                    if let Some(old) = old {
                        self.credentials.remove(&old)?;
                    }
                    None
                }
            };
            ids.set(slot, id);
        }
        let record = self
            .storage
            .update_connection(id, &settings.fields(&ids))
            .map_err(|error| storage_error(&error))?;
        new_secrets.commit();
        self.release_key_files(draft);
        tracing::info!("saved the connection {id}");
        self.saved(&record)
    }

    /// Saves a copy of a connection under `name`, with copies of its secrets under new IDs, so that deleting one
    /// never removes the other's password.
    pub fn clone_connection(&self, id: &str, name: &str) -> Result<SavedConnection, CommandError> {
        let source = self.record(id)?;
        let name = checked_name(name, "name")?;
        let mut new_secrets = NewSecrets::new(self.credentials);
        let mut ids = SecretIds::default();
        for slot in Slot::ALL {
            let Some(old) = stored_id(slot.stored(&source.fields))? else {
                continue;
            };
            if let Some(secret) = self.credentials.get(&old)? {
                ids.set(slot, Some(new_secrets.add(&secret)?));
            }
        }
        let mut fields = ConnectionFields {
            name,
            ..source.fields
        };
        ids.write_into(&mut fields);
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
        for slot in Slot::ALL {
            if let Some(secret_id) = stored_id(slot.stored(&existing.fields))? {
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

    /// What a test of `draft` needs. A kept secret is read from the store for the saved connection `existing`, if
    /// there is one.
    pub fn test_input(
        &self,
        draft: &ConnectionDraft,
        existing: Option<&str>,
    ) -> Result<ConnectInput, CommandError> {
        let settings = draft.settings.checked()?;
        let record = existing.map(|id| self.record(id)).transpose()?;
        let mut changes = self.changes(draft, &settings)?;
        let mut value = |slot: Slot| -> Result<Option<Secret>, CommandError> {
            match std::mem::replace(&mut changes[slot.index()], Change::Clear) {
                Change::Keep => match &record {
                    Some(record) => match stored_id(slot.stored(&record.fields))? {
                        Some(id) => self.credentials.get(&id),
                        None => Ok(None),
                    },
                    None => Ok(None),
                },
                Change::Set(secret) => Ok(Some(secret)),
                Change::Clear => Ok(None),
            }
        };
        let secrets = SecretBundle {
            password: value(Slot::Password)?,
            client_key_pem: value(Slot::ClientKey)?,
        };
        let tunnel = match &settings.ssh {
            Some(ssh) => Some(TunnelInput {
                config: ssh.tunnel_config(),
                secrets: SshSecrets {
                    password: value(Slot::SshPassword)?,
                    private_key: value(Slot::SshKey)?,
                    passphrase: value(Slot::SshPassphrase)?,
                },
                target: Endpoint {
                    host: settings.host.clone(),
                    port: settings.port,
                },
            }),
            None => None,
        };
        Ok(ConnectInput {
            config: settings.config(),
            secrets,
            tunnel,
        })
    }

    /// What connecting with the saved connection `id` needs: its settings, and its secrets from the store.
    pub fn saved_input(&self, id: &str) -> Result<ConnectInput, CommandError> {
        let record = self.record(id)?;
        let draft = ConnectionDraft {
            settings: ConnectionSettings::from_record(&record)?,
            password: PasswordChange::Keep,
            client_key: KeyFileChange::Keep,
            ssh_password: PasswordChange::Keep,
            ssh_key: KeyFileChange::Keep,
            ssh_passphrase: PasswordChange::Keep,
        };
        self.test_input(&draft, Some(id))
    }
}

/// The command error for a driver error: its stable code, its message, and the server's error code and the error's
/// position if the server sent them (MASTER.md §7.6).
pub fn db_error(error: &DbError) -> CommandError {
    let command_error = CommandError::new(error.code(), error.to_string());
    match error.server_error() {
        Some(server) => {
            let command_error = command_error.with_server_code(server.code.clone());
            match server.position {
                Some(position) => command_error.with_position(position.into()),
                None => command_error,
            }
        }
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
            ssh: None,
        })
    }
    .await;
    if let Err(error) = noila_core::DbSession::close(Box::new(session)).await {
        tracing::debug!("closing the test connection failed: {error}");
    }
    result
}

/// A tunnel that [`open_tunnel`] opened, or the unknown host key that stopped it.
pub enum OpenedTunnel {
    Open(Tunnel),
    UnknownHostKey(HostKeyPrompt),
}

/// Opens the tunnel of `input`. An unknown host key ends it before anything is sent to the SSH server, and comes
/// back for the user to decide on.
pub async fn open_tunnel(
    tunnels: &Tunnels,
    input: TunnelInput,
) -> Result<OpenedTunnel, CommandError> {
    let opened = Tunnel::open(
        &input.config,
        &input.secrets,
        &tunnels.known_hosts(),
        &input.target,
    )
    .await;
    drop(input.secrets);
    match opened {
        Ok(tunnel) => Ok(OpenedTunnel::Open(tunnel)),
        Err(SshError::HostKeyUnknown { key, other_types }) => {
            let mut known_types: Vec<String> = other_types
                .into_iter()
                .map(|known| known.key_type)
                .collect();
            known_types.sort();
            known_types.dedup();
            tracing::info!(
                "the SSH server {} presented an unknown host key {} {}",
                key.display_host(),
                key.key_type,
                key.fingerprint
            );
            Ok(OpenedTunnel::UnknownHostKey(
                tunnels.ask(*key, known_types)?,
            ))
        }
        Err(error) => {
            tracing::info!("the SSH tunnel could not be opened: {error}");
            Err(ssh_error(&error))
        }
    }
}

/// Runs a connection test: directly, or through a tunnel that is opened for it and closed after it. An unknown host
/// key ends the test before anything is sent to the SSH server, and comes back for the user to decide on.
pub async fn run_test_input(
    tunnels: &Tunnels,
    input: ConnectInput,
) -> Result<TestOutcome, CommandError> {
    let ConnectInput {
        mut config,
        secrets,
        tunnel,
    } = input;
    let Some(tunnel_input) = tunnel else {
        tracing::info!(
            "testing a connection to {}:{}",
            config.dial.host,
            config.dial.port
        );
        return run_test(&config, secrets)
            .await
            .map(|report| TestOutcome::Connected { report })
            .map_err(|error| {
                tracing::info!("the connection test failed: {error}");
                db_error(&error)
            });
    };
    tracing::info!(
        "testing a connection to {}:{} through the SSH server {}:{}",
        tunnel_input.target.host,
        tunnel_input.target.port,
        tunnel_input.config.server.host,
        tunnel_input.config.server.port
    );
    let tunnel = match open_tunnel(tunnels, tunnel_input).await? {
        OpenedTunnel::Open(tunnel) => tunnel,
        OpenedTunnel::UnknownHostKey(prompt) => {
            return Ok(TestOutcome::UnknownHostKey { prompt });
        }
    };
    // The driver dials the tunnel; TLS still checks the database server's own name (ADR-0017).
    config.dial = tunnel.local_endpoint().clone();
    let result = run_test(&config, secrets).await;
    let forward_error = tunnel.forward_error();
    let tunnel_report = TunnelReport::of(tunnel.host_key());
    tunnel.close().await;
    match result {
        Ok(report) => Ok(TestOutcome::Connected {
            report: TestReport {
                ssh: Some(tunnel_report),
                ..report
            },
        }),
        Err(error) => {
            tracing::info!("the connection test through the tunnel failed: {error}");
            // A refused forwarding closes the driver's connection at once; the SSH server's reason says more.
            Err(match forward_error {
                Some(forward_error) => ssh_error(&forward_error),
                None => db_error(&error),
            })
        }
    }
}

/// Runs `work` with the app's state on a blocking thread: the app database, the credential store and the vault all
/// block, and the credential store can wait for the user.
pub async fn blocking<T: Send + 'static>(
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

/// Saves the changes to a connection and its secrets. Its open session, if it has one, is closed: it was opened with
/// the old settings.
#[tauri::command]
#[specta::specta]
pub async fn update_connection(
    app: AppHandle,
    id: String,
    draft: ConnectionDraft,
) -> Result<SavedConnection, CommandError> {
    let saved = {
        let id = id.clone();
        blocking(app.clone(), move |service| service.update(&id, &draft)).await?
    };
    app.state::<Sessions>().close(&id).await;
    Ok(saved)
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

/// Deletes a connection and its secrets, after closing its open session, if it has one.
#[tauri::command]
#[specta::specta]
pub async fn delete_connection(app: AppHandle, id: String) -> Result<(), CommandError> {
    app.state::<Sessions>().close(&id).await;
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

/// Connects with the dialog's settings, through its SSH tunnel if it has one, and reports the server and its TLS, or
/// the structured error, or an SSH host key for the user to decide on. `existing` is the saved connection whose kept
/// secrets the test uses.
#[tauri::command]
#[specta::specta]
pub async fn test_connection(
    app: AppHandle,
    draft: ConnectionDraft,
    existing: Option<String>,
) -> Result<TestOutcome, CommandError> {
    let input = blocking(app.clone(), move |service| {
        service.test_input(&draft, existing.as_deref())
    })
    .await?;
    run_test_input(&app.state::<Tunnels>(), input).await
}

#[cfg(test)]
mod tests;
