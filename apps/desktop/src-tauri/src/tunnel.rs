//! SSH tunnels in the app (MASTER.md §7.9, T2.6b, ADR-0023): which `known_hosts` files are used, the host keys that
//! wait for the user's decision, and the command that trusts one.
//!
//! Host keys are checked against the app's own `known_hosts` file in the app-data directory and, read-only, the
//! user's `~/.ssh/known_hosts` (ADR-0022). An unknown key is not an error for the UI: the connection test returns it
//! with a token, the UI shows its fingerprint, and only if the user trusts it does `trust_ssh_host_key` write it to
//! the app's file. The webview sends back only the token, so it can trust only a key that a server presented.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use noila_secrets::SecretId;
use noila_ssh::{HostKey, KnownHosts, SshError};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::credentials::secrets_error;
use crate::error::CommandError;

/// The app's own `known_hosts` file in the app-data directory.
pub const KNOWN_HOSTS_FILE_NAME: &str = "known_hosts";

/// The most host keys kept for a decision. The oldest is dropped first, so that keys the user never decided on
/// cannot pile up.
const MAX_PENDING_HOST_KEYS: usize = 16;

/// An SSH server's host key that is not in any `known_hosts` file, as the UI shows it for the user's decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HostKeyPrompt {
    /// What `trust_ssh_host_key` takes: 32 random lowercase hexadecimal characters.
    pub token: String,
    /// The SSH server as `known_hosts` names it: the host, or `[host]:port` for a port other than 22.
    pub server: String,
    /// The key type, such as `ssh-ed25519`.
    pub key_type: String,
    /// The SHA-256 fingerprint as `ssh-keygen -l` shows it: `SHA256:` and Base64 without padding.
    pub fingerprint: String,
    /// The key types that the files record for this server, if any. Not empty means that the server is known with
    /// another type of key, which can mean that it changed its keys.
    pub known_types: Vec<String>,
}

/// The SSH server and its checked host key, for the report of a test through a tunnel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TunnelReport {
    /// The SSH server as `host:port`.
    pub server: String,
    /// The key type, such as `ssh-ed25519`.
    pub key_type: String,
    /// The SHA-256 fingerprint.
    pub fingerprint: String,
}

impl TunnelReport {
    pub fn of(key: &HostKey) -> Self {
        Self {
            server: key.display_host(),
            key_type: key.key_type.clone(),
            fingerprint: key.fingerprint.clone(),
        }
    }
}

/// The SSH state of the app, managed as Tauri state.
pub struct Tunnels {
    own_file: PathBuf,
    user_file: Option<PathBuf>,
    /// Host keys waiting for the user's decision, by token, with the order they arrived in.
    pending: Mutex<Vec<(String, HostKey)>>,
}

impl Tunnels {
    /// Checks host keys against `own_file` and, read-only, the user's OpenSSH file, if there is a home directory.
    pub fn new(own_file: PathBuf) -> Self {
        Self::with_files(own_file, KnownHosts::user_file())
    }

    /// Checks host keys against these files.
    pub fn with_files(own_file: PathBuf, user_file: Option<PathBuf>) -> Self {
        Self {
            own_file,
            user_file,
            pending: Mutex::new(Vec::new()),
        }
    }

    /// The `known_hosts` files of every tunnel.
    pub fn known_hosts(&self) -> KnownHosts {
        let known_hosts = KnownHosts::new(&self.own_file);
        match &self.user_file {
            Some(user_file) => known_hosts.with_read_only(user_file),
            None => known_hosts,
        }
    }

    fn pending(&self) -> MutexGuard<'_, Vec<(String, HostKey)>> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps an unknown host key until the user decides, and returns what the UI shows.
    pub fn ask(
        &self,
        key: HostKey,
        known_types: Vec<String>,
    ) -> Result<HostKeyPrompt, CommandError> {
        let token = SecretId::generate()
            .map_err(|error| secrets_error(&error))?
            .as_str()
            .to_owned();
        let prompt = HostKeyPrompt {
            token: token.clone(),
            server: key.display_host(),
            key_type: key.key_type.clone(),
            fingerprint: key.fingerprint.clone(),
            known_types,
        };
        let mut pending = self.pending();
        if pending.len() >= MAX_PENDING_HOST_KEYS {
            pending.remove(0);
        }
        pending.push((token, key));
        Ok(prompt)
    }

    /// Records the host key kept under `token` in the app's `known_hosts` file. Blocks: it reads and writes files.
    pub fn trust(&self, token: &str) -> Result<(), CommandError> {
        let key = {
            let mut pending = self.pending();
            let index = pending
                .iter()
                .position(|(kept, _)| kept == token)
                .ok_or_else(|| {
                    CommandError::new(
                        "SSH_HOST_KEY_EXPIRED",
                        "The host key is no longer waiting for a decision. Test the connection again.",
                    )
                })?;
            pending.remove(index).1
        };
        self.known_hosts()
            .trust(&key)
            .map_err(|error| ssh_error(&error))?;
        tracing::info!(
            "trusted the SSH host key {} {} of {}",
            key.key_type,
            key.fingerprint,
            key.display_host()
        );
        Ok(())
    }
}

/// The command error for an SSH error: its stable code and its message, which names no secret (ADR-0022).
pub fn ssh_error(error: &SshError) -> CommandError {
    CommandError::new(error.code(), error.to_string())
}

/// Trusts the SSH host key that a connection test returned, so that later connections accept it without asking.
#[tauri::command]
#[specta::specta]
pub async fn trust_ssh_host_key(app: AppHandle, token: String) -> Result<(), CommandError> {
    tauri::async_runtime::spawn_blocking(move || app.state::<Tunnels>().trust(&token))
        .await
        .unwrap_or_else(|error| {
            Err(
                CommandError::new("TASK_FAILED", "The operation stopped unexpectedly.")
                    .with_detail(error.to_string()),
            )
        })
}

#[cfg(test)]
mod tests;
