//! The operating system's real credential store: Windows Credential Manager, the macOS Keychain, or the Secret
//! Service on Linux (ADR-0020). Every test uses its own service name, `dev.noiladb.noila.test-<random>`, never
//! the app's, removes what it wrote, also when it fails, and checks that nothing is left.
//!
//! The tests are ignored by `cargo test` and run by `pnpm check:int`, which the maintainer chose in T2.4. On
//! Linux they need a running, unlocked Secret Service; CI starts gnome-keyring for them.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use noila_secrets::{Error, MAX_SECRET_LEN, OsStore, Secret, SecretId, SecretStore};

/// The tests run one at a time. `OsStore` makes its own calls one at a time, but the Windows limit test calls
/// the store directly, and a call from another test could otherwise bring back a credential that a test just
/// deleted (ADR-0020).
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How long a deleted credential is watched for coming back. Measured in T2.4 on Windows: 20 to 50 ms.
const SETTLE: Duration = Duration::from_millis(500);

/// A store under a service name of its own. When dropped, it deletes every secret it wrote.
struct TestStore {
    store: OsStore,
    service: String,
    written: Mutex<Vec<SecretId>>,
    // Dropped after `Drop::drop` has cleaned up.
    _serial: MutexGuard<'static, ()>,
}

impl TestStore {
    fn open() -> Self {
        let serial = serial();
        let service = test_service();
        let store = OsStore::open_for(&service)
            .unwrap_or_else(|error| panic!("the credential store cannot be opened: {error}"));
        Self {
            store,
            service,
            written: Mutex::new(Vec::new()),
            _serial: serial,
        }
    }

    fn written(&self) -> MutexGuard<'_, Vec<SecretId>> {
        self.written.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, id: &SecretId, secret: &Secret) {
        self.written().push(id.clone());
        self.store
            .set(id, secret)
            .unwrap_or_else(|error| panic!("storing {id}: {error}"));
    }

    fn get(&self, id: &SecretId) -> Option<Secret> {
        self.store
            .get(id)
            .unwrap_or_else(|error| panic!("reading {id}: {error}"))
    }

    fn delete(&self, id: &SecretId) {
        self.store
            .delete(id)
            .unwrap_or_else(|error| panic!("deleting {id}: {error}"));
    }

    fn delete_written(&self) {
        let written = self.written().clone();
        for id in &written {
            self.delete(id);
        }
    }

    /// After a moment, no secret that the test wrote is in the store, and on Windows no credential of the
    /// service at all, which covers the parts of split secrets.
    fn assert_nothing_left(&self) {
        std::thread::sleep(SETTLE);
        let written = self.written().clone();
        let back: Vec<&SecretId> = written
            .iter()
            .filter(|id| !matches!(self.store.get(id), Ok(None)))
            .collect();
        assert!(back.is_empty(), "deleted secrets are back: {back:?}");
        #[cfg(windows)]
        {
            let left = windows_credentials(&self.service);
            assert_eq!(left, 0, "credentials of {} are left", self.service);
        }
    }
}

impl Drop for TestStore {
    fn drop(&mut self) {
        let written = self.written().clone();
        for id in &written {
            let removed = self.store.delete(id);
            // While a failed test unwinds, a second panic would abort the test run.
            if !std::thread::panicking() {
                removed
                    .unwrap_or_else(|error| panic!("removing {id} from {}: {error}", self.service));
            }
        }
    }
}

/// How many credentials of `service` Windows Credential Manager lists.
#[cfg(windows)]
fn windows_credentials(service: &str) -> usize {
    let output = std::process::Command::new("cmdkey")
        .arg("/list")
        .output()
        .unwrap_or_else(|error| panic!("cmdkey: {error}"));
    assert!(output.status.success(), "cmdkey: {}", output.status);
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| line.contains(service))
        .count()
}

fn test_service() -> String {
    let random = SecretId::generate().unwrap_or_else(|error| panic!("{error}"));
    format!("dev.noiladb.noila.test-{}", &random.as_str()[..16])
}

fn new_id() -> SecretId {
    SecretId::generate().unwrap_or_else(|error| panic!("{error}"))
}

/// A secret of `len` bytes that is not all one byte.
fn secret_of_len(len: usize) -> Secret {
    Secret::new(
        (0..len)
            .map(|index| char::from(b'a' + (index % 26) as u8))
            .collect::<String>(),
    )
}

#[test]
#[ignore = "uses the operating system's credential store: run with pnpm check:int"]
fn secrets_of_every_size_round_trip_through_the_store() {
    let store = TestStore::open();
    // One credential, one part, two parts, a 4,096-bit RSA key in PEM, the limit.
    for len in [0, 1, 2_559, 2_560, 2_561, 3_243, 10_000, MAX_SECRET_LEN] {
        let id = new_id();
        let secret = secret_of_len(len);
        store.set(&id, &secret);
        let read = store
            .get(&id)
            .unwrap_or_else(|| panic!("{len} bytes: not found"));
        assert_eq!(read.expose(), secret.expose(), "{len} bytes");
    }

    let id = new_id();
    let text = format!(
        "{}Oʻzbekcha matn, Русский текст, 😀{}",
        "a".repeat(2_558),
        "b".repeat(3_000)
    );
    store.set(&id, &Secret::new(text.clone()));
    assert_eq!(
        store.get(&id).map(|secret| secret.expose().to_owned()),
        Some(text)
    );

    let too_large = store
        .store
        .set(&new_id(), &secret_of_len(MAX_SECRET_LEN + 1));
    assert!(
        matches!(too_large, Err(Error::TooLarge { .. })),
        "{too_large:?}"
    );

    store.delete_written();
    store.assert_nothing_left();
}

#[test]
#[ignore = "uses the operating system's credential store: run with pnpm check:int"]
fn a_secret_can_be_replaced_and_deleted() {
    let store = TestStore::open();
    let id = new_id();
    assert!(store.get(&id).is_none());
    for len in [10_000, 6_000, 12, 2_560, 7_000] {
        let secret = secret_of_len(len);
        store.set(&id, &secret);
        let read = store
            .get(&id)
            .unwrap_or_else(|| panic!("{len} bytes: not found"));
        assert_eq!(
            read.expose(),
            secret.expose(),
            "after replacing with {len} bytes"
        );
    }
    store.delete(&id);
    assert!(store.get(&id).is_none());
    store.delete(&id);
    // Also no parts of the replaced secrets.
    store.assert_nothing_left();
}

#[test]
#[ignore = "uses the operating system's credential store: run with pnpm check:int"]
fn two_handles_on_the_store_see_the_same_secrets() {
    let first = TestStore::open();
    let second = OsStore::open_for(&first.service)
        .unwrap_or_else(|error| panic!("the credential store cannot be opened: {error}"));
    let id = new_id();
    first.set(&id, &secret_of_len(5_000));
    let read = second
        .get(&id)
        .unwrap_or_else(|error| panic!("{error}"))
        .unwrap_or_else(|| panic!("not found through the second handle"));
    assert_eq!(read.expose(), secret_of_len(5_000).expose());
    second
        .delete(&id)
        .unwrap_or_else(|error| panic!("deleting through the second handle: {error}"));
    first.assert_nothing_left();
}

/// Without `OsStore`'s lock, Windows brought back 31 to 37 of 240 deleted credentials in this shape of test.
#[test]
#[ignore = "uses the operating system's credential store: run with pnpm check:int"]
fn calls_from_many_threads_leave_nothing_behind() {
    let store = TestStore::open();
    std::thread::scope(|scope| {
        for thread in 0..8 {
            let store = &store;
            scope.spawn(move || {
                for round in 0..10 {
                    let id = new_id();
                    let len = if (thread + round) % 2 == 0 {
                        100
                    } else {
                        3_000
                    };
                    let secret = secret_of_len(len);
                    store.set(&id, &secret);
                    let read = store
                        .get(&id)
                        .unwrap_or_else(|| panic!("{len} bytes: not found"));
                    assert_eq!(read.expose(), secret.expose());
                    store.delete(&id);
                }
            });
        }
    });
    store.assert_nothing_left();
}

/// The limit that makes splitting necessary (ADR-0006 point 5): one Windows credential holds 2,560 bytes.
#[cfg(windows)]
#[test]
#[ignore = "uses the operating system's credential store: run with pnpm check:int"]
fn one_windows_credential_holds_at_most_2560_bytes() {
    use std::sync::Arc;

    use keyring_core::{CredentialStore, Entry};

    let _serial = serial();
    let service = test_service();
    let store: Arc<CredentialStore> = windows_native_keyring_store::Store::new()
        .unwrap_or_else(|error| panic!("Credential Manager: {error}"));
    let entry =
        Entry::new_in_store(&store, &service, "limit").unwrap_or_else(|error| panic!("{error}"));
    let fits = entry.set_secret(&[7_u8; 2_560]);
    let too_long = entry.set_secret(&[7_u8; 2_561]);
    let removed = entry.delete_credential();
    assert!(fits.is_ok(), "2,560 bytes: {fits:?}");
    assert!(too_long.is_err(), "2,561 bytes were accepted");
    assert!(removed.is_ok(), "{removed:?}");
    std::thread::sleep(SETTLE);
    assert_eq!(windows_credentials(&service), 0);
}

/// Linux without a Secret Service, for example without a D-Bus session: the store is unavailable, and the app
/// uses the vault (MASTER.md §7.8). The test runs itself again in a child process whose session bus does not
/// exist.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "uses the operating system's credential store: run with pnpm check:int"]
fn without_a_secret_service_the_store_is_unavailable() {
    const CHILD: &str = "NOILA_SECRETS_TEST_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let result = OsStore::open_for(&test_service());
        assert!(
            matches!(result, Err(Error::Unavailable { .. })),
            "{result:?}"
        );
        return;
    }
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let exe = std::env::current_exe().unwrap_or_else(|error| panic!("{error}"));
    let status = std::process::Command::new(exe)
        .args([
            "--exact",
            "without_a_secret_service_the_store_is_unavailable",
            "--ignored",
        ])
        .env(CHILD, "1")
        .env(
            "DBUS_SESSION_BUS_ADDRESS",
            format!("unix:path={}", dir.path().join("no-bus").display()),
        )
        .env("XDG_RUNTIME_DIR", dir.path())
        .status()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(status.success(), "the child test failed: {status}");
}
