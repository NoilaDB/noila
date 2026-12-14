//! What a tunnel needs: the SSH server, the user and how they log in. Secrets come separately.

use std::fmt;
use std::time::Duration;

use noila_core::{Endpoint, Secret};

use crate::SshError;

/// How often a tunnel sends a keepalive when the server has been silent (MASTER.md §7.9: keepalive on).
pub const DEFAULT_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(15);
/// How many keepalives in a row may go unanswered before the tunnel counts the connection as lost.
pub const DEFAULT_KEEPALIVE_MAX: usize = 3;

/// How the user logs in to the SSH server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMethod {
    /// A password, in [`SshSecrets::password`].
    Password,
    /// A private key, in [`SshSecrets::private_key`], with its passphrase in [`SshSecrets::passphrase`] if it is
    /// encrypted.
    PrivateKey,
}

/// The settings of an SSH connection. It holds nothing secret, so it may be logged; secrets come in
/// [`SshSecrets`] (R6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshConfig {
    /// The SSH server. The host is a name or an IP address, without brackets.
    pub server: Endpoint,
    /// The SSH user.
    pub user: String,
    /// How the user logs in.
    pub auth: AuthMethod,
    /// The longest time that connecting, the handshake and authentication may take together.
    pub connect_timeout: Duration,
    /// How long the server may be silent before the tunnel sends a keepalive. Keepalives cannot be turned off.
    pub keepalive_interval: Duration,
    /// How many keepalives in a row may go unanswered before the connection counts as lost; at least 1.
    pub keepalive_max: usize,
}

impl SshConfig {
    /// Settings with the default keepalive ([`DEFAULT_KEEPALIVE_INTERVAL`], [`DEFAULT_KEEPALIVE_MAX`]).
    pub fn new(
        server: Endpoint,
        user: impl Into<String>,
        auth: AuthMethod,
        connect_timeout: Duration,
    ) -> Self {
        Self {
            server,
            user: user.into(),
            auth,
            connect_timeout,
            keepalive_interval: DEFAULT_KEEPALIVE_INTERVAL,
            keepalive_max: DEFAULT_KEEPALIVE_MAX,
        }
    }

    /// The SSH server as `host:port`, for messages.
    pub(crate) fn endpoint_text(&self) -> String {
        endpoint_text(&self.server)
    }

    /// Checks the settings without the secrets: a host that a `known_hosts` line can hold, a port, a user without
    /// control characters, a timeout, and keepalives on. [`Tunnel::open`](crate::Tunnel::open) checks the same, so
    /// an app can refuse settings when they are saved instead of when they are used.
    ///
    /// # Errors
    ///
    /// [`SshError::InvalidConfig`] with the first problem found.
    pub fn check(&self) -> Result<(), SshError> {
        check_host("SSH server host", &self.server.host)?;
        if self.server.port == 0 {
            return Err(invalid("the SSH server port must be from 1 to 65535"));
        }
        if self.user.is_empty() {
            return Err(invalid("the SSH user is empty"));
        }
        if self.user.chars().any(char::is_control) {
            return Err(invalid("the SSH user contains control characters"));
        }
        if self.connect_timeout.is_zero() {
            return Err(invalid("the connect timeout must be longer than 0"));
        }
        if self.keepalive_interval.is_zero() || self.keepalive_max == 0 {
            return Err(invalid("keepalives cannot be turned off"));
        }
        Ok(())
    }

    /// Checks the settings, the secrets that the login method needs, and the forwarding target.
    pub(crate) fn validate(&self, secrets: &SshSecrets, target: &Endpoint) -> Result<(), SshError> {
        self.check()?;
        match self.auth {
            AuthMethod::Password if secrets.password.is_none() => {
                return Err(invalid("the SSH password is missing"));
            }
            AuthMethod::PrivateKey if secrets.private_key.is_none() => {
                return Err(invalid("the private key is missing"));
            }
            AuthMethod::Password | AuthMethod::PrivateKey => {}
        }
        if target.host.is_empty() || target.host.chars().any(|c| c.is_whitespace()) {
            return Err(invalid(
                "the database host must not be empty or contain spaces",
            ));
        }
        if target.port == 0 {
            return Err(invalid("the database port must be from 1 to 65535"));
        }
        Ok(())
    }
}

/// The secrets of an SSH login. Each is wiped from memory when it is dropped, and `Debug` shows only which ones are
/// set (R6).
#[derive(Clone, Default)]
pub struct SshSecrets {
    /// The password, for [`AuthMethod::Password`].
    pub password: Option<Secret>,
    /// The private key in OpenSSH, PEM (PKCS#1 or PKCS#8) or PuTTY format, for [`AuthMethod::PrivateKey`].
    pub private_key: Option<Secret>,
    /// The private key's passphrase, if the key is encrypted.
    pub passphrase: Option<Secret>,
}

impl fmt::Debug for SshSecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SshSecrets")
            .field("password", &self.password.is_some())
            .field("private_key", &self.private_key.is_some())
            .field("passphrase", &self.passphrase.is_some())
            .finish()
    }
}

/// A host that can be written into a `known_hosts` line as it is: a name or an address without brackets, spaces,
/// commas or pattern characters.
pub(crate) fn check_host(what: &str, host: &str) -> Result<(), SshError> {
    if host.is_empty() {
        return Err(invalid(&format!("the {what} is empty")));
    }
    if host.starts_with('@')
        || host.starts_with('|')
        || host
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "#,*?![]".contains(c))
    {
        return Err(invalid(&format!(
            "the {what} must be a host name or an IP address, without brackets, spaces, commas or the characters # * ? !"
        )));
    }
    Ok(())
}

pub(crate) fn endpoint_text(endpoint: &Endpoint) -> String {
    if endpoint.host.contains(':') {
        format!("[{}]:{}", endpoint.host, endpoint.port)
    } else {
        format!("{}:{}", endpoint.host, endpoint.port)
    }
}

fn invalid(message: &str) -> SshError {
    SshError::InvalidConfig(message.to_owned())
}
