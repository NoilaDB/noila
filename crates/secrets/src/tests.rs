//! Unit tests: the credential store logic against `keyring_core`'s mock store, and the vault in a temporary
//! directory. The real stores are tested in `tests/int_os_store.rs`, with `pnpm check:int`.

use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use keyring_core::api::CredentialStoreApi;
use keyring_core::{CredentialStore, Entry, mock};

use crate::os::ENTRY_MAX;
use crate::vault::{DEFAULT_KDF, Kdf};
use crate::{Error, MAX_SECRET_LEN, OsStore, Secret, SecretId, SecretStore, Vault};

const SERVICE: &str = "dev.noiladb.noila.unit-test";

/// Cheap Argon2id settings, so that the tests run in debug builds in milliseconds.
const CHEAP: Kdf = Kdf {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};

fn id() -> SecretId {
    SecretId::generate().unwrap()
}

/// A secret of `len` bytes that is not all one byte, so that a part in the wrong place is noticed.
fn secret_of_len(len: usize) -> Secret {
    let text: String = (0..len)
        .map(|index| char::from(b'a' + u8::try_from(index % 26).unwrap()))
        .collect();
    Secret::new(text)
}

// --- IDs ---

#[test]
fn generated_ids_are_32_lowercase_hex_characters_and_differ() {
    let first = id();
    let second = id();
    assert_eq!(first.as_str().len(), 32);
    assert!(
        first
            .as_str()
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    );
    assert_ne!(first, second);
    assert_eq!(SecretId::parse(first.as_str()).unwrap(), first);
    assert_eq!(first.to_string(), first.as_str());
}

#[test]
fn text_that_is_not_an_id_is_refused_without_being_quoted() {
    for text in [
        "",
        "0123456789abcdef0123456789abcde",
        "0123456789abcdef0123456789abcdef0",
        "0123456789ABCDEF0123456789ABCDEF",
        "hunter2-hunter2-hunter2-hunter2!",
    ] {
        let error = SecretId::parse(text).unwrap_err();
        assert!(matches!(error, Error::InvalidId), "{text:?}");
        if !text.is_empty() {
            assert!(!error.to_string().contains(text), "{error}");
        }
    }
}

// --- The credential store, against the mock store ---

/// The mock store, with a way to make the n-th build of a credential fail on its next call.
struct TestStore {
    inner: Arc<mock::Store>,
    failure: Mutex<Option<Failure>>,
}

struct Failure {
    user: Box<dyn Fn(&str) -> bool + Send>,
    skip: usize,
}

impl TestStore {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: mock::Store::new().unwrap(),
            failure: Mutex::new(None),
        })
    }

    /// The next call on a credential whose user matches fails, after `skip` matching builds.
    fn fail(&self, user: impl Fn(&str) -> bool + Send + 'static, skip: usize) {
        *self.failure.lock().unwrap() = Some(Failure {
            user: Box::new(user),
            skip,
        });
    }

    /// Every credential of the service that holds a value: user and value.
    fn values(&self) -> HashMap<String, Vec<u8>> {
        let spec = HashMap::from([("service", SERVICE)]);
        self.inner
            .search(&spec)
            .unwrap()
            .into_iter()
            .filter_map(|entry| {
                let (_, user) = entry.get_specifiers()?;
                entry.get_secret().ok().map(|value| (user, value))
            })
            .collect()
    }
}

impl CredentialStoreApi for TestStore {
    fn vendor(&self) -> String {
        "test store".to_owned()
    }

    fn id(&self) -> String {
        "test".to_owned()
    }

    fn build(
        &self,
        service: &str,
        user: &str,
        modifiers: Option<&HashMap<&str, &str>>,
    ) -> keyring_core::Result<Entry> {
        let entry = self.inner.build(service, user, modifiers)?;
        let mut failure = self.failure.lock().unwrap();
        if let Some(armed) = failure.as_mut()
            && (armed.user)(user)
        {
            if armed.skip == 0 {
                let cred: &mock::Cred = entry.as_any().downcast_ref().unwrap();
                cred.set_error(keyring_core::Error::PlatformFailure(Box::new(
                    std::io::Error::other("injected failure"),
                )));
                *failure = None;
            } else {
                armed.skip -= 1;
            }
        }
        Ok(entry)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

fn os_store() -> (OsStore, Arc<TestStore>) {
    let test_store = TestStore::new();
    let store: Arc<CredentialStore> = test_store.clone();
    (OsStore::with_store(store, SERVICE), test_store)
}

#[test]
fn secrets_of_every_size_round_trip_and_no_credential_exceeds_the_windows_limit() {
    let (store, test_store) = os_store();
    let sizes = [
        0,
        1,
        ENTRY_MAX - 1,
        ENTRY_MAX,
        ENTRY_MAX + 1,
        3_243,
        2 * ENTRY_MAX,
        2 * ENTRY_MAX + 1,
        MAX_SECRET_LEN,
    ];
    let mut ids = Vec::new();
    for len in sizes {
        let id = id();
        let secret = secret_of_len(len);
        store.set(&id, &secret).unwrap();
        assert_eq!(
            store.get(&id).unwrap().unwrap().expose(),
            secret.expose(),
            "{len} bytes"
        );
        ids.push((id, len));
    }
    let values = test_store.values();
    assert!(values.values().all(|value| value.len() <= ENTRY_MAX));
    for (id, len) in ids {
        let credentials = values
            .keys()
            .filter(|user| user.starts_with(id.as_str()))
            .count();
        let expected = if len < ENTRY_MAX {
            1
        } else {
            1 + len.div_ceil(ENTRY_MAX)
        };
        assert_eq!(credentials, expected, "{len} bytes");
    }
}

#[test]
fn text_in_any_script_survives_being_split_inside_a_character() {
    let (store, _) = os_store();
    // "ʻ" (2 bytes) and "😀" (4 bytes) end up across part boundaries.
    let mut text = "a".repeat(ENTRY_MAX - 1);
    text.push_str("Oʻzbekcha matn, Русский текст, 😀");
    text.push_str(&"b".repeat(ENTRY_MAX - 3));
    text.push('😀');
    let id = id();
    store.set(&id, &Secret::new(text.clone())).unwrap();
    assert_eq!(store.get(&id).unwrap().unwrap().expose(), text);
}

#[test]
fn a_secret_longer_than_the_limit_is_refused_and_nothing_is_written() {
    let (store, test_store) = os_store();
    let id = id();
    let error = store
        .set(&id, &secret_of_len(MAX_SECRET_LEN + 1))
        .unwrap_err();
    assert!(matches!(
        error,
        Error::TooLarge {
            len,
            max: MAX_SECRET_LEN
        } if len == MAX_SECRET_LEN + 1
    ));
    assert!(test_store.values().is_empty());
}

#[test]
fn a_missing_secret_reads_as_none_and_deleting_it_succeeds() {
    let (store, _) = os_store();
    let id = id();
    assert!(store.get(&id).unwrap().is_none());
    store.delete(&id).unwrap();
}

#[test]
fn replacing_a_secret_leaves_only_the_new_one() {
    let (store, test_store) = os_store();
    let id = id();
    let replacements = [
        secret_of_len(10_000),
        secret_of_len(6_000),
        secret_of_len(12),
        secret_of_len(ENTRY_MAX),
        secret_of_len(ENTRY_MAX - 1),
    ];
    for secret in replacements {
        store.set(&id, &secret).unwrap();
        assert_eq!(store.get(&id).unwrap().unwrap().expose(), secret.expose());
        let len = secret.expose().len();
        let expected = if len < ENTRY_MAX {
            1
        } else {
            1 + len.div_ceil(ENTRY_MAX)
        };
        assert_eq!(
            test_store.values().len(),
            expected,
            "after writing {len} bytes"
        );
    }
}

#[test]
fn deleting_a_split_secret_removes_every_part() {
    let (store, test_store) = os_store();
    let kept = id();
    store.set(&kept, &secret_of_len(100)).unwrap();
    let id = id();
    store.set(&id, &secret_of_len(3 * ENTRY_MAX + 7)).unwrap();
    assert_eq!(test_store.values().len(), 1 + 1 + 4);

    store.delete(&id).unwrap();
    assert!(store.get(&id).unwrap().is_none());
    let values = test_store.values();
    assert_eq!(values.len(), 1);
    assert!(values.contains_key(kept.as_str()));
}

#[test]
fn a_failed_write_of_a_part_keeps_the_old_secret_and_leaves_no_new_parts() {
    let (store, test_store) = os_store();
    let id = id();
    let old = secret_of_len(6_000);
    store.set(&id, &old).unwrap();
    let before = test_store.values();

    // The second part of the new secret fails.
    test_store.fail(|user| user.ends_with(".1"), 0);
    let error = store.set(&id, &secret_of_len(9_000)).unwrap_err();
    assert!(matches!(error, Error::Store { .. }), "{error:?}");

    assert_eq!(store.get(&id).unwrap().unwrap().expose(), old.expose());
    assert_eq!(test_store.values(), before);
}

#[test]
fn a_failed_write_of_the_header_keeps_the_old_secret_and_leaves_no_new_parts() {
    let (store, test_store) = os_store();
    let id = id();
    let old = secret_of_len(6_000);
    store.set(&id, &old).unwrap();
    let before = test_store.values();

    // The header is built twice: to read the old one, then to write the new one.
    let head = id.as_str().to_owned();
    test_store.fail(move |user| user == head, 1);
    store.set(&id, &secret_of_len(9_000)).unwrap_err();

    assert_eq!(store.get(&id).unwrap().unwrap().expose(), old.expose());
    assert_eq!(test_store.values(), before);
}

#[test]
fn a_missing_part_is_reported_as_damage_without_the_secret() {
    let (store, test_store) = os_store();
    let id = id();
    let secret = secret_of_len(6_000);
    store.set(&id, &secret).unwrap();
    let spec = HashMap::from([("service", SERVICE)]);
    let part = test_store
        .inner
        .search(&spec)
        .unwrap()
        .into_iter()
        .find(|entry| {
            entry
                .get_specifiers()
                .is_some_and(|(_, user)| user.ends_with(".1"))
        })
        .unwrap();
    part.delete_credential().unwrap();

    let error = store.get(&id).unwrap_err();
    assert!(
        matches!(
            error,
            Error::Damaged {
                reason: "a part of it is missing",
                ..
            }
        ),
        "{error:?}"
    );
    let shown = format!("{error} {error:?}");
    assert!(!shown.contains(&secret.expose()[..20]), "{shown}");

    // Deleting a damaged secret still removes what is left of it.
    store.delete(&id).unwrap();
    assert!(test_store.values().is_empty());
}

#[test]
fn a_credential_that_noila_did_not_write_is_damage_and_can_be_replaced() {
    let (store, test_store) = os_store();
    let id = id();
    let foreign = Entry::new_in_store(
        &(test_store.clone() as Arc<CredentialStore>),
        SERVICE,
        id.as_str(),
    )
    .unwrap();
    foreign.set_secret(b"hunter2").unwrap();

    let error = store.get(&id).unwrap_err();
    assert!(matches!(
        error,
        Error::Damaged {
            reason: "it was not written by Noila",
            ..
        }
    ));
    assert!(!format!("{error} {error:?}").contains("hunter2"));

    store.set(&id, &Secret::new("replacement")).unwrap();
    assert_eq!(store.get(&id).unwrap().unwrap().expose(), "replacement");
}

#[test]
fn bytes_that_are_not_utf8_are_damage_and_are_not_shown() {
    let (store, test_store) = os_store();
    let id = id();
    let entry =
        Entry::new_in_store(&(test_store as Arc<CredentialStore>), SERVICE, id.as_str()).unwrap();
    entry
        .set_secret(&[1, b's', b'e', b'c', 0xff, 0xfe])
        .unwrap();
    let error = store.get(&id).unwrap_err();
    assert!(matches!(
        error,
        Error::Damaged {
            reason: "it is not UTF-8 text",
            ..
        }
    ));
    assert!(!format!("{error:?}").contains("sec"));
}

#[test]
fn store_errors_never_carry_the_stored_bytes() {
    let error = crate::error::store_error(keyring_core::Error::BadEncoding(b"hunter2".to_vec()));
    assert!(!format!("{error} {error:?}").contains("hunter2"));
    let error = crate::error::store_error(keyring_core::Error::BadDataFormat(
        b"hunter2".to_vec(),
        Box::new(std::io::Error::other("bad")),
    ));
    assert!(!format!("{error} {error:?}").contains("hunter2"));
    let error = crate::error::store_error(keyring_core::Error::NoStorageAccess(Box::new(
        std::io::Error::other("the keyring is locked"),
    )));
    assert!(matches!(error, Error::StoreLocked { .. }));
}

#[test]
fn debug_output_of_a_store_shows_no_secret() {
    let (store, _) = os_store();
    let id = id();
    store.set(&id, &Secret::new("hunter2")).unwrap();
    let shown = format!("{store:?} {:?}", store.get(&id).unwrap());
    assert!(!shown.contains("hunter2"), "{shown}");
}

// --- The vault ---

fn new_vault(dir: &tempfile::TempDir, password: &str) -> Vault {
    Vault::create_with(
        &dir.path().join("secrets.vault"),
        &Secret::new(password),
        CHEAP,
    )
    .unwrap()
}

#[test]
fn the_vault_keeps_secrets_across_unlocks() {
    let dir = tempfile::tempdir().unwrap();
    let vault = new_vault(&dir, "correct horse");
    let first = id();
    let second = id();
    vault.set(&first, &secret_of_len(10)).unwrap();
    vault
        .set(&second, &Secret::new("Oʻzbekcha, Русский, 😀"))
        .unwrap();
    vault.set(&first, &secret_of_len(MAX_SECRET_LEN)).unwrap();
    assert!(vault.get(&id()).unwrap().is_none());

    let reopened = Vault::open(vault.path(), &Secret::new("correct horse")).unwrap();
    assert_eq!(
        reopened.get(&first).unwrap().unwrap().expose(),
        secret_of_len(MAX_SECRET_LEN).expose()
    );
    assert_eq!(
        reopened.get(&second).unwrap().unwrap().expose(),
        "Oʻzbekcha, Русский, 😀"
    );

    reopened.delete(&first).unwrap();
    reopened.delete(&first).unwrap();
    assert!(vault.get(&first).unwrap().is_none());
    assert!(vault.get(&second).unwrap().is_some());
}

#[test]
fn the_vault_rejects_a_wrong_master_password() {
    let dir = tempfile::tempdir().unwrap();
    let vault = new_vault(&dir, "correct horse");
    vault.set(&id(), &Secret::new("hunter2")).unwrap();
    for wrong in [
        "correct horsf",
        "Correct horse",
        "correct horse ",
        "x7-unrelated-password",
    ] {
        let error = Vault::open(vault.path(), &Secret::new(wrong)).unwrap_err();
        assert!(
            matches!(error, Error::WrongMasterPassword { .. }),
            "{wrong:?}: {error:?}"
        );
        assert!(!format!("{error} {error:?}").contains(wrong));
    }
}

#[test]
fn the_vault_refuses_an_empty_master_password() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("secrets.vault");
    assert!(matches!(
        Vault::create_with(&path, &Secret::new(""), CHEAP),
        Err(Error::EmptyMasterPassword)
    ));
    assert!(!path.exists());
    new_vault(&dir, "correct horse");
    assert!(matches!(
        Vault::open(&path, &Secret::new("")),
        Err(Error::EmptyMasterPassword)
    ));
}

#[test]
fn the_vault_file_holds_no_plaintext() {
    let dir = tempfile::tempdir().unwrap();
    let password = "correct horse battery staple";
    let vault = new_vault(&dir, password);
    let secrets = [
        Secret::new("hunter2-database-password"),
        Secret::new("api-key-0123456789abcdef-not-a-real-key"),
        Secret::new("Parol: Oʻzbekiston-2026, пароль, 😀"),
        Secret::new(format!(
            "-----BEGIN NOILA TEST KEY-----\n{}\n-----END NOILA TEST KEY-----",
            "bm9pbGEtdGVzdC1rZXktZGF0YQ".repeat(150)
        )),
    ];
    let ids: Vec<SecretId> = secrets.iter().map(|_| id()).collect();
    for (id, secret) in ids.iter().zip(&secrets) {
        vault.set(id, secret).unwrap();
    }

    let bytes = std::fs::read(vault.path()).unwrap();
    let contains = |needle: &[u8]| bytes.windows(needle.len()).any(|window| window == needle);
    let utf16 =
        |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_le_bytes).collect() };
    let mut needles: Vec<String> = vec![password.to_owned()];
    needles.extend(secrets.iter().map(|secret| secret.expose().to_owned()));
    needles.extend(
        secrets
            .iter()
            .map(|secret| secret.expose()[..12].to_owned()),
    );
    needles.extend(ids.iter().map(|id| id.as_str().to_owned()));
    needles.push("BEGIN NOILA TEST KEY".to_owned());
    for needle in &needles {
        assert!(!contains(needle.as_bytes()), "{needle:?} is in the file");
        assert!(
            !contains(&utf16(needle)),
            "{needle:?} is in the file as UTF-16"
        );
    }
    assert!(bytes.starts_with(b"NOILAVLT"));

    // Nothing else was left in the directory: only the vault and its lock file.
    let mut names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["secrets.vault", "secrets.vault.lock"]);
    assert_eq!(
        std::fs::metadata(dir.path().join("secrets.vault.lock"))
            .unwrap()
            .len(),
        0
    );
}

#[test]
fn new_vaults_use_argon2id_with_64_mib_and_3_passes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("secrets.vault");
    let started = Instant::now();
    let vault = Vault::create(&path, &Secret::new("correct horse")).unwrap();
    let created = started.elapsed();
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(&bytes[8..10], &1_u16.to_le_bytes());
    assert_eq!(bytes[10], 1);
    assert_eq!(&bytes[11..15], &(64 * 1024_u32).to_le_bytes());
    assert_eq!(&bytes[15..19], &3_u32.to_le_bytes());
    assert_eq!(&bytes[19..23], &1_u32.to_le_bytes());
    assert_eq!(DEFAULT_KDF.memory_kib, 64 * 1024);
    let id = id();
    vault.set(&id, &Secret::new("hunter2")).unwrap();
    let reopened = Vault::open(&path, &Secret::new("correct horse")).unwrap();
    assert_eq!(reopened.get(&id).unwrap().unwrap().expose(), "hunter2");
    assert!(created < Duration::from_secs(30), "{created:?}");
}

#[test]
fn creating_a_vault_where_a_file_exists_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let vault = new_vault(&dir, "correct horse");
    vault.set(&id(), &Secret::new("hunter2")).unwrap();
    let before = std::fs::read(vault.path()).unwrap();
    let error = Vault::create_with(vault.path(), &Secret::new("another"), CHEAP).unwrap_err();
    assert!(matches!(error, Error::VaultExists { .. }));
    assert_eq!(std::fs::read(vault.path()).unwrap(), before);
}

#[test]
fn files_that_are_not_vaults_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let vault = new_vault(&dir, "correct horse");
    let good = std::fs::read(vault.path()).unwrap();
    let path = dir.path().join("other");
    let password = Secret::new("correct horse");

    let cases: [(&str, Vec<u8>); 4] = [
        ("empty", Vec::new()),
        ("text", b"user=root\npassword=hunter2\n".to_vec()),
        ("cut short", good[..40].to_vec()),
        (
            "another magic",
            [b"NOILAVLX".as_slice(), &good[8..]].concat(),
        ),
    ];
    for (name, bytes) in cases {
        std::fs::write(&path, bytes).unwrap();
        let error = Vault::open(&path, &password).unwrap_err();
        assert!(
            matches!(error, Error::NotAVault { .. }),
            "{name}: {error:?}"
        );
    }

    let mut newer = good.clone();
    newer[8] = 2;
    std::fs::write(&path, newer).unwrap();
    assert!(matches!(
        Vault::open(&path, &password),
        Err(Error::UnsupportedVault { .. })
    ));
}

#[test]
fn a_changed_byte_anywhere_after_the_version_is_detected() {
    let dir = tempfile::tempdir().unwrap();
    let vault = new_vault(&dir, "correct horse");
    vault.set(&id(), &Secret::new("hunter2")).unwrap();
    let good = std::fs::read(vault.path()).unwrap();
    let path = dir.path().join("changed");
    let password = Secret::new("correct horse");
    // Skip the Argon2id settings (bytes 11 to 22): changing them is covered below.
    for index in (10..11).chain(23..good.len()) {
        let mut changed = good.clone();
        changed[index] ^= 0x01;
        std::fs::write(&path, changed).unwrap();
        let error = Vault::open(&path, &password).unwrap_err();
        assert!(
            matches!(
                error,
                Error::WrongMasterPassword { .. } | Error::UnsupportedVault { .. }
            ),
            "byte {index}: {error:?}"
        );
    }
}

#[test]
fn argon2id_settings_outside_the_limits_are_refused_before_any_work() {
    let dir = tempfile::tempdir().unwrap();
    let vault = new_vault(&dir, "correct horse");
    let good = std::fs::read(vault.path()).unwrap();
    let path = dir.path().join("crafted");
    let cases: [(usize, u32); 5] = [
        (11, 4 * 1024 * 1024),
        (11, 4),
        (15, 0),
        (15, 1_000),
        (19, 64),
    ];
    for (offset, value) in cases {
        let mut crafted = good.clone();
        crafted[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        std::fs::write(&path, crafted).unwrap();
        let started = Instant::now();
        let error = Vault::open(&path, &Secret::new("correct horse")).unwrap_err();
        assert!(
            matches!(error, Error::UnsupportedVault { .. }),
            "{offset}={value}: {error:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}

#[test]
fn two_handles_on_one_vault_see_each_others_changes() {
    let dir = tempfile::tempdir().unwrap();
    let first = new_vault(&dir, "correct horse");
    let second = Vault::open(first.path(), &Secret::new("correct horse")).unwrap();
    let a = id();
    let b = id();
    first.set(&a, &Secret::new("from the first")).unwrap();
    second.set(&b, &Secret::new("from the second")).unwrap();
    assert_eq!(first.get(&b).unwrap().unwrap().expose(), "from the second");
    assert_eq!(second.get(&a).unwrap().unwrap().expose(), "from the first");
    second.delete(&a).unwrap();
    assert!(first.get(&a).unwrap().is_none());
}

#[test]
fn writes_from_many_threads_are_all_kept() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(new_vault(&dir, "correct horse"));
    let ids: Vec<SecretId> = (0..8).map(|_| id()).collect();
    std::thread::scope(|scope| {
        for (index, id) in ids.iter().enumerate() {
            let vault = Arc::clone(&vault);
            scope.spawn(move || {
                let other = Vault::open(vault.path(), &Secret::new("correct horse")).unwrap();
                other
                    .set(id, &Secret::new(format!("secret {index}")))
                    .unwrap();
            });
        }
    });
    for (index, id) in ids.iter().enumerate() {
        assert_eq!(
            vault.get(id).unwrap().unwrap().expose(),
            format!("secret {index}")
        );
    }
}

#[test]
fn a_vault_replaced_by_another_must_be_unlocked_again() {
    let dir = tempfile::tempdir().unwrap();
    let vault = new_vault(&dir, "correct horse");
    std::fs::remove_file(vault.path()).unwrap();
    let _replacement = new_vault(&dir, "correct horse");
    assert!(matches!(vault.get(&id()), Err(Error::VaultReplaced { .. })));
    assert!(matches!(
        vault.set(&id(), &Secret::new("hunter2")),
        Err(Error::VaultReplaced { .. })
    ));
}

#[test]
fn the_vault_refuses_a_secret_longer_than_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let vault = new_vault(&dir, "correct horse");
    let before = std::fs::read(vault.path()).unwrap();
    assert!(matches!(
        vault.set(&id(), &secret_of_len(MAX_SECRET_LEN + 1)),
        Err(Error::TooLarge { .. })
    ));
    assert_eq!(std::fs::read(vault.path()).unwrap(), before);
}

#[test]
fn debug_output_of_a_vault_shows_no_key_or_password() {
    let dir = tempfile::tempdir().unwrap();
    let vault = new_vault(&dir, "correct horse");
    let shown = format!("{vault:?}");
    assert!(shown.contains("secrets.vault"));
    assert!(!shown.contains("correct horse"));
    assert!(!shown.contains("key:"), "{shown}");
}
