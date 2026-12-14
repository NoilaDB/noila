//! Tests of saved connections and their secrets. The credential store is a store in memory and the app database a
//! real file in a temporary folder; the vault tests use a real vault.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use noila_core::{DbError, ServerError, TlsMode};
use noila_secrets::Secret;
use noila_storage::{DATABASE_FILE_NAME, Storage};
use tempfile::TempDir;

use super::{
    ConnectInput, ConnectionColor, ConnectionDraft, ConnectionSettings, KeyFileChange,
    PasswordChange, SavedConnection, Service, SshAuthSetting, SshSettings, TlsModeSetting,
    db_error,
};
use crate::credentials::{Credentials, Password, VAULT_FILE_NAME};
use crate::files::PendingKeys;
use crate::test_support::MemoryStore;

/// A change that makes a value invalid.
type Change = Box<dyn Fn(&mut ConnectionSettings)>;
/// A change that makes an SSH setting invalid.
type SshChange = Box<dyn Fn(&mut SshSettings)>;

/// Test values only. Unusual enough that a match in the database file cannot be a coincidence.
const PASSWORD: &str = "N0ila-test-pass-7f3a9c-shahar";
const NEW_PASSWORD: &str = "N0ila-test-pass-2b8e41-daryo";
const CLIENT_KEY: &str = "-----BEGIN NOILA TEST KEY-----\nbm9pbGEtdGVzdC1jbGllbnQta2V5LWRhdGEtMDEyMzQ1Njc4OWFiY2RlZg\nbm9pbGEtdGVzdC1jbGllbnQta2V5LWRhdGEtZmVkY2JhOTg3NjU0MzIxMA\n-----END NOILA TEST KEY-----\n";
const SSH_PASSWORD: &str = "N0ila-test-ssh-pass-5d1c07-tog";
const SSH_PASSPHRASE: &str = "N0ila-test-ssh-phrase-9e6b22-vodiy";
/// Not a real key: the app stores what `choose_ssh_key` read and checked, and these tests never open a tunnel.
const SSH_KEY: &str = "-----BEGIN NOILA TEST SSH KEY-----\nbm9pbGEtdGVzdC1zc2gta2V5LWRhdGEtMDEyMzQ1Njc4OWFiY2RlZg\nbm9pbGEtdGVzdC1zc2gta2V5LWRhdGEtZmVkY2JhOTg3NjU0MzIxMA\n-----END NOILA TEST SSH KEY-----\n";

struct Fixture {
    dir: TempDir,
    storage: Storage,
    store: Arc<MemoryStore>,
    credentials: Credentials,
    keys: PendingKeys,
}

impl Fixture {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let storage = Storage::open(&dir.path().join(DATABASE_FILE_NAME)).unwrap();
        let store = Arc::new(MemoryStore::default());
        let credentials = Credentials::with_store(store.clone());
        Self {
            dir,
            storage,
            store,
            credentials,
            keys: PendingKeys::default(),
        }
    }

    /// Like [`Fixture::new`], but on a system without a credential store: the vault at its default path.
    fn with_vault() -> Self {
        let fixture = Self::new();
        let credentials = Credentials::vault_only(fixture.dir.path().join(VAULT_FILE_NAME));
        Self {
            credentials,
            ..fixture
        }
    }

    fn service(&self) -> Service<'_> {
        Service {
            storage: &self.storage,
            credentials: &self.credentials,
            keys: &self.keys,
        }
    }

    fn database_path(&self) -> PathBuf {
        self.dir.path().join(DATABASE_FILE_NAME)
    }

    fn key_token(&self) -> String {
        self.keys.insert(Secret::new(CLIENT_KEY)).unwrap()
    }
}

fn settings(name: &str) -> ConnectionSettings {
    ConnectionSettings {
        name: name.to_owned(),
        group_id: None,
        color: None,
        production: false,
        host: "db.example.test".to_owned(),
        port: 3306,
        user: "app".to_owned(),
        database: None,
        tls_mode: TlsModeSetting::Preferred,
        tls_ca_file: None,
        tls_client_cert_file: None,
        ssh: None,
    }
}

fn draft(settings: ConnectionSettings, password: PasswordChange) -> ConnectionDraft {
    ConnectionDraft {
        settings,
        password,
        client_key: KeyFileChange::Keep,
        ssh_password: PasswordChange::Keep,
        ssh_key: KeyFileChange::Keep,
        ssh_passphrase: PasswordChange::Keep,
    }
}

fn set_password(value: &str) -> PasswordChange {
    PasswordChange::Set {
        value: Password::new(value),
    }
}

fn with_client_key(mut settings: ConnectionSettings) -> ConnectionSettings {
    settings.tls_mode = TlsModeSetting::VerifyIdentity;
    settings.tls_client_cert_file = Some("/home/me/client.pem".to_owned());
    settings
}

/// The secret IDs that the app database holds for a connection.
fn secret_ids(fixture: &Fixture, id: &str) -> (Option<String>, Option<String>) {
    let record = fixture.storage.connection(id).unwrap().unwrap();
    (
        record.fields.password_secret,
        record.fields.client_key_secret,
    )
}

/// Fails if `file` contains `secret`, or any 12-byte piece of it.
fn assert_not_in(file: &[u8], secret: &str, path: &Path) {
    let secret = secret.as_bytes();
    let pieces = secret.windows(12.min(secret.len())).step_by(4);
    for piece in std::iter::once(secret).chain(pieces) {
        assert!(
            !file.windows(piece.len()).any(|window| window == piece),
            "{} contains {:?}",
            path.display(),
            String::from_utf8_lossy(piece)
        );
    }
}

// --- AC: passwords never appear in the storage database ---

#[test]
fn passwords_and_client_keys_never_appear_in_the_app_database() {
    let fixture = Fixture::new();
    let service = fixture.service();

    // Every way a secret reaches the app: create, change, clone, and a test of a saved connection.
    let created = service
        .create(&ConnectionDraft {
            settings: with_client_key(settings("Orders")),
            password: set_password(PASSWORD),
            client_key: KeyFileChange::Set {
                token: fixture.key_token(),
            },
            ssh_password: PasswordChange::Keep,
            ssh_key: KeyFileChange::Keep,
            ssh_passphrase: PasswordChange::Keep,
        })
        .unwrap();
    let plain = service
        .create(&draft(settings("Reports"), set_password(PASSWORD)))
        .unwrap();
    service
        .update(
            &plain.id,
            &draft(settings("Reports"), set_password(NEW_PASSWORD)),
        )
        .unwrap();
    let copy = service
        .clone_connection(&created.id, "Orders (copy)")
        .unwrap();
    service
        .test_input(
            &ConnectionDraft {
                settings: with_client_key(settings("Orders")),
                password: PasswordChange::Keep,
                client_key: KeyFileChange::Keep,
                ssh_password: PasswordChange::Keep,
                ssh_key: KeyFileChange::Keep,
                ssh_passphrase: PasswordChange::Keep,
            },
            Some(&created.id),
        )
        .unwrap();

    // The secrets are in the store, under the IDs that the database holds.
    for id in [&created.id, &copy.id] {
        let (password_id, key_id) = secret_ids(&fixture, id);
        assert_eq!(
            fixture.store.secret(&password_id.unwrap()).as_deref(),
            Some(PASSWORD)
        );
        assert_eq!(
            fixture.store.secret(&key_id.unwrap()).as_deref(),
            Some(CLIENT_KEY)
        );
    }
    let (plain_password, _) = secret_ids(&fixture, &plain.id);
    assert_eq!(
        fixture.store.secret(&plain_password.unwrap()).as_deref(),
        Some(NEW_PASSWORD)
    );

    // And nowhere in the database file, not even in part.
    let path = fixture.database_path();
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.windows(6).any(|window| window == b"Orders"));
    for secret in [PASSWORD, NEW_PASSWORD, CLIENT_KEY] {
        assert_not_in(&bytes, secret, &path);
    }
    let journal = path.with_file_name(format!("{DATABASE_FILE_NAME}-journal"));
    assert!(!journal.exists(), "no transaction is left open");
}

// --- Creating ---

#[test]
fn a_new_connection_without_secrets_needs_no_store() {
    let fixture = Fixture::with_vault();
    let mut full = settings("  Buxoro — склад 🙂  ");
    full.color = Some(ConnectionColor::Teal);
    full.production = true;
    full.host = " db.example.test ".to_owned();
    full.database = Some("   ".to_owned());

    let saved = fixture
        .service()
        .create(&draft(full, PasswordChange::Keep))
        .unwrap();

    assert_eq!(saved.settings.name, "Buxoro — склад 🙂");
    assert_eq!(saved.settings.host, "db.example.test");
    assert_eq!(saved.settings.database, None);
    assert_eq!(saved.settings.color, Some(ConnectionColor::Teal));
    assert!(saved.settings.production);
    assert!(!saved.has_password && !saved.has_client_key);
    assert_eq!(secret_ids(&fixture, &saved.id), (None, None));
}

#[test]
fn a_password_needs_an_unlocked_vault_and_nothing_is_saved_without_one() {
    let fixture = Fixture::with_vault();
    let service = fixture.service();

    let error = service
        .create(&draft(settings("Orders"), set_password(PASSWORD)))
        .unwrap_err();

    assert_eq!(error.code, "SECRETS_VAULT_MISSING");
    assert!(service.list().unwrap().connections.is_empty());
}

#[test]
fn a_row_that_cannot_be_saved_leaves_no_secret_behind() {
    let fixture = Fixture::new();
    let mut unknown_group = with_client_key(settings("Orders"));
    unknown_group.group_id = Some("0123456789abcdef0123456789abcdef".to_owned());

    let error = fixture
        .service()
        .create(&ConnectionDraft {
            settings: unknown_group,
            password: set_password(PASSWORD),
            client_key: KeyFileChange::Set {
                token: fixture.key_token(),
            },
            ssh_password: PasswordChange::Keep,
            ssh_key: KeyFileChange::Keep,
            ssh_passphrase: PasswordChange::Keep,
        })
        .unwrap_err();

    assert_eq!(error.code, "GROUP_NOT_FOUND");
    assert!(fixture.store.secrets().is_empty());
    assert!(fixture.storage.connections().unwrap().is_empty());
}

#[test]
fn an_expired_client_key_changes_nothing() {
    let fixture = Fixture::new();
    let error = fixture
        .service()
        .create(&ConnectionDraft {
            settings: with_client_key(settings("Orders")),
            password: set_password(PASSWORD),
            client_key: KeyFileChange::Set {
                token: "0123456789abcdef0123456789abcdef".to_owned(),
            },
            ssh_password: PasswordChange::Keep,
            ssh_key: KeyFileChange::Keep,
            ssh_passphrase: PasswordChange::Keep,
        })
        .unwrap_err();
    assert_eq!(error.code, "CLIENT_KEY_EXPIRED");
    assert!(fixture.store.secrets().is_empty());
    assert!(fixture.storage.connections().unwrap().is_empty());
}

#[test]
fn a_saved_client_key_is_no_longer_pending() {
    let fixture = Fixture::new();
    let token = fixture.key_token();
    fixture
        .service()
        .create(&ConnectionDraft {
            settings: with_client_key(settings("Orders")),
            password: PasswordChange::Keep,
            client_key: KeyFileChange::Set {
                token: token.clone(),
            },
            ssh_password: PasswordChange::Keep,
            ssh_key: KeyFileChange::Keep,
            ssh_passphrase: PasswordChange::Keep,
        })
        .unwrap();
    assert!(fixture.keys.get(&token).is_none());
}

#[test]
fn a_client_certificate_and_its_key_go_together() {
    let fixture = Fixture::new();
    let service = fixture.service();

    let certificate_only = service
        .create(&draft(
            with_client_key(settings("Orders")),
            PasswordChange::Keep,
        ))
        .unwrap_err();
    assert_eq!(certificate_only.code, "CONNECTION_INVALID");
    assert_eq!(certificate_only.detail.as_deref(), Some("clientKey"));

    let key_only = service
        .create(&ConnectionDraft {
            settings: settings("Orders"),
            password: PasswordChange::Keep,
            client_key: KeyFileChange::Set {
                token: fixture.key_token(),
            },
            ssh_password: PasswordChange::Keep,
            ssh_key: KeyFileChange::Keep,
            ssh_passphrase: PasswordChange::Keep,
        })
        .unwrap_err();
    assert_eq!(key_only.code, "CONNECTION_INVALID");
    assert_eq!(key_only.detail.as_deref(), Some("tlsClientCertFile"));
    assert!(fixture.store.secrets().is_empty());
}

#[test]
fn settings_are_checked_before_anything_is_written() {
    let fixture = Fixture::new();
    let cases: Vec<(&str, Change)> = vec![
        ("name", Box::new(|s| s.name = "   ".to_owned())),
        ("name", Box::new(|s| s.name = "n".repeat(101))),
        ("host", Box::new(|s| s.host = String::new())),
        ("port", Box::new(|s| s.port = 0)),
        ("user", Box::new(|s| s.user = String::new())),
        ("database", Box::new(|s| s.database = Some("d".repeat(256)))),
        (
            "groupId",
            Box::new(|s| s.group_id = Some("staging".to_owned())),
        ),
        (
            "tlsCaFile",
            Box::new(|s| s.tls_ca_file = Some(String::new())),
        ),
    ];
    for (field, change) in cases {
        let mut refused = settings("Orders");
        change(&mut refused);
        let error = fixture
            .service()
            .create(&draft(refused, set_password(PASSWORD)))
            .unwrap_err();
        assert_eq!(error.code, "CONNECTION_INVALID", "{field}");
        assert_eq!(error.detail.as_deref(), Some(field));
    }
    assert!(fixture.store.secrets().is_empty());
    assert!(fixture.storage.connections().unwrap().is_empty());
}

// --- Editing ---

#[test]
fn keeping_changing_and_clearing_the_password() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let saved = service
        .create(&draft(settings("Orders"), set_password(PASSWORD)))
        .unwrap();
    let (first_id, _) = secret_ids(&fixture, &saved.id);
    let first_id = first_id.unwrap();

    // Keep: other settings change, the password stays.
    let mut renamed = settings("Orders EU");
    renamed.port = 3307;
    let kept = service
        .update(&saved.id, &draft(renamed.clone(), PasswordChange::Keep))
        .unwrap();
    assert!(kept.has_password);
    assert_eq!(kept.settings, renamed);
    assert_eq!(
        secret_ids(&fixture, &saved.id).0.as_deref(),
        Some(first_id.as_str())
    );

    // Set: the stored password is replaced under the same ID.
    service
        .update(
            &saved.id,
            &draft(renamed.clone(), set_password(NEW_PASSWORD)),
        )
        .unwrap();
    assert_eq!(
        secret_ids(&fixture, &saved.id).0.as_deref(),
        Some(first_id.as_str())
    );
    assert_eq!(
        fixture.store.secret(&first_id).as_deref(),
        Some(NEW_PASSWORD)
    );
    assert_eq!(fixture.store.secrets().len(), 1);

    // Clear: removed from the store and from the row.
    let cleared = service
        .update(&saved.id, &draft(renamed.clone(), PasswordChange::Clear))
        .unwrap();
    assert!(!cleared.has_password);
    assert_eq!(secret_ids(&fixture, &saved.id).0, None);
    assert!(fixture.store.secrets().is_empty());

    // Set again on a connection without one: a new ID.
    service
        .update(&saved.id, &draft(renamed, set_password(PASSWORD)))
        .unwrap();
    let (new_id, _) = secret_ids(&fixture, &saved.id);
    assert_ne!(new_id.as_deref(), Some(first_id.as_str()));
    assert_eq!(
        fixture.store.secret(&new_id.unwrap()).as_deref(),
        Some(PASSWORD)
    );
}

#[test]
fn keeping_changing_and_clearing_the_client_key() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let saved = service
        .create(&ConnectionDraft {
            settings: with_client_key(settings("Orders")),
            password: PasswordChange::Keep,
            client_key: KeyFileChange::Set {
                token: fixture.key_token(),
            },
            ssh_password: PasswordChange::Keep,
            ssh_key: KeyFileChange::Keep,
            ssh_passphrase: PasswordChange::Keep,
        })
        .unwrap();
    let key_id = secret_ids(&fixture, &saved.id).1.unwrap();

    let kept = service
        .update(
            &saved.id,
            &draft(with_client_key(settings("Orders")), PasswordChange::Keep),
        )
        .unwrap();
    assert!(kept.has_client_key);

    let other_key = fixture.keys.insert(Secret::new("other key")).unwrap();
    service
        .update(
            &saved.id,
            &ConnectionDraft {
                settings: with_client_key(settings("Orders")),
                password: PasswordChange::Keep,
                client_key: KeyFileChange::Set { token: other_key },
                ssh_password: PasswordChange::Keep,
                ssh_key: KeyFileChange::Keep,
                ssh_passphrase: PasswordChange::Keep,
            },
        )
        .unwrap();
    assert_eq!(fixture.store.secret(&key_id).as_deref(), Some("other key"));

    let cleared = service
        .update(
            &saved.id,
            &ConnectionDraft {
                settings: settings("Orders"),
                password: PasswordChange::Keep,
                client_key: KeyFileChange::Clear,
                ssh_password: PasswordChange::Keep,
                ssh_key: KeyFileChange::Keep,
                ssh_passphrase: PasswordChange::Keep,
            },
        )
        .unwrap();
    assert!(!cleared.has_client_key);
    assert!(fixture.store.secrets().is_empty());
}

#[test]
fn editing_an_unknown_connection_fails() {
    let fixture = Fixture::new();
    let error = fixture
        .service()
        .update(
            "0123456789abcdef0123456789abcdef",
            &draft(settings("Orders"), set_password(PASSWORD)),
        )
        .unwrap_err();
    assert_eq!(error.code, "CONNECTION_NOT_FOUND");
    assert!(fixture.store.secrets().is_empty());
}

// --- Cloning and deleting ---

#[test]
fn a_clone_gets_its_own_copies_of_the_secrets() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let group = service.create_group("Staging").unwrap();
    let mut source_settings = with_client_key(settings("Orders"));
    source_settings.group_id = Some(group.id);
    source_settings.color = Some(ConnectionColor::Red);
    source_settings.production = true;
    let source = service
        .create(&ConnectionDraft {
            settings: source_settings.clone(),
            password: set_password(PASSWORD),
            client_key: KeyFileChange::Set {
                token: fixture.key_token(),
            },
            ssh_password: PasswordChange::Keep,
            ssh_key: KeyFileChange::Keep,
            ssh_passphrase: PasswordChange::Keep,
        })
        .unwrap();

    let copy = service
        .clone_connection(&source.id, " Orders (copy) ")
        .unwrap();

    assert_ne!(copy.id, source.id);
    assert_eq!(
        copy.settings,
        ConnectionSettings {
            name: "Orders (copy)".to_owned(),
            ..source_settings
        }
    );
    assert!(copy.has_password && copy.has_client_key);
    let (source_password, source_key) = secret_ids(&fixture, &source.id);
    let (copy_password, copy_key) = secret_ids(&fixture, &copy.id);
    assert_ne!(source_password, copy_password);
    assert_ne!(source_key, copy_key);
    assert_eq!(fixture.store.secrets().len(), 4);

    // Deleting the copy leaves the source's secrets.
    service.delete(&copy.id).unwrap();
    assert_eq!(
        fixture.store.secret(&source_password.unwrap()).as_deref(),
        Some(PASSWORD)
    );
    assert_eq!(
        fixture.store.secret(&source_key.unwrap()).as_deref(),
        Some(CLIENT_KEY)
    );
    assert_eq!(fixture.store.secrets().len(), 2);
}

#[test]
fn deleting_a_connection_removes_its_secrets() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let saved = service
        .create(&ConnectionDraft {
            settings: with_client_key(settings("Orders")),
            password: set_password(PASSWORD),
            client_key: KeyFileChange::Set {
                token: fixture.key_token(),
            },
            ssh_password: PasswordChange::Keep,
            ssh_key: KeyFileChange::Keep,
            ssh_passphrase: PasswordChange::Keep,
        })
        .unwrap();
    let other = service
        .create(&draft(settings("Reports"), set_password(NEW_PASSWORD)))
        .unwrap();

    service.delete(&saved.id).unwrap();

    let list = service.list().unwrap();
    assert_eq!(list.connections, vec![other]);
    assert_eq!(fixture.store.secrets().len(), 1);
    assert_eq!(
        service.delete(&saved.id).unwrap_err().code,
        "CONNECTION_NOT_FOUND"
    );
}

#[test]
fn a_connection_with_secrets_in_a_locked_vault_is_not_deleted() {
    let fixture = Fixture::with_vault();
    fixture
        .credentials
        .create_vault(&Secret::new("correct horse"))
        .unwrap();
    let saved = fixture
        .service()
        .create(&draft(settings("Orders"), set_password(PASSWORD)))
        .unwrap();

    // The next run: the vault is locked until the user unlocks it.
    let next_run = Credentials::vault_only(fixture.dir.path().join(VAULT_FILE_NAME));
    let service = Service {
        storage: &fixture.storage,
        credentials: &next_run,
        keys: &fixture.keys,
    };
    assert_eq!(
        service.delete(&saved.id).unwrap_err().code,
        "SECRETS_VAULT_LOCKED"
    );
    assert_eq!(service.list().unwrap().connections.len(), 1);

    next_run
        .unlock_vault(&Secret::new("correct horse"))
        .unwrap();
    service.delete(&saved.id).unwrap();
    assert!(service.list().unwrap().connections.is_empty());
}

// --- Groups ---

#[test]
fn groups_are_created_renamed_and_deleted() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let staging = service.create_group(" Staging ").unwrap();
    assert_eq!(staging.name, "Staging");
    assert_eq!(
        service.create_group("staging").unwrap_err().code,
        "GROUP_NAME_TAKEN"
    );
    assert_eq!(
        service.create_group("  ").unwrap_err().code,
        "CONNECTION_INVALID"
    );

    let mut grouped = settings("Orders");
    grouped.group_id = Some(staging.id.clone());
    let saved = service
        .create(&draft(grouped, PasswordChange::Keep))
        .unwrap();
    let renamed = service.rename_group(&staging.id, "Test").unwrap();
    assert_eq!(service.list().unwrap().groups, vec![renamed]);

    service.delete_group(&staging.id).unwrap();
    let list = service.list().unwrap();
    assert!(list.groups.is_empty());
    assert_eq!(list.connections[0].id, saved.id);
    assert_eq!(list.connections[0].settings.group_id, None);
    assert_eq!(
        service.delete_group(&staging.id).unwrap_err().code,
        "GROUP_NOT_FOUND"
    );
}

#[test]
fn a_damaged_row_is_reported_not_guessed() {
    let fixture = Fixture::new();
    let saved = fixture
        .service()
        .create(&draft(settings("Orders"), PasswordChange::Keep))
        .unwrap();
    let mut fields = fixture
        .storage
        .connection(&saved.id)
        .unwrap()
        .unwrap()
        .fields;
    fields.engine = "postgres".to_owned();
    fixture
        .storage
        .update_connection(&saved.id, &fields)
        .unwrap();

    assert_eq!(
        fixture.service().list().unwrap_err().code,
        "CONNECTION_DAMAGED"
    );
}

// --- Test connection ---

#[test]
fn a_test_uses_the_dialog_settings_and_the_chosen_secrets() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let saved = service
        .create(&ConnectionDraft {
            settings: with_client_key(settings("Orders")),
            password: set_password(PASSWORD),
            client_key: KeyFileChange::Set {
                token: fixture.key_token(),
            },
            ssh_password: PasswordChange::Keep,
            ssh_key: KeyFileChange::Keep,
            ssh_passphrase: PasswordChange::Keep,
        })
        .unwrap();
    let mut edited = with_client_key(settings("Orders"));
    edited.host = "  db2.example.test ".to_owned();
    edited.port = 3307;
    edited.database = Some("shop".to_owned());
    edited.tls_mode = TlsModeSetting::VerifyCa;
    edited.tls_ca_file = Some("/home/me/ca.pem".to_owned());

    // Kept secrets come from the store.
    let ConnectInput {
        config, secrets, ..
    } = service
        .test_input(
            &ConnectionDraft {
                settings: edited.clone(),
                password: PasswordChange::Keep,
                client_key: KeyFileChange::Keep,
                ssh_password: PasswordChange::Keep,
                ssh_key: KeyFileChange::Keep,
                ssh_passphrase: PasswordChange::Keep,
            },
            Some(&saved.id),
        )
        .unwrap();
    assert_eq!(config.dial.host, "db2.example.test");
    assert_eq!(config.server_host, "db2.example.test");
    assert_eq!(config.dial.port, 3307);
    assert_eq!(config.user, "app");
    assert_eq!(config.database.as_deref(), Some("shop"));
    assert_eq!(config.tls.mode, TlsMode::VerifyCa);
    assert_eq!(config.tls.ca_file, Some(PathBuf::from("/home/me/ca.pem")));
    assert_eq!(
        config.tls.client_cert_file,
        Some(PathBuf::from("/home/me/client.pem"))
    );
    assert_eq!(config.connect_timeout, Duration::from_secs(15));
    assert_eq!(secrets.password.unwrap().expose(), PASSWORD);
    assert_eq!(secrets.client_key_pem.unwrap().expose(), CLIENT_KEY);

    // Typed and cleared secrets, and nothing kept for a connection that is not saved yet.
    let ConnectInput { secrets, .. } = service
        .test_input(
            &ConnectionDraft {
                settings: edited.clone(),
                password: set_password(NEW_PASSWORD),
                client_key: KeyFileChange::Clear,
                ssh_password: PasswordChange::Keep,
                ssh_key: KeyFileChange::Keep,
                ssh_passphrase: PasswordChange::Keep,
            },
            Some(&saved.id),
        )
        .unwrap();
    assert_eq!(secrets.password.unwrap().expose(), NEW_PASSWORD);
    assert!(secrets.client_key_pem.is_none());
    let ConnectInput { secrets, .. } = service
        .test_input(&draft(edited, PasswordChange::Keep), None)
        .unwrap();
    assert!(secrets.password.is_none() && secrets.client_key_pem.is_none());

    // A test changes nothing that is stored.
    assert_eq!(
        fixture
            .store
            .secret(&secret_ids(&fixture, &saved.id).0.unwrap())
            .as_deref(),
        Some(PASSWORD)
    );
}

#[test]
fn every_tls_mode_reaches_the_driver() {
    let fixture = Fixture::new();
    for (setting, mode) in [
        (TlsModeSetting::Disabled, TlsMode::Disabled),
        (TlsModeSetting::Preferred, TlsMode::Preferred),
        (TlsModeSetting::Required, TlsMode::Required),
        (TlsModeSetting::VerifyCa, TlsMode::VerifyCa),
        (TlsModeSetting::VerifyIdentity, TlsMode::VerifyIdentity),
    ] {
        let mut chosen = settings("Orders");
        chosen.tls_mode = setting;
        let saved = fixture
            .service()
            .create(&draft(chosen.clone(), PasswordChange::Keep))
            .unwrap();
        assert_eq!(saved.settings.tls_mode, setting, "saved and read back");
        let ConnectInput { config, .. } = fixture
            .service()
            .test_input(&draft(chosen, PasswordChange::Keep), None)
            .unwrap();
        assert_eq!(config.tls.mode, mode);
    }
}

#[test]
fn driver_errors_keep_their_code_and_the_server_code() {
    let refused = db_error(&DbError::Authentication(ServerError {
        code: "1045".to_owned(),
        sql_state: Some("28000".to_owned()),
        message: "Access denied for user 'app'@'10.0.0.5' (using password: YES)".to_owned(),
        position: None,
    }));
    assert_eq!(refused.code, "DB_AUTHENTICATION_FAILED");
    assert_eq!(refused.server_code.as_deref(), Some("1045"));
    assert!(refused.message.contains("Access denied"));

    let unreachable = db_error(&DbError::Unreachable {
        message: "connection refused".to_owned(),
    });
    assert_eq!(unreachable.code, "DB_UNREACHABLE");
    assert_eq!(unreachable.server_code, None);
}

// --- The IPC shapes ---

#[test]
fn the_webview_gets_settings_and_flags_never_secret_ids() {
    let fixture = Fixture::new();
    let saved: SavedConnection = fixture
        .service()
        .create(&draft(settings("Orders"), set_password(PASSWORD)))
        .unwrap();
    let json = serde_json::to_value(&saved).unwrap();
    let (password_id, _) = secret_ids(&fixture, &saved.id);

    assert_eq!(json["hasPassword"], true);
    assert_eq!(json["hasClientKey"], false);
    assert_eq!(json["settings"]["tlsMode"], "preferred");
    assert_eq!(json["settings"]["tlsCaFile"], serde_json::Value::Null);
    let text = json.to_string();
    assert!(!text.contains(&password_id.unwrap()));
    assert!(!text.contains(PASSWORD));
}

#[test]
fn a_draft_from_the_webview_is_read() {
    let parsed: ConnectionDraft = serde_json::from_value(serde_json::json!({
        "settings": {
            "name": "Orders",
            "groupId": null,
            "color": "purple",
            "production": true,
            "host": "db.example.test",
            "port": 3306,
            "user": "app",
            "database": null,
            "tlsMode": "verifyIdentity",
            "tlsCaFile": null,
            "tlsClientCertFile": "/home/me/client.pem",
            "ssh": { "host": "bastion.example.test", "port": 2222, "user": "ops", "auth": "privateKey" }
        },
        "password": { "kind": "set", "value": PASSWORD },
        "clientKey": { "kind": "set", "token": "0123456789abcdef0123456789abcdef" },
        "sshPassword": { "kind": "keep" },
        "sshKey": { "kind": "set", "token": "fedcba9876543210fedcba9876543210" },
        "sshPassphrase": { "kind": "set", "value": SSH_PASSPHRASE }
    }))
    .unwrap();
    assert_eq!(parsed.settings.color, Some(ConnectionColor::Purple));
    assert_eq!(parsed.settings.tls_mode, TlsModeSetting::VerifyIdentity);
    assert_eq!(
        parsed.settings.ssh,
        Some(SshSettings {
            host: "bastion.example.test".to_owned(),
            port: 2222,
            user: "ops".to_owned(),
            auth: SshAuthSetting::PrivateKey,
        })
    );
    assert!(
        matches!(&parsed.ssh_key, KeyFileChange::Set { token } if token == "fedcba9876543210fedcba9876543210")
    );
    assert!(!format!("{parsed:?}").contains(SSH_PASSPHRASE));
    assert!(
        matches!(&parsed.password, PasswordChange::Set { value } if value.secret().expose() == PASSWORD)
    );
    assert!(!format!("{parsed:?}").contains(PASSWORD));
    for kind in ["keep", "clear"] {
        let change: PasswordChange =
            serde_json::from_value(serde_json::json!({ "kind": kind })).unwrap();
        assert!(!matches!(change, PasswordChange::Set { .. }));
    }
}

// --- SSH tunnels ---

fn tunnel(auth: SshAuthSetting) -> SshSettings {
    SshSettings {
        host: "bastion.example.test".to_owned(),
        port: 2222,
        user: "ops".to_owned(),
        auth,
    }
}

fn with_tunnel(auth: SshAuthSetting) -> ConnectionSettings {
    ConnectionSettings {
        ssh: Some(tunnel(auth)),
        ..settings("Through a tunnel")
    }
}

/// A draft that changes only the SSH secrets.
fn ssh_draft(
    settings: ConnectionSettings,
    ssh_password: PasswordChange,
    ssh_key: KeyFileChange,
    ssh_passphrase: PasswordChange,
) -> ConnectionDraft {
    ConnectionDraft {
        settings,
        password: PasswordChange::Keep,
        client_key: KeyFileChange::Keep,
        ssh_password,
        ssh_key,
        ssh_passphrase,
    }
}

impl Fixture {
    fn ssh_key_token(&self) -> String {
        self.keys.insert(Secret::new(SSH_KEY)).unwrap()
    }

    fn ssh_ids(&self, id: &str) -> [Option<String>; 3] {
        let record = self.storage.connection(id).unwrap().unwrap();
        match record.fields.ssh {
            Some(ssh) => [ssh.password_secret, ssh.key_secret, ssh.passphrase_secret],
            None => [None, None, None],
        }
    }

    fn with_key(&self) -> ConnectionDraft {
        ssh_draft(
            with_tunnel(SshAuthSetting::PrivateKey),
            PasswordChange::Keep,
            KeyFileChange::Set {
                token: self.ssh_key_token(),
            },
            set_password(SSH_PASSPHRASE),
        )
    }
}

#[test]
fn ssh_secrets_never_appear_in_the_app_database() {
    let fixture = Fixture::new();
    let service = fixture.service();

    let with_password = service
        .create(&ssh_draft(
            with_tunnel(SshAuthSetting::Password),
            set_password(SSH_PASSWORD),
            KeyFileChange::Keep,
            PasswordChange::Keep,
        ))
        .unwrap();
    let with_key = service.create(&fixture.with_key()).unwrap();
    let copy = service
        .clone_connection(&with_key.id, "Through a tunnel (copy)")
        .unwrap();
    service
        .test_input(
            &ssh_draft(
                with_tunnel(SshAuthSetting::PrivateKey),
                PasswordChange::Keep,
                KeyFileChange::Keep,
                PasswordChange::Keep,
            ),
            Some(&with_key.id),
        )
        .unwrap();

    let [password_id, None, None] = fixture.ssh_ids(&with_password.id) else {
        panic!("a password login keeps only the password");
    };
    assert_eq!(
        fixture.store.secret(&password_id.unwrap()).as_deref(),
        Some(SSH_PASSWORD)
    );
    for id in [&with_key.id, &copy.id] {
        let [None, Some(key_id), Some(passphrase_id)] = fixture.ssh_ids(id) else {
            panic!("a key login keeps the key and its passphrase");
        };
        assert_eq!(fixture.store.secret(&key_id).as_deref(), Some(SSH_KEY));
        assert_eq!(
            fixture.store.secret(&passphrase_id).as_deref(),
            Some(SSH_PASSPHRASE)
        );
    }
    // The copy has its own secrets.
    assert_ne!(fixture.ssh_ids(&with_key.id), fixture.ssh_ids(&copy.id));

    let path = fixture.database_path();
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.windows(8).any(|window| window == b"bastion."));
    for secret in [SSH_PASSWORD, SSH_PASSPHRASE, SSH_KEY] {
        assert_not_in(&bytes, secret, &path);
    }
}

#[test]
fn a_tunnel_needs_the_secret_its_login_uses() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let keep = || {
        (
            PasswordChange::Keep,
            KeyFileChange::Keep,
            PasswordChange::Keep,
        )
    };

    let (_, key, passphrase) = keep();
    let error = service
        .create(&ssh_draft(
            with_tunnel(SshAuthSetting::Password),
            PasswordChange::Keep,
            key,
            passphrase,
        ))
        .unwrap_err();
    assert_eq!(
        (error.code, error.detail.as_deref()),
        ("CONNECTION_INVALID", Some("sshPassword"))
    );
    // A passphrase without its key is not enough.
    let error = service
        .create(&ssh_draft(
            with_tunnel(SshAuthSetting::PrivateKey),
            PasswordChange::Keep,
            KeyFileChange::Keep,
            set_password(SSH_PASSPHRASE),
        ))
        .unwrap_err();
    assert_eq!(error.detail.as_deref(), Some("sshKey"));
    // An encrypted key may be saved without its passphrase: the test asks for it.
    let saved = service
        .create(&ssh_draft(
            with_tunnel(SshAuthSetting::PrivateKey),
            PasswordChange::Keep,
            KeyFileChange::Set {
                token: fixture.ssh_key_token(),
            },
            PasswordChange::Keep,
        ))
        .unwrap();
    assert!(saved.has_ssh_key && !saved.has_ssh_passphrase && !saved.has_ssh_password);

    // An edit that clears the only login secret is refused, and changes nothing.
    let error = service
        .update(
            &saved.id,
            &ssh_draft(
                with_tunnel(SshAuthSetting::PrivateKey),
                PasswordChange::Keep,
                KeyFileChange::Clear,
                PasswordChange::Keep,
            ),
        )
        .unwrap_err();
    assert_eq!(error.detail.as_deref(), Some("sshKey"));
    assert!(fixture.ssh_ids(&saved.id)[1].is_some());
    assert_eq!(fixture.store.secrets().len(), 1);
    assert_eq!(fixture.storage.connections().unwrap().len(), 1);
}

#[test]
fn a_secret_that_the_tunnel_does_not_use_is_refused() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let cases = [
        (
            "no tunnel",
            ssh_draft(
                settings("Direct"),
                set_password(SSH_PASSWORD),
                KeyFileChange::Keep,
                PasswordChange::Keep,
            ),
            "sshPassword",
        ),
        (
            "a key for a password login",
            ssh_draft(
                with_tunnel(SshAuthSetting::Password),
                set_password(SSH_PASSWORD),
                KeyFileChange::Set {
                    token: fixture.ssh_key_token(),
                },
                PasswordChange::Keep,
            ),
            "sshKey",
        ),
        (
            "a passphrase for a password login",
            ssh_draft(
                with_tunnel(SshAuthSetting::Password),
                set_password(SSH_PASSWORD),
                KeyFileChange::Keep,
                set_password(SSH_PASSPHRASE),
            ),
            "sshPassphrase",
        ),
        (
            "a password for a key login",
            ssh_draft(
                with_tunnel(SshAuthSetting::PrivateKey),
                set_password(SSH_PASSWORD),
                KeyFileChange::Set {
                    token: fixture.ssh_key_token(),
                },
                PasswordChange::Keep,
            ),
            "sshPassword",
        ),
    ];
    for (case, draft, field) in cases {
        let error = service.create(&draft).unwrap_err();
        assert_eq!(error.code, "CONNECTION_INVALID", "{case}");
        assert_eq!(error.detail.as_deref(), Some(field), "{case}");
        let error = service.test_input(&draft, None).err().unwrap();
        assert_eq!(error.detail.as_deref(), Some(field), "{case}: a test");
    }
    assert!(fixture.store.secrets().is_empty());
    assert!(fixture.storage.connections().unwrap().is_empty());
}

#[test]
fn changing_the_login_or_removing_the_tunnel_removes_the_secrets_it_no_longer_uses() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let saved = service
        .create(&ConnectionDraft {
            password: set_password(PASSWORD),
            ..ssh_draft(
                with_tunnel(SshAuthSetting::Password),
                set_password(SSH_PASSWORD),
                KeyFileChange::Keep,
                PasswordChange::Keep,
            )
        })
        .unwrap();
    let [Some(old_password_id), None, None] = fixture.ssh_ids(&saved.id) else {
        panic!("the SSH password is stored");
    };

    // From a password to a key: the password goes, the key and passphrase come.
    let changed = service.update(&saved.id, &fixture.with_key()).unwrap();
    assert!(!changed.has_ssh_password && changed.has_ssh_key && changed.has_ssh_passphrase);
    assert_eq!(fixture.store.secret(&old_password_id), None);
    let [None, Some(key_id), Some(passphrase_id)] = fixture.ssh_ids(&saved.id) else {
        panic!("the key and passphrase are stored");
    };

    // Keeping both, then a new key: the key is replaced under its ID.
    let token = fixture.keys.insert(Secret::new(CLIENT_KEY)).unwrap();
    service
        .update(
            &saved.id,
            &ssh_draft(
                with_tunnel(SshAuthSetting::PrivateKey),
                PasswordChange::Keep,
                KeyFileChange::Set { token },
                PasswordChange::Keep,
            ),
        )
        .unwrap();
    assert_eq!(
        fixture.ssh_ids(&saved.id),
        [None, Some(key_id.clone()), Some(passphrase_id.clone())]
    );
    assert_eq!(fixture.store.secret(&key_id).as_deref(), Some(CLIENT_KEY));

    // Clearing the passphrase only.
    service
        .update(
            &saved.id,
            &ssh_draft(
                with_tunnel(SshAuthSetting::PrivateKey),
                PasswordChange::Keep,
                KeyFileChange::Keep,
                PasswordChange::Clear,
            ),
        )
        .unwrap();
    assert_eq!(fixture.store.secret(&passphrase_id), None);

    // No tunnel: every SSH secret goes, the database password stays.
    let direct = service
        .update(&saved.id, &draft(settings("Direct"), PasswordChange::Keep))
        .unwrap();
    assert_eq!(direct.settings.ssh, None);
    assert!(direct.has_password && !direct.has_ssh_key && !direct.has_ssh_passphrase);
    assert_eq!(fixture.store.secret(&key_id), None);
    assert_eq!(fixture.store.secrets().len(), 1);
    let record = fixture.storage.connection(&saved.id).unwrap().unwrap();
    assert_eq!(record.fields.ssh, None);
}

#[test]
fn deleting_a_connection_removes_its_ssh_secrets() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let saved = service.create(&fixture.with_key()).unwrap();
    assert_eq!(fixture.store.secrets().len(), 2);
    service.delete(&saved.id).unwrap();
    assert!(fixture.store.secrets().is_empty());
}

#[test]
fn an_expired_ssh_key_changes_nothing_and_a_saved_one_is_no_longer_pending() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let error = service
        .create(&ssh_draft(
            with_tunnel(SshAuthSetting::PrivateKey),
            PasswordChange::Keep,
            KeyFileChange::Set {
                token: "0123456789abcdef0123456789abcdef".to_owned(),
            },
            set_password(SSH_PASSPHRASE),
        ))
        .unwrap_err();
    assert_eq!(error.code, "SSH_KEY_FILE_EXPIRED");
    assert!(fixture.store.secrets().is_empty());

    let token = fixture.ssh_key_token();
    service
        .create(&ssh_draft(
            with_tunnel(SshAuthSetting::PrivateKey),
            PasswordChange::Keep,
            KeyFileChange::Set {
                token: token.clone(),
            },
            PasswordChange::Keep,
        ))
        .unwrap();
    assert!(fixture.keys.get(&token).is_none());
}

#[test]
fn ssh_settings_are_checked_before_anything_is_written() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let cases: Vec<(&str, SshChange)> = vec![
        ("sshHost", Box::new(|ssh| ssh.host = "  ".to_owned())),
        ("sshHost", Box::new(|ssh| ssh.host = "x".repeat(256))),
        (
            "sshHost",
            Box::new(|ssh| ssh.host = "bastion example".to_owned()),
        ),
        (
            "sshHost",
            Box::new(|ssh| ssh.host = "*.example.test".to_owned()),
        ),
        ("sshHost", Box::new(|ssh| ssh.host = "[::1]".to_owned())),
        ("sshHost", Box::new(|ssh| ssh.host = "@cert".to_owned())),
        ("sshPort", Box::new(|ssh| ssh.port = 0)),
        ("sshUser", Box::new(|ssh| ssh.user = String::new())),
        ("sshUser", Box::new(|ssh| ssh.user = "o\nps".to_owned())),
        ("sshUser", Box::new(|ssh| ssh.user = "u".repeat(256))),
    ];
    for (field, change) in cases {
        let mut tunnel = tunnel(SshAuthSetting::Password);
        change(&mut tunnel);
        let draft = ssh_draft(
            ConnectionSettings {
                ssh: Some(tunnel.clone()),
                ..settings("Checked")
            },
            set_password(SSH_PASSWORD),
            KeyFileChange::Keep,
            PasswordChange::Keep,
        );
        let error = service.create(&draft).unwrap_err();
        assert_eq!(error.code, "CONNECTION_INVALID", "{tunnel:?}");
        assert_eq!(error.detail.as_deref(), Some(field), "{tunnel:?}");
    }
    assert!(fixture.store.secrets().is_empty());

    // A host is trimmed; an IPv6 address without brackets is a host.
    for (host, kept) in [
        (" bastion.example.test ", "bastion.example.test"),
        ("2001:db8::7", "2001:db8::7"),
    ] {
        let saved = service
            .create(&ssh_draft(
                ConnectionSettings {
                    ssh: Some(SshSettings {
                        host: host.to_owned(),
                        ..tunnel(SshAuthSetting::Password)
                    }),
                    ..settings("Checked")
                },
                set_password(SSH_PASSWORD),
                KeyFileChange::Keep,
                PasswordChange::Keep,
            ))
            .unwrap();
        assert_eq!(saved.settings.ssh.unwrap().host, kept);
    }
}

#[test]
fn a_test_through_a_tunnel_gets_its_settings_and_secrets() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let saved = service.create(&fixture.with_key()).unwrap();

    let ConnectInput {
        config,
        secrets,
        tunnel,
    } = service
        .test_input(
            &ssh_draft(
                with_tunnel(SshAuthSetting::PrivateKey),
                PasswordChange::Keep,
                KeyFileChange::Keep,
                PasswordChange::Keep,
            ),
            Some(&saved.id),
        )
        .unwrap();
    let tunnel = tunnel.expect("the settings have a tunnel");
    assert_eq!(tunnel.config.server.host, "bastion.example.test");
    assert_eq!(tunnel.config.server.port, 2222);
    assert_eq!(tunnel.config.user, "ops");
    assert_eq!(tunnel.config.auth, noila_ssh::AuthMethod::PrivateKey);
    assert_eq!(tunnel.config.connect_timeout, Duration::from_secs(15));
    assert_eq!(tunnel.secrets.private_key.unwrap().expose(), SSH_KEY);
    assert_eq!(tunnel.secrets.passphrase.unwrap().expose(), SSH_PASSPHRASE);
    assert!(tunnel.secrets.password.is_none());
    // The tunnel leads to the database server as the settings name it, which TLS checks too.
    assert_eq!(
        (tunnel.target.host.as_str(), tunnel.target.port),
        ("db.example.test", 3306)
    );
    assert_eq!(config.server_host, "db.example.test");
    assert!(secrets.password.is_none());

    // A typed passphrase is used instead of the stored one, and a direct test has no tunnel.
    let ConnectInput { tunnel, .. } = service
        .test_input(
            &ssh_draft(
                with_tunnel(SshAuthSetting::PrivateKey),
                PasswordChange::Keep,
                KeyFileChange::Keep,
                set_password(NEW_PASSWORD),
            ),
            Some(&saved.id),
        )
        .unwrap();
    assert_eq!(
        tunnel.unwrap().secrets.passphrase.unwrap().expose(),
        NEW_PASSWORD
    );
    let ConnectInput { tunnel, .. } = service
        .test_input(
            &draft(settings("Direct"), PasswordChange::Keep),
            Some(&saved.id),
        )
        .unwrap();
    assert!(tunnel.is_none());
}

#[test]
fn the_webview_gets_the_tunnel_and_which_ssh_secrets_are_stored() {
    let fixture = Fixture::new();
    let saved = fixture.service().create(&fixture.with_key()).unwrap();
    let json = serde_json::to_value(&saved).unwrap();
    assert_eq!(
        json["settings"]["ssh"],
        serde_json::json!({
            "host": "bastion.example.test",
            "port": 2222,
            "user": "ops",
            "auth": "privateKey",
        })
    );
    assert_eq!(json["hasSshPassword"], false);
    assert_eq!(json["hasSshKey"], true);
    assert_eq!(json["hasSshPassphrase"], true);
    let text = json.to_string();
    for id in fixture.ssh_ids(&saved.id).into_iter().flatten() {
        assert!(!text.contains(&id));
    }
    let listed = serde_json::to_string(&fixture.service().list().unwrap()).unwrap();
    assert!(listed.contains("bastion.example.test"));
    assert!(!listed.contains(SSH_PASSPHRASE) && !listed.contains("NOILA TEST SSH KEY"));
}
