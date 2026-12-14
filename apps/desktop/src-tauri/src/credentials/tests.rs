//! Tests of the app's secret store: the operating system's store stands in as a store in memory, and the vault is a
//! real vault in a temporary folder.

use std::sync::Arc;

use noila_secrets::Secret;

use super::{Credentials, Password, SecretStoreStatus, VAULT_FILE_NAME, VaultState, secrets_error};
use crate::test_support::MemoryStore;

fn vault_status(state: VaultState) -> SecretStoreStatus {
    SecretStoreStatus::Vault { state }
}

#[test]
fn with_an_os_store_secrets_go_there_and_there_is_no_vault() {
    let store = Arc::new(MemoryStore::default());
    let credentials = Credentials::with_store(store.clone());

    assert_eq!(credentials.status().unwrap(), SecretStoreStatus::Os);
    let id = credentials.add(&Secret::new("first")).unwrap();
    assert_eq!(store.secret(id.as_str()).as_deref(), Some("first"));
    credentials.replace(&id, &Secret::new("second")).unwrap();
    assert_eq!(credentials.get(&id).unwrap().unwrap().expose(), "second");
    credentials.remove(&id).unwrap();
    assert!(credentials.get(&id).unwrap().is_none());

    for result in [
        credentials.create_vault(&Secret::new("long enough")),
        credentials.unlock_vault(&Secret::new("long enough")),
    ] {
        assert_eq!(result.unwrap_err().code, "SECRETS_NO_VAULT");
    }
}

/// One test for the whole vault flow: each creation and unlock runs Argon2id with 64 MiB, which takes over a second
/// in a debug build.
#[test]
fn without_an_os_store_the_vault_is_created_locked_and_unlocked() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(VAULT_FILE_NAME);
    let credentials = Credentials::vault_only(path.clone());

    // Missing: nothing can be stored until there is a master password.
    assert_eq!(
        credentials.status().unwrap(),
        vault_status(VaultState::Missing)
    );
    assert_eq!(
        credentials.add(&Secret::new("p")).unwrap_err().code,
        "SECRETS_VAULT_MISSING"
    );
    assert_eq!(
        credentials
            .create_vault(&Secret::new("seven77"))
            .unwrap_err()
            .code,
        "SECRETS_MASTER_PASSWORD_TOO_SHORT"
    );
    assert!(!path.exists());

    credentials
        .create_vault(&Secret::new("correct horse"))
        .unwrap();
    assert_eq!(
        credentials.status().unwrap(),
        vault_status(VaultState::Unlocked)
    );
    let id = credentials.add(&Secret::new("database password")).unwrap();
    assert_eq!(
        credentials.get(&id).unwrap().unwrap().expose(),
        "database password"
    );

    // The next run finds the vault locked.
    let next_run = Credentials::vault_only(path.clone());
    assert_eq!(next_run.status().unwrap(), vault_status(VaultState::Locked));
    assert_eq!(next_run.get(&id).unwrap_err().code, "SECRETS_VAULT_LOCKED");
    assert_eq!(
        next_run
            .create_vault(&Secret::new("another one"))
            .unwrap_err()
            .code,
        "SECRETS_VAULT_EXISTS"
    );
    let wrong = next_run
        .unlock_vault(&Secret::new("wrong horse"))
        .unwrap_err();
    assert_eq!(wrong.code, "SECRETS_WRONG_MASTER_PASSWORD");
    assert!(!wrong.message.contains("horse"));
    next_run
        .unlock_vault(&Secret::new("correct horse"))
        .unwrap();
    assert_eq!(
        next_run.status().unwrap(),
        vault_status(VaultState::Unlocked)
    );
    assert_eq!(
        next_run.get(&id).unwrap().unwrap().expose(),
        "database password"
    );
}

#[test]
fn secrets_errors_get_stable_codes() {
    use noila_secrets::Error;
    let path = std::path::PathBuf::from("secrets.vault");
    let cases = [
        (
            Error::WrongMasterPassword { path: path.clone() },
            "SECRETS_WRONG_MASTER_PASSWORD",
        ),
        (
            Error::StoreLocked {
                reason: "locked".to_owned(),
            },
            "SECRETS_STORE_LOCKED",
        ),
        (
            Error::TooLarge {
                len: 70_000,
                max: 65_536,
            },
            "SECRETS_TOO_LARGE",
        ),
        (
            Error::NotAVault { path: path.clone() },
            "SECRETS_VAULT_UNREADABLE",
        ),
        (
            Error::Store {
                reason: "failed".to_owned(),
            },
            "SECRETS_FAILED",
        ),
    ];
    for (error, code) in cases {
        let command_error = secrets_error(&error);
        assert_eq!(command_error.code, code);
        assert_eq!(command_error.message, error.to_string());
    }
}

#[test]
fn a_password_from_the_webview_is_redacted_in_debug_output() {
    let password: Password = serde_json::from_str("\"hunter2-from-the-form\"").unwrap();
    assert_eq!(password.secret().expose(), "hunter2-from-the-form");
    assert!(!format!("{password:?}").contains("hunter2"));
}
