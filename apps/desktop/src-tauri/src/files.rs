//! Files that the user chooses in the operating system's open dialog (MASTER.md §4.1, §7.6, ADR-0021).
//!
//! The webview gets no file access and none of the dialog plugin's commands: it calls the commands here, which open
//! the dialog from Rust. A certificate's path goes back to the webview, because certificates are public. A client
//! key and an SSH private key are secrets (R6): Rust reads the file and keeps the key in memory under a random token
//! until the connection is saved or the dialog is closed, and the webview gets only the token and the file name.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use noila_secrets::{MAX_SECRET_LEN, Secret, SecretId};
use serde::Serialize;
use tauri::{AppHandle, State, Window};
use tauri_plugin_dialog::DialogExt;
use zeroize::Zeroizing;

use crate::credentials::secrets_error;
use crate::error::CommandError;
use crate::tunnel::ssh_error;

/// The file extensions of PEM files that the dialogs offer first.
const PEM_EXTENSIONS: &[&str] = &["pem", "crt", "cer", "key"];

/// Client keys and SSH private keys read from files, by token, until the connection that uses them is saved or the
/// dialog is closed. Each key's memory is wiped when it is dropped.
#[derive(Default)]
pub struct PendingKeys(Mutex<HashMap<String, Secret>>);

impl PendingKeys {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Secret>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps `key` and returns its token: 32 random lowercase hexadecimal characters.
    pub fn insert(&self, key: Secret) -> Result<String, CommandError> {
        let token = SecretId::generate()
            .map_err(|error| secrets_error(&error))?
            .as_str()
            .to_owned();
        self.lock().insert(token.clone(), key);
        Ok(token)
    }

    /// The key kept under `token`.
    pub fn get(&self, token: &str) -> Option<Secret> {
        self.lock().get(token).cloned()
    }

    /// Forgets the key kept under `token`.
    pub fn remove(&self, token: &str) {
        self.lock().remove(token);
    }
}

/// A client key that Rust read and keeps: its token and the name of its file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ChosenClientKey {
    /// What `create_connection`, `update_connection` and `test_connection` take as the key.
    pub token: String,
    /// The file's name, without its folder, for the dialog to show.
    pub file_name: String,
}

/// An SSH private key that Rust read and keeps: its token, the name of its file, and whether it needs a passphrase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ChosenSshKey {
    /// What `create_connection`, `update_connection` and `test_connection` take as the SSH key.
    pub token: String,
    /// The file's name, without its folder, for the dialog to show.
    pub file_name: String,
    /// Whether the key is encrypted, so that the dialog asks for its passphrase.
    pub encrypted: bool,
}

/// Opens the dialog for one file, modal to `window`, and returns the chosen path, or `None` if it was cancelled.
/// Without a filter, every file is shown.
async fn pick_file(
    app: &AppHandle,
    window: &Window,
    title: &str,
    filter: Option<(&str, &[&str])>,
    directory: Option<PathBuf>,
) -> Result<Option<PathBuf>, CommandError> {
    let mut dialog = app.dialog().file().set_parent(window).set_title(title);
    if let Some((name, extensions)) = filter {
        dialog = dialog.add_filter(name, extensions);
    }
    if let Some(directory) = directory {
        dialog = dialog.set_directory(directory);
    }
    // The plugin opens the dialog on the main thread; this thread only waits for it.
    let picked = tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_file())
        .await
        .map_err(|error| {
            CommandError::new("FILE_DIALOG_FAILED", "The file dialog could not be opened.")
                .with_detail(error.to_string())
        })?;
    picked
        .map(|path| {
            path.into_path().map_err(|error| {
                CommandError::new("FILE_DIALOG_FAILED", "The chosen file has no local path.")
                    .with_detail(error.to_string())
            })
        })
        .transpose()
}

/// Opens the dialog to choose a certificate file (a CA file or a client certificate). Returns its path, or `null` if
/// the dialog was cancelled.
#[tauri::command]
#[specta::specta]
pub async fn choose_certificate_file(
    app: AppHandle,
    window: Window,
    title: String,
    filter_name: String,
) -> Result<Option<String>, CommandError> {
    let filter = Some((filter_name.as_str(), PEM_EXTENSIONS));
    let Some(path) = pick_file(&app, &window, &title, filter, None).await? else {
        return Ok(None);
    };
    path.into_os_string().into_string().map(Some).map_err(|_| {
        CommandError::new(
            "FILE_PATH_NOT_UNICODE",
            "Noila cannot save a path that is not valid Unicode. Move the file to a folder with a plain name.",
        )
    })
}

/// Reads a client key file: at most [`MAX_SECRET_LEN`] bytes of UTF-8 text with an unencrypted PEM private key.
pub fn read_client_key(path: &Path) -> Result<Secret, CommandError> {
    let read_failed = |error: std::io::Error| {
        CommandError::new("FILE_READ_FAILED", "The file could not be read.")
            .with_detail(error.to_string())
    };
    let length = std::fs::metadata(path).map_err(read_failed)?.len();
    if length > MAX_SECRET_LEN as u64 {
        return Err(CommandError::new(
            "CLIENT_KEY_TOO_LARGE",
            format!("A client key file has at most {MAX_SECRET_LEN} bytes."),
        ));
    }
    let bytes = Zeroizing::new(std::fs::read(path).map_err(read_failed)?);
    let not_a_key = || {
        CommandError::new(
            "CLIENT_KEY_NOT_PEM",
            "The file is not a private key in PEM format.",
        )
    };
    let text = std::str::from_utf8(&bytes).map_err(|_| not_a_key())?;
    if text.contains("-----BEGIN ENCRYPTED PRIVATE KEY-----") {
        return Err(CommandError::new(
            "CLIENT_KEY_ENCRYPTED",
            "The private key is encrypted. Noila needs a key without a passphrase.",
        ));
    }
    if !(text.contains("-----BEGIN ") && text.contains("PRIVATE KEY-----")) {
        return Err(not_a_key());
    }
    Ok(Secret::new(text))
}

/// Opens the dialog to choose the client certificate's private key, and reads the key. Returns its token and file
/// name, or `null` if the dialog was cancelled. The key itself never reaches the webview.
#[tauri::command]
#[specta::specta]
pub async fn choose_client_key(
    app: AppHandle,
    window: Window,
    keys: State<'_, PendingKeys>,
    title: String,
    filter_name: String,
) -> Result<Option<ChosenClientKey>, CommandError> {
    let filter = Some((filter_name.as_str(), PEM_EXTENSIONS));
    let Some(path) = pick_file(&app, &window, &title, filter, None).await? else {
        return Ok(None);
    };
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let key = tauri::async_runtime::spawn_blocking(move || read_client_key(&path))
        .await
        .map_err(|error| {
            CommandError::new("FILE_READ_FAILED", "The file could not be read.")
                .with_detail(error.to_string())
        })??;
    let token = keys.insert(key)?;
    Ok(Some(ChosenClientKey { token, file_name }))
}

/// Reads an SSH private key file: at most [`MAX_SECRET_LEN`] bytes of text that the SSH crate can read as a private
/// key. Returns the key and whether it is encrypted; nothing is decrypted.
pub fn read_ssh_key(path: &Path) -> Result<(Secret, bool), CommandError> {
    let read_failed = |error: std::io::Error| {
        CommandError::new("FILE_READ_FAILED", "The file could not be read.")
            .with_detail(error.to_string())
    };
    let length = std::fs::metadata(path).map_err(read_failed)?.len();
    if length > MAX_SECRET_LEN as u64 {
        return Err(CommandError::new(
            "SSH_KEY_FILE_TOO_LARGE",
            format!("An SSH key file has at most {MAX_SECRET_LEN} bytes."),
        ));
    }
    let bytes = Zeroizing::new(std::fs::read(path).map_err(read_failed)?);
    let text = std::str::from_utf8(&bytes).map_err(|_| {
        CommandError::new(
            "SSH_KEY_INVALID",
            "The file is not a private key: it is not text.",
        )
    })?;
    let key = Secret::new(text);
    let encrypted = noila_ssh::private_key_is_encrypted(&key).map_err(|error| ssh_error(&error))?;
    Ok((key, encrypted))
}

/// The user's OpenSSH folder, where the key dialog starts, if it exists.
fn ssh_folder() -> Option<PathBuf> {
    std::env::home_dir()
        .map(|home| home.join(".ssh"))
        .filter(|folder| folder.is_dir())
}

/// Opens the dialog to choose the private key of an SSH tunnel, and reads the key. Returns its token, file name and
/// whether it is encrypted, or `null` if the dialog was cancelled. The key itself never reaches the webview.
#[tauri::command]
#[specta::specta]
pub async fn choose_ssh_key(
    app: AppHandle,
    window: Window,
    keys: State<'_, PendingKeys>,
    title: String,
) -> Result<Option<ChosenSshKey>, CommandError> {
    // Key files often have no extension (`id_ed25519`), so every file is shown.
    let Some(path) = pick_file(&app, &window, &title, None, ssh_folder()).await? else {
        return Ok(None);
    };
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (key, encrypted) = tauri::async_runtime::spawn_blocking(move || read_ssh_key(&path))
        .await
        .map_err(|error| {
            CommandError::new("FILE_READ_FAILED", "The file could not be read.")
                .with_detail(error.to_string())
        })??;
    let token = keys.insert(key)?;
    Ok(Some(ChosenSshKey {
        token,
        file_name,
        encrypted,
    }))
}

/// Forgets a key file that was chosen but not saved, a client key or an SSH key, for example because the dialog was
/// closed.
#[tauri::command]
#[specta::specta]
pub fn discard_client_key(keys: State<'_, PendingKeys>, token: String) -> Result<(), CommandError> {
    keys.remove(&token);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{PendingKeys, read_client_key};
    use noila_secrets::Secret;

    fn write(dir: &Path, name: &str, contents: &[u8]) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, contents).unwrap();
        path
    }

    const KEY: &str =
        "-----BEGIN PRIVATE KEY-----\nbm9pbGEtdGVzdC1rZXktZGF0YQ==\n-----END PRIVATE KEY-----\n";

    #[test]
    fn reads_an_unencrypted_pem_private_key() {
        let dir = tempfile::tempdir().unwrap();
        for header in ["PRIVATE KEY", "RSA PRIVATE KEY", "EC PRIVATE KEY"] {
            let text = KEY.replace("PRIVATE KEY", header);
            let path = write(dir.path(), "client.key", text.as_bytes());
            assert_eq!(read_client_key(&path).unwrap().expose(), text);
        }
    }

    #[test]
    fn refuses_files_that_are_not_usable_keys() {
        let dir = tempfile::tempdir().unwrap();
        let cases: [(&str, Vec<u8>, &str); 5] = [
            (
                "certificate.pem",
                b"-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n".to_vec(),
                "CLIENT_KEY_NOT_PEM",
            ),
            (
                "binary.der",
                vec![0x30, 0x82, 0xff, 0xfe, 0x00],
                "CLIENT_KEY_NOT_PEM",
            ),
            (
                "encrypted.pem",
                KEY.replace("PRIVATE KEY", "ENCRYPTED PRIVATE KEY")
                    .into_bytes(),
                "CLIENT_KEY_ENCRYPTED",
            ),
            (
                "huge.pem",
                format!("{KEY}{}", "A".repeat(super::MAX_SECRET_LEN)).into_bytes(),
                "CLIENT_KEY_TOO_LARGE",
            ),
            ("empty.pem", Vec::new(), "CLIENT_KEY_NOT_PEM"),
        ];
        for (name, contents, code) in cases {
            let path = write(dir.path(), name, &contents);
            let error = read_client_key(&path).unwrap_err();
            assert_eq!(error.code, code, "{name}");
            assert!(
                !error.message.contains("bm9pbGE"),
                "{name}: the message must not quote the file"
            );
        }
        let missing = read_client_key(&dir.path().join("missing.pem")).unwrap_err();
        assert_eq!(missing.code, "FILE_READ_FAILED");
    }

    #[test]
    fn pending_keys_are_kept_by_random_token_until_removed() {
        let keys = PendingKeys::default();
        let first = keys.insert(Secret::new("first key")).unwrap();
        let second = keys.insert(Secret::new("second key")).unwrap();
        assert_ne!(first, second);
        assert_eq!(first.len(), 32);
        assert_eq!(keys.get(&first).unwrap().expose(), "first key");
        keys.remove(&first);
        assert!(keys.get(&first).is_none());
        assert_eq!(keys.get(&second).unwrap().expose(), "second key");
        assert!(keys.get("unknown").is_none());
    }
}
