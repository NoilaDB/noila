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
    ClientKeyChange, ConnectionColor, ConnectionDraft, ConnectionSettings, PasswordChange,
    SavedConnection, Service, TlsModeSetting, db_error,
};
use crate::credentials::{Credentials, Password, VAULT_FILE_NAME};
use crate::files::PendingKeys;
use crate::test_support::MemoryStore;

/// A change that makes a value invalid.
type Change = Box<dyn Fn(&mut ConnectionSettings)>;

/// Test values only. Unusual enough that a match in the database file cannot be a coincidence.
const PASSWORD: &str = "N0ila-test-pass-7f3a9c-shahar";
const NEW_PASSWORD: &str = "N0ila-test-pass-2b8e41-daryo";
const CLIENT_KEY: &str = "-----BEGIN NOILA TEST KEY-----\nbm9pbGEtdGVzdC1jbGllbnQta2V5LWRhdGEtMDEyMzQ1Njc4OWFiY2RlZg\nbm9pbGEtdGVzdC1jbGllbnQta2V5LWRhdGEtZmVkY2JhOTg3NjU0MzIxMA\n-----END NOILA TEST KEY-----\n";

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
    }
}

fn draft(settings: ConnectionSettings, password: PasswordChange) -> ConnectionDraft {
    ConnectionDraft {
        settings,
        password,
        client_key: ClientKeyChange::Keep,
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
            client_key: ClientKeyChange::Set {
                token: fixture.key_token(),
            },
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
                client_key: ClientKeyChange::Keep,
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
            client_key: ClientKeyChange::Set {
                token: fixture.key_token(),
            },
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
            client_key: ClientKeyChange::Set {
                token: "0123456789abcdef0123456789abcdef".to_owned(),
            },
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
            client_key: ClientKeyChange::Set {
                token: token.clone(),
            },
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
            client_key: ClientKeyChange::Set {
                token: fixture.key_token(),
            },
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
            client_key: ClientKeyChange::Set {
                token: fixture.key_token(),
            },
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
                client_key: ClientKeyChange::Set { token: other_key },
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
                client_key: ClientKeyChange::Clear,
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
            client_key: ClientKeyChange::Set {
                token: fixture.key_token(),
            },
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
            client_key: ClientKeyChange::Set {
                token: fixture.key_token(),
            },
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
            client_key: ClientKeyChange::Set {
                token: fixture.key_token(),
            },
        })
        .unwrap();
    let mut edited = with_client_key(settings("Orders"));
    edited.host = "  db2.example.test ".to_owned();
    edited.port = 3307;
    edited.database = Some("shop".to_owned());
    edited.tls_mode = TlsModeSetting::VerifyCa;
    edited.tls_ca_file = Some("/home/me/ca.pem".to_owned());

    // Kept secrets come from the store.
    let (config, secrets) = service
        .test_input(
            &ConnectionDraft {
                settings: edited.clone(),
                password: PasswordChange::Keep,
                client_key: ClientKeyChange::Keep,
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
    let (_, secrets) = service
        .test_input(
            &ConnectionDraft {
                settings: edited.clone(),
                password: set_password(NEW_PASSWORD),
                client_key: ClientKeyChange::Clear,
            },
            Some(&saved.id),
        )
        .unwrap();
    assert_eq!(secrets.password.unwrap().expose(), NEW_PASSWORD);
    assert!(secrets.client_key_pem.is_none());
    let (_, secrets) = service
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
        let (config, _) = fixture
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
            "tlsClientCertFile": "/home/me/client.pem"
        },
        "password": { "kind": "set", "value": PASSWORD },
        "clientKey": { "kind": "set", "token": "0123456789abcdef0123456789abcdef" }
    }))
    .unwrap();
    assert_eq!(parsed.settings.color, Some(ConnectionColor::Purple));
    assert_eq!(parsed.settings.tls_mode, TlsModeSetting::VerifyIdentity);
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
