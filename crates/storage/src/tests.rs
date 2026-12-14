//! Tests of opening, migrating and the settings table (T1.4). The connection tables have their own tests in
//! `connections/tests.rs` (T2.5).
//!
//! A database "at version n" is built by applying the committed migrations 1 to n and adding the sample
//! rows each of those versions can hold. Migrations are never edited (see `migrations.rs`) and the
//! snapshot test pins the schema after every version, so this reproduces the file that a build at version
//! n wrote.

use std::path::{Path, PathBuf};
use std::sync::Barrier;
use std::time::Duration;

use rusqlite::{Connection, TransactionBehavior, params};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::migrations::{MIGRATIONS, Migration, migrate};
use crate::{
    APPLICATION_ID, ConnectionFields, ConnectionRecord, DATABASE_FILE_NAME, Error, GroupRecord,
    SCHEMA_VERSION, SshFields, Storage,
};

/// The schema after each version: index 0 holds version 1. Never edit a committed snapshot.
const SCHEMA_SNAPSHOTS: &[&str] = &[
    include_str!("../schema/v0001.sql"),
    include_str!("../schema/v0002.sql"),
    include_str!("../schema/v0003.sql"),
];

fn temp_db() -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join(DATABASE_FILE_NAME);
    (dir, path)
}

/// Every table, index, view and trigger, as SQLite stores its definition, in a stable order.
fn dump_schema(connection: &Connection) -> String {
    let mut statement = connection
        .prepare(
            "SELECT sql FROM sqlite_schema
             WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%'
             ORDER BY type, name",
        )
        .unwrap();
    let definitions = statement
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap();
    definitions
        .map(|definition| format!("{};\n", definition.unwrap()))
        .collect()
}

fn dump_schema_at(path: &Path) -> String {
    dump_schema(&Connection::open(path).unwrap())
}

/// Sample rows that a database at `version` can hold, added right after migration `version`.
fn seed(connection: &Connection, version: u32) {
    match version {
        1 => {
            for (key, value) in [
                ("theme", r#""dark""#),
                ("grid.page_size", "200"),
                ("editor.sample_text", r#""Ўзбек тили — oʻzbek tili 🙂""#),
                ("ai.panel", r#"{"open":true,"width":320}"#),
            ] {
                connection
                    .execute(
                        "INSERT INTO settings (key, value) VALUES (?1, ?2)",
                        params![key, value],
                    )
                    .unwrap();
            }
        }
        2 => {
            connection
                .execute(
                    "INSERT INTO connection_groups (id, name) VALUES ('0123456789abcdef0123456789abcdef', 'Staging')",
                    [],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO connections (id, group_id, name, color, production, engine, host, port, user_name,
                         database_name, tls_mode, tls_ca_file, tls_client_cert_file, password_secret,
                         client_key_secret)
                     VALUES ('fedcba9876543210fedcba9876543210', '0123456789abcdef0123456789abcdef',
                         'Buxoro — склад 🙂', 'teal', 1, 'mysql', 'db.example.test', 3307, 'app', 'shop',
                         'verify_identity', '/etc/ssl/ca.pem', NULL, 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa', NULL)",
                    [],
                )
                .unwrap();
        }
        3 => {
            connection
                .execute(
                    "INSERT INTO connections (id, group_id, name, color, production, engine, host, port, user_name,
                         database_name, tls_mode, tls_ca_file, tls_client_cert_file, password_secret,
                         client_key_secret, ssh_host, ssh_port, ssh_user_name, ssh_auth, ssh_password_secret,
                         ssh_key_secret, ssh_passphrase_secret)
                     VALUES ('0011223344556677889900aabbccddee', NULL, 'Tunnel — Samarqand 🙂', NULL, 0, 'mysql',
                         '10.0.0.5', 3306, 'report', NULL, 'required', NULL, NULL, NULL, NULL,
                         'bastion.example.test', 2222, 'ops', 'private_key', NULL,
                         'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb', 'cccccccccccccccccccccccccccccccc')",
                    [],
                )
                .unwrap();
        }
        _ => panic!("no sample rows for version {version}: add them with the migration"),
    }
}

/// Checks that the sample rows of every version up to `version` survived the upgrade to the latest schema.
fn check_seeded(storage: &Storage, version: u32) {
    if version >= 1 {
        assert_eq!(
            storage.setting::<String>("theme").unwrap().as_deref(),
            Some("dark")
        );
        assert_eq!(storage.setting::<u32>("grid.page_size").unwrap(), Some(200));
        assert_eq!(
            storage
                .setting::<String>("editor.sample_text")
                .unwrap()
                .as_deref(),
            Some("Ўзбек тили — oʻzbek tili 🙂")
        );
        assert_eq!(
            storage.setting::<Value>("ai.panel").unwrap(),
            Some(json!({ "open": true, "width": 320 }))
        );
    }
    if version >= 2 {
        assert_eq!(
            storage.groups().unwrap(),
            vec![GroupRecord {
                id: "0123456789abcdef0123456789abcdef".to_owned(),
                name: "Staging".to_owned(),
            }]
        );
        let mut expected = vec![ConnectionRecord {
            id: "fedcba9876543210fedcba9876543210".to_owned(),
            fields: ConnectionFields {
                group_id: Some("0123456789abcdef0123456789abcdef".to_owned()),
                name: "Buxoro — склад 🙂".to_owned(),
                color: Some("teal".to_owned()),
                production: true,
                engine: "mysql".to_owned(),
                host: "db.example.test".to_owned(),
                port: 3307,
                user: "app".to_owned(),
                database: Some("shop".to_owned()),
                tls_mode: "verify_identity".to_owned(),
                tls_ca_file: Some("/etc/ssl/ca.pem".to_owned()),
                tls_client_cert_file: None,
                password_secret: Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned()),
                client_key_secret: None,
                ssh: None,
            },
        }];
        if version >= 3 {
            expected.push(ConnectionRecord {
                id: "0011223344556677889900aabbccddee".to_owned(),
                fields: ConnectionFields {
                    group_id: None,
                    name: "Tunnel — Samarqand 🙂".to_owned(),
                    color: None,
                    production: false,
                    engine: "mysql".to_owned(),
                    host: "10.0.0.5".to_owned(),
                    port: 3306,
                    user: "report".to_owned(),
                    database: None,
                    tls_mode: "required".to_owned(),
                    tls_ca_file: None,
                    tls_client_cert_file: None,
                    password_secret: None,
                    client_key_secret: None,
                    ssh: Some(SshFields {
                        host: "bastion.example.test".to_owned(),
                        port: 2222,
                        user: "ops".to_owned(),
                        auth: "private_key".to_owned(),
                        password_secret: None,
                        key_secret: Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_owned()),
                        passphrase_secret: Some("cccccccccccccccccccccccccccccccc".to_owned()),
                    }),
                },
            });
        }
        assert_eq!(storage.connections().unwrap(), expected);
    }
}

/// Builds the file a build at `version` wrote: migrations 1 to `version`, each followed by its samples.
/// Version 0 is a new, empty file.
fn create_at_version(path: &Path, version: u32) {
    let mut connection = Connection::open(path).unwrap();
    for step in 1..=version {
        let applied = migrate(&mut connection, MIGRATIONS, step).unwrap();
        assert_eq!(applied, vec![step]);
        seed(&connection, step);
    }
}

fn header_field(path: &Path, offset: usize) -> [u8; 4] {
    let bytes = std::fs::read(path).unwrap();
    bytes[offset..offset + 4].try_into().unwrap()
}

// --- The migration list ---

#[test]
fn migration_versions_count_up_from_one_without_gaps() {
    for (index, migration) in MIGRATIONS.iter().enumerate() {
        assert_eq!(migration.version as usize, index + 1, "{}", migration.name);
    }
    assert_eq!(MIGRATIONS.last().map(|m| m.version), Some(SCHEMA_VERSION));
}

#[test]
fn every_version_has_a_schema_snapshot() {
    assert_eq!(SCHEMA_SNAPSHOTS.len(), SCHEMA_VERSION as usize);
}

#[test]
fn migrations_leave_transactions_to_the_runner() {
    for migration in MIGRATIONS {
        let sql = migration.sql.to_uppercase();
        for word in ["BEGIN", "COMMIT", "ROLLBACK", "END TRANSACTION"] {
            assert!(
                !sql.contains(word),
                "migration {} contains {word}",
                migration.version
            );
        }
    }
}

// --- AC: migration from an empty file and from each prior version ---

#[test]
fn schema_after_each_version_matches_its_snapshot() {
    for version in 1..=SCHEMA_VERSION {
        let (_dir, path) = temp_db();
        let mut connection = Connection::open(&path).unwrap();
        migrate(&mut connection, MIGRATIONS, version).unwrap();
        assert_eq!(
            dump_schema(&connection),
            SCHEMA_SNAPSHOTS[version as usize - 1],
            "schema after version {version}"
        );
    }
}

#[test]
fn creates_and_migrates_a_missing_file() {
    let (_dir, path) = temp_db();
    assert!(!path.exists());

    let storage = Storage::open(&path).unwrap();

    assert!(path.is_file());
    assert_eq!(storage.schema_version().unwrap(), SCHEMA_VERSION);
    assert_eq!(
        dump_schema_at(&path),
        SCHEMA_SNAPSHOTS[SCHEMA_VERSION as usize - 1]
    );
}

#[test]
fn migrates_an_empty_file() {
    let (_dir, path) = temp_db();
    std::fs::write(&path, b"").unwrap();

    let storage = Storage::open(&path).unwrap();

    assert_eq!(storage.schema_version().unwrap(), SCHEMA_VERSION);
    assert_eq!(
        dump_schema_at(&path),
        SCHEMA_SNAPSHOTS[SCHEMA_VERSION as usize - 1]
    );
}

#[test]
fn migrates_from_each_prior_version_and_keeps_the_data() {
    for version in 0..SCHEMA_VERSION {
        let (_dir, path) = temp_db();
        create_at_version(&path, version);

        let storage = Storage::open(&path).unwrap();

        assert_eq!(
            storage.schema_version().unwrap(),
            SCHEMA_VERSION,
            "from {version}"
        );
        assert_eq!(
            dump_schema_at(&path),
            SCHEMA_SNAPSHOTS[SCHEMA_VERSION as usize - 1],
            "schema after upgrading from version {version}"
        );
        check_seeded(&storage, version);
    }
}

#[test]
fn opens_the_current_version_without_changes() {
    let (_dir, path) = temp_db();
    create_at_version(&path, SCHEMA_VERSION);
    let before = std::fs::read(&path).unwrap();

    let storage = Storage::open(&path).unwrap();

    check_seeded(&storage, SCHEMA_VERSION);
    drop(storage);
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let mut connection = Connection::open(&path).unwrap();
    assert!(
        migrate(&mut connection, MIGRATIONS, SCHEMA_VERSION)
            .unwrap()
            .is_empty()
    );
}

/// The real list is short, so the runner is also tested on a test-only chain.
#[test]
fn runner_upgrades_a_longer_chain_from_each_prior_version() {
    const CHAIN: &[Migration] = &[
        Migration {
            version: 1,
            name: "a",
            sql: "CREATE TABLE a (id INTEGER PRIMARY KEY, label TEXT NOT NULL) STRICT;",
        },
        Migration {
            version: 2,
            name: "b",
            sql: "ALTER TABLE a ADD COLUMN note TEXT;
                  CREATE TABLE b (a_id INTEGER NOT NULL REFERENCES a (id)) STRICT;",
        },
        Migration {
            version: 3,
            name: "c",
            sql: "CREATE INDEX b_a_id ON b (a_id);
                  UPDATE a SET note = 'from ' || label;",
        },
    ];
    let latest = CHAIN.len() as u32;

    let mut reference = Connection::open_in_memory().unwrap();
    migrate(&mut reference, CHAIN, latest).unwrap();
    let expected_schema = dump_schema(&reference);

    for start in 0..latest {
        let (_dir, path) = temp_db();
        let mut connection = Connection::open(&path).unwrap();
        migrate(&mut connection, CHAIN, start).unwrap();
        if start >= 1 {
            connection
                .execute("INSERT INTO a (id, label) VALUES (1, 'one')", [])
                .unwrap();
        }
        drop(connection);

        let storage = Storage::open_with(&path, CHAIN, latest).unwrap();
        assert_eq!(storage.schema_version().unwrap(), latest, "from {start}");

        let connection = Connection::open(&path).unwrap();
        assert_eq!(dump_schema(&connection), expected_schema, "from {start}");
        if start >= 1 {
            let note: String = connection
                .query_row("SELECT note FROM a WHERE id = 1", [], |row| row.get(0))
                .unwrap();
            assert_eq!(note, "from one");
        }
    }
}

#[test]
fn a_failed_migration_leaves_the_previous_version() {
    const CHAIN: &[Migration] = &[
        Migration {
            version: 1,
            name: "good",
            sql: "CREATE TABLE good (id INTEGER PRIMARY KEY) STRICT;",
        },
        Migration {
            version: 2,
            name: "broken",
            sql: "CREATE TABLE half_done (id INTEGER) STRICT; CREATE TABLE broken (;",
        },
    ];
    let (_dir, path) = temp_db();

    let error = Storage::open_with(&path, CHAIN, 2).unwrap_err();

    assert!(matches!(
        error,
        Error::Migration {
            version: 2,
            name: "broken",
            ..
        }
    ));
    let connection = Connection::open(&path).unwrap();
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 1);
    let half_done: i64 = connection
        .query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name = 'half_done'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        half_done, 0,
        "the failed migration must leave nothing behind"
    );
}

// --- Files that must not be touched ---

#[test]
fn refuses_a_database_from_a_newer_version_without_changing_it() {
    let (_dir, path) = temp_db();
    create_at_version(&path, SCHEMA_VERSION);
    Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
        .unwrap();
    let before = std::fs::read(&path).unwrap();

    let error = Storage::open(&path).unwrap_err();

    assert!(
        matches!(error, Error::NewerSchema { found, supported } if found == SCHEMA_VERSION + 1 && supported == SCHEMA_VERSION),
        "{error:?}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn refuses_another_programs_sqlite_file_without_changing_it() {
    let (_dir, path) = temp_db();
    Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT);")
        .unwrap();
    let before = std::fs::read(&path).unwrap();

    let error = Storage::open(&path).unwrap_err();

    assert!(matches!(error, Error::NotNoilaDatabase { .. }), "{error:?}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn refuses_a_sqlite_file_with_another_application_id() {
    let (_dir, path) = temp_db();
    Connection::open(&path)
        .unwrap()
        .pragma_update(None, "application_id", 1234)
        .unwrap();
    let before = std::fs::read(&path).unwrap();

    let error = Storage::open(&path).unwrap_err();

    assert!(matches!(error, Error::NotNoilaDatabase { .. }), "{error:?}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn refuses_a_file_that_is_not_sqlite_without_changing_it() {
    let (_dir, path) = temp_db();
    let text = "These are notes, not a database.\n".repeat(200);
    std::fs::write(&path, &text).unwrap();

    let error = Storage::open(&path).unwrap_err();

    assert!(matches!(error, Error::NotNoilaDatabase { .. }), "{error:?}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

/// Another instance commits migration 1 while this one checks that the file is a Noila database or a new
/// file. Wherever the commit lands among the check's statements, the check must accept the file: it has to
/// read the application ID, the schema version and the schema from one snapshot, either all from the new
/// file or all from the migrated one. SQLite's trace callback stops the check as statement `commit_at`
/// starts; the other instance then commits, waiting for the check's read lock if it holds one, as a second
/// app instance would.
#[test]
fn the_identity_check_accepts_a_file_that_another_instance_migrates_meanwhile() {
    use std::sync::mpsc;

    use rusqlite::trace::{TraceEvent, TraceEventCodes};

    use crate::{BUSY_TIMEOUT, check_identity};

    let mut cases = 0;
    for commit_at in 1_usize.. {
        assert!(
            commit_at <= 20,
            "the check did not end within 20 statements"
        );
        let (_dir, path) = temp_db();
        let other = Connection::open(&path).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        other.execute_batch(MIGRATIONS[0].sql).unwrap();
        other.pragma_update(None, "user_version", 1).unwrap();
        other
            .pragma_update(None, "application_id", APPLICATION_ID)
            .unwrap();

        let (reached, reached_rx) = mpsc::channel::<String>();
        let (go_on, go_on_rx) = mpsc::channel::<()>();
        let path = &path;
        let (result, stopped_at) = std::thread::scope(|scope| {
            let checking = scope.spawn(move || {
                let mut connection = Connection::open(path).unwrap();
                connection.busy_timeout(BUSY_TIMEOUT).unwrap();
                let mut started = 0;
                connection
                    .trace_v2(
                        TraceEventCodes::SQLITE_TRACE_STMT,
                        Some(move |event: TraceEvent<'_>| {
                            if let TraceEvent::Stmt(_, sql) = event {
                                started += 1;
                                if started == commit_at && reached.send(sql.to_owned()).is_ok() {
                                    go_on_rx.recv().ok();
                                }
                            }
                        }),
                    )
                    .unwrap();
                check_identity(&connection, path)
            });
            // `None`: the check ended before statement `commit_at`, so the commit comes after it.
            let stopped_at = reached_rx.recv().ok();
            other.busy_timeout(Duration::ZERO).unwrap();
            let first_try = other.execute_batch("COMMIT");
            drop(go_on);
            if first_try.is_err() {
                // The check holds a read lock; the commit can finish once the check goes on.
                other.busy_timeout(Duration::from_secs(10)).unwrap();
                other.execute_batch("COMMIT").unwrap();
            }
            (checking.join().unwrap(), stopped_at)
        });

        assert!(
            result.is_ok(),
            "commit as statement {commit_at} started ({stopped_at:?}): {result:?}"
        );
        cases += 1;
        if stopped_at.is_none() {
            break;
        }
    }
    assert!(
        cases >= 2,
        "the check ran no statement before it ended ({cases} cases)"
    );
}

// --- The file itself ---

#[test]
fn open_in_dir_creates_the_directory_and_the_named_file() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("nested").join("dev.noiladb.noila");

    let storage = Storage::open_in_dir(&app_data).unwrap();

    assert_eq!(storage.path(), app_data.join(DATABASE_FILE_NAME));
    assert!(app_data.join(DATABASE_FILE_NAME).is_file());
}

#[test]
fn the_file_header_carries_the_application_id_and_schema_version() {
    let (_dir, path) = temp_db();
    drop(Storage::open(&path).unwrap());

    // SQLite file format: application ID at byte 68, user version at byte 60, both big-endian.
    assert_eq!(&header_field(&path, 68), b"NOIL");
    assert_eq!(i32::from_be_bytes(header_field(&path, 68)), APPLICATION_ID);
    assert_eq!(u32::from_be_bytes(header_field(&path, 60)), SCHEMA_VERSION);
}

/// Another instance is in the middle of migrating a new file when this one opens it. This one must wait
/// for the lock and then see the new version, not apply the same migration a second time.
///
/// This instance waits for the lock for at most `BUSY_TIMEOUT` (5 s), so the other one commits without
/// flushing to disk (`synchronous = OFF`). With SQLite's default its commit flushes four times, and on a CI
/// runner whose disk had stalled those flushes outlasted the wait (2026-12-13, ADR-0011). This instance
/// opens the file exactly as the app does.
#[test]
fn waits_for_another_instance_that_is_migrating_the_same_file() {
    let (_dir, path) = temp_db();
    let mut other = Connection::open(&path).unwrap();
    other.busy_timeout(Duration::from_secs(10)).unwrap();
    other.pragma_update(None, "synchronous", "OFF").unwrap();
    let other_migration = other
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    other_migration.execute_batch(MIGRATIONS[0].sql).unwrap();
    other_migration
        .pragma_update(None, "user_version", 1)
        .unwrap();
    other_migration
        .pragma_update(None, "application_id", APPLICATION_ID)
        .unwrap();

    let opener_started = Barrier::new(2);
    let result = std::thread::scope(|scope| {
        let opening = scope.spawn(|| {
            opener_started.wait();
            Storage::open(&path).map(|storage| storage.schema_version())
        });
        // Give this instance time to read the file and start waiting for the lock, counted from when its
        // thread runs: on a loaded machine that can be long after the spawn.
        opener_started.wait();
        std::thread::sleep(Duration::from_millis(500));
        other_migration.commit().unwrap();
        opening.join().unwrap()
    });

    assert_eq!(result.unwrap().unwrap(), SCHEMA_VERSION);
    assert_eq!(
        dump_schema_at(&path),
        SCHEMA_SNAPSHOTS[SCHEMA_VERSION as usize - 1]
    );
}

// --- Settings ---

#[test]
fn settings_round_trip_json_values() {
    let (_dir, path) = temp_db();
    let storage = Storage::open(&path).unwrap();

    storage.set_setting("theme", "dark").unwrap();
    storage.set_setting("grid.page_size", &500_u32).unwrap();
    storage
        .set_setting("updater.check_automatically", &false)
        .unwrap();
    storage
        .set_setting("ai.panel", &json!({ "open": false, "width": 280 }))
        .unwrap();

    assert_eq!(
        storage.setting::<String>("theme").unwrap().as_deref(),
        Some("dark")
    );
    assert_eq!(storage.setting::<u32>("grid.page_size").unwrap(), Some(500));
    assert_eq!(
        storage
            .setting::<bool>("updater.check_automatically")
            .unwrap(),
        Some(false)
    );
    assert_eq!(
        storage.setting::<Value>("ai.panel").unwrap(),
        Some(json!({ "open": false, "width": 280 }))
    );
}

#[test]
fn a_missing_setting_is_none() {
    let (_dir, path) = temp_db();
    let storage = Storage::open(&path).unwrap();
    assert_eq!(storage.setting::<String>("theme").unwrap(), None);
}

#[test]
fn setting_again_replaces_the_value() {
    let (_dir, path) = temp_db();
    let storage = Storage::open(&path).unwrap();
    storage.set_setting("theme", "dark").unwrap();
    storage.set_setting("theme", "light").unwrap();
    assert_eq!(
        storage.setting::<String>("theme").unwrap().as_deref(),
        Some("light")
    );
}

#[test]
fn removing_a_setting_reports_whether_it_existed() {
    let (_dir, path) = temp_db();
    let storage = Storage::open(&path).unwrap();
    storage.set_setting("theme", "dark").unwrap();

    assert!(storage.remove_setting("theme").unwrap());
    assert!(!storage.remove_setting("theme").unwrap());
    assert_eq!(storage.setting::<String>("theme").unwrap(), None);
}

#[test]
fn settings_persist_after_reopening() {
    let (_dir, path) = temp_db();
    Storage::open(&path)
        .unwrap()
        .set_setting("grid.page_size", &1000_u32)
        .unwrap();

    let reopened = Storage::open(&path).unwrap();

    assert_eq!(
        reopened.setting::<u32>("grid.page_size").unwrap(),
        Some(1000)
    );
}

#[test]
fn reading_a_setting_as_the_wrong_type_is_an_error() {
    let (_dir, path) = temp_db();
    let storage = Storage::open(&path).unwrap();
    storage.set_setting("theme", "dark").unwrap();

    let error = storage.setting::<u32>("theme").unwrap_err();

    assert!(matches!(error, Error::SettingValue { ref key, .. } if key == "theme"));
    assert!(
        !error.to_string().contains("dark"),
        "the message must not show the value"
    );
}

#[test]
fn invalid_and_secret_keys_are_refused_by_every_operation() {
    let (_dir, path) = temp_db();
    let storage = Storage::open(&path).unwrap();

    for key in ["Theme", "", "theme-mode"] {
        assert!(matches!(
            storage.set_setting(key, "x"),
            Err(Error::InvalidSettingKey { .. })
        ));
        assert!(matches!(
            storage.setting::<String>(key),
            Err(Error::InvalidSettingKey { .. })
        ));
        assert!(matches!(
            storage.remove_setting(key),
            Err(Error::InvalidSettingKey { .. })
        ));
    }
    assert!(matches!(
        storage.set_setting("connection.password", "hunter2"),
        Err(Error::SecretSettingKey { .. })
    ));
    let rows: i64 = storage
        .lock()
        .query_row("SELECT count(*) FROM settings", [], |row| row.get(0))
        .unwrap();
    assert_eq!(rows, 0);
}

#[test]
fn the_table_refuses_values_that_are_not_json() {
    let (_dir, path) = temp_db();
    let storage = Storage::open(&path).unwrap();
    let result = storage.lock().execute(
        "INSERT INTO settings (key, value) VALUES ('theme', 'dark')",
        [],
    );
    assert!(result.is_err());
}
