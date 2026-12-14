# ADR-0020: Secrets: the credential store and the encrypted vault
- Status: accepted
- Date: 2026-12-13

## Context

T2.4 (MASTER.md §13) asks for the secrets crate: the operating system's credential store and the encrypted vault fallback of §7.8. Its acceptance criterion: round-trip tests; the vault rejects a wrong master password; no plaintext on disk, with a test that inspects the file.

- §7.8: the credential store first; where there is none (some Linux setups), an encrypted local vault (Argon2id and XChaCha20-Poly1305) unlocked by a master password; never plaintext.
- R6: passwords, keys and tokens live only in the credential store or the vault, never in the app database, config files, logs, error messages, commits, test fixtures or the webview.
- ADR-0006 point 5: `keyring-core` with one store crate per platform; on Linux, the zbus store with `rt-tokio-crypto-rust`; ignore entries for the zbus advisories unless the store has moved to zbus 6; a Windows credential holds at most 2,560 bytes, and T2.4 decides how larger secrets, such as SSH private keys (§7.9), are stored.
- ADR-0017: `noila_core::Secret`, the type that holds a secret in memory, wipes it when dropped and never prints it.

Found while preparing this task (2026-12-13):
- The versions: `keyring-core` 1.1.0, `windows-native-keyring-store` 1.1.0, `zbus-secret-service-keyring-store` 1.0.1, `apple-native-keyring-store` 1.0.3, `argon2` 0.6.0, `chacha20poly1305` 0.11.0, `getrandom` 0.4.3, `zeroize` 1.9.2. All are MIT OR Apache-2.0.
- `zbus-secret-service-keyring-store` 1.0.1 (2026-08-15) is still the latest release, on `secret-service` 5 and zbus 5, so the three zbus advisories remain.
- A probe crate with these dependencies had 144 packages, without `openssl`, `native-tls` or `libdbus-sys`.

## Options considered

1. **Secrets longer than one Windows credential.** The maintainer was asked in a question dialog on 2026-12-13:
   - split the secret across several credentials, the same on every platform, written in a safe order, up to 64 KiB (chosen: "Bo'laklarga bo'lish (Recommended)");
   - refuse secrets over the limit and keep SSH keys as file paths, with only the passphrase in the store; simpler, but Windows would behave differently from Linux and macOS;
   - an encrypted file in the app's data folder, whose random key is in the store; a second file format next to the vault.
2. **Where the tests against the real store run.** Asked in the same dialog:
   - only in `pnpm check:int`: locally against Windows Credential Manager, and in CI in the Linux `check:int` job, which starts gnome-keyring. `pnpm check` uses `keyring-core`'s mock store and writes nothing (chosen: "pnpm check:int'da (Recommended)");
   - in every `pnpm check`, which would write to the developer's Credential Manager each time.
3. **The vault file.**
   - One file holding every secret, replaced whole on each write (chosen). The file shows only its total size.
   - One file per secret: the number of secrets and their sizes show, and a write touches several files.
   - The app database: R6 forbids it.
4. **Argon2id settings.** 64 MiB, 3 passes, 1 lane (chosen): RFC 9106's second recommendation, with one lane because the `argon2` crate computes lanes one after another. A vault is refused below OWASP's minimum (19 MiB, 2 passes) and above 1 GiB, 16 passes or 8 lanes, so that a crafted file cannot exhaust memory or time.
5. **Two Noila instances on one vault.**
   - A lock file next to the vault, and every call reads the file again (chosen). Writes are serialized, and each instance sees the other's changes. `std::fs::File::lock`, stable since Rust 1.89, needs no extra crate.
   - Keep the decrypted secrets in memory: faster, but a second instance's writes are lost, and plaintext stays in memory.
6. **Calls made at the same time on Windows.** Found while testing (see "What was verified"): Windows Credential Manager does not keep the order of calls made at the same time, and a deleted credential can come back moments later.
   - One lock for every `OsStore` call in the process (chosen). With it the measured loss went from 31 to 37 of 240 deletes to none.
   - Check each delete again after a pause and repeat it. This would also cover other processes, but it slows every delete and the right pause is not known. Left to KI-23.

## Decision

1. **`crates/secrets` (`noila-secrets`)** depends on the core, `keyring-core` and the three store crates (each only on its platform, without default features), `argon2` and `chacha20poly1305` (`alloc` and `zeroize` only), `getrandom`, `zeroize`, `thiserror` and `tracing`.
   - `SecretStore` is the trait: `get`, `set` and `delete` by `SecretId`. Deleting a secret that does not exist succeeds.
   - `SecretId` is 16 random bytes as 32 lowercase hexadecimal characters. The app database stores the ID, never the secret.
   - Secrets are `noila_core::Secret`, text up to `MAX_SECRET_LEN`, 64 KiB.
   - The methods block. Async callers use `spawn_blocking`.
2. **`OsStore`, the credential store.**
   - Service name: `dev.noiladb.noila` (the app identifier). `OsStore::open_for(service)` takes another name, which the tests use.
   - A secret shorter than 2,560 bytes is stored inline: one credential named after its ID, holding a one-byte header and the secret.
   - A longer one is split into parts of 2,560 bytes, named `<id>.<generation>.<index>`. The credential named after the ID holds only a header: the kind, an 8-byte random generation, the number of parts and the length. Every write gets a new generation.
   - A write stores the new parts first, then the header, then removes the old parts. If a part or the header cannot be written, the new parts are removed and the old secret stays readable. Old parts that cannot be removed are logged with a count, not returned as an error: the new secret is stored.
   - A delete removes the parts before the header, so that a failed delete can be repeated.
   - Every call takes one process-wide lock (option 6).
   - Reading a secret checks the header, the number and the length of each part, and UTF-8. Anything else is `Damaged`, which names the ID and the reason but no content.
3. **`Vault`, the encrypted file.**
   - Layout, little-endian: `NOILAVLT`, format version 1, key derivation 1 (Argon2id version 0x13), memory in KiB, passes, lanes, a 16-byte salt and a 24-byte nonce (63 bytes in all), then the XChaCha20-Poly1305 ciphertext and tag. The 63 bytes are the associated data, so a change to any of them fails decryption.
   - The plaintext: the number of secrets, then for each its ID, its length and its bytes.
   - The key is derived once when the vault is created or unlocked and kept in memory, wiped when the vault is dropped. Decrypted contents are held only during one call and wiped afterwards.
   - Each write draws a new nonce, writes `<vault>.tmp`, flushes it to disk and renames it over the vault. A crash leaves the old or the new file.
   - Each call takes the lock file `<vault>.lock`, shared for reading and exclusive for writing, and reads the vault again. If the salt or the settings have changed, the vault was replaced by another, and the call fails with `VaultReplaced` until it is unlocked again.
   - `create` refuses an empty master password and an existing file. `open` gives `WrongMasterPassword` when decryption fails, which also covers a damaged file, and `NotAVault` or `UnsupportedVault` for files it cannot read.
4. **Errors and logs.**
   - `keyring-core` errors that carry the stored bytes (`BadEncoding`, `BadDataFormat`) are turned into fixed texts. No error, log line or `Debug` output of the crate contains a secret, a master password or a key. `InvalidId` does not repeat its input.
   - `OsStore`'s `Debug` shows the service name; `Vault`'s shows the path and the Argon2id settings.
5. **Tests.**
   - Unit tests (`src/tests.rs`, in `pnpm check`): the credential store logic against the mock store, with a wrapper that makes a chosen call fail; the vault in a temporary directory, with cheap Argon2id settings except in one test of the defaults.
   - `tests/int_os_store.rs` (in `pnpm check:int`): the real store under `dev.noiladb.noila.test-<random>`. Each test removes what it wrote and checks, after half a second, that nothing came back; on Windows `cmdkey /list` must show no credential of the test's service. The tests run one at a time. On Linux, a child process with no D-Bus session checks that the store is `Unavailable`.
6. **CI.** The `check:int (ubuntu-22.04)` job installs `gnome-keyring` and runs `pnpm check:int` in its own D-Bus session (`dbus-run-session`), with gnome-keyring started and unlocked there with a throwaway password.
7. **`deny.toml`.** RUSTSEC-2026-0370, -0371 and -0372 are ignored until 2027-03-13, each only for the zbus crates that depend on it, as ADR-0006 point 5 says (KI-22).

## Consequences

- ADR-0006 point 5 is done. ADR-0001 gains the pinned versions, and ADR-0002, ADR-0013 and ADR-0018 get update sections. ARCHITECTURE.md lists the crate and this ADR.
- The app does not use the crate yet, so the release binary does not change. The crates reach `noila.exe` with the first task that stores a password (T2.5). The runtime-dependency gate and the binary size are measured then, and the macOS build compiles the Keychain code for the first time.
- `pnpm check:int` now also needs the operating system's credential store: Credential Manager on Windows, an unlocked Secret Service on Linux. Docker is still needed for the other tests.
- Two writes to the same secret at the same time from two processes are not serialized in the credential store; the last header wins, and the other write's parts stay behind until that secret is written or deleted again. The app writes a secret from one place, so this is not expected to happen.
- Another program that uses Credential Manager at the moment Noila deletes a credential can bring it back (KI-23).
- The vault has no way yet to change its master password or its Argon2id settings; that comes with the UI that uses it.

## What was verified, and what was not

Verified on 2026-12-13, on the maintainer's Windows 11 machine:
- Unit tests: 29 passed, in about 3 s in a debug build, most of it the test of the default settings. They cover:
  - IDs: generated, parsed, and refused without being repeated;
  - round trips at 0, 1, 2,559, 2,560, 2,561, 3,243, 5,120, 5,121 and 65,536 bytes, with every stored value at most 2,560 bytes, and text whose characters are split between parts;
  - 65,537 bytes refused with nothing written;
  - replacing large with small and small with large leaves only the new credentials;
  - delete removes every part;
  - a failed part or header write leaves the old secret and no new credentials;
  - a missing part, a credential that Noila did not write, and bytes that are not UTF-8 are `Damaged`, without their content in the message;
  - the vault: round trips across unlocks, wrong master passwords refused, empty master password refused, an existing file not overwritten, files that are not vaults refused, a flipped bit in any byte after the format version detected (the Argon2id settings by the next check), out-of-range Argon2id settings refused in under a second, two handles and eight threads see each other's writes, a replaced vault detected, and `Debug` without the key;
  - **no plaintext on disk:** after storing four secrets (a password, an API-key-like string, Uzbek and Russian text with an emoji, and a 3,960-byte PEM-shaped test key), the vault file contains none of them, nor 12-byte pieces of them, the IDs or the master password, in UTF-8 or UTF-16; the folder holds only the vault and its empty lock file.
- The default settings: the test that creates and unlocks a vault with them takes 2.85 s in a debug build and about 0.26 s in a release build.
- `int_os_store` against Windows Credential Manager: 5 tests passed three times in a row, and again in `pnpm check:int` (with `int_connect` and `int_harness`), in 4 to 11 s. Afterwards `cmdkey /list` showed no credential whose name contains `dev.noiladb.noila`. The 2,560-byte limit of ADR-0006 was measured again: 2,560 bytes stored, 2,561 refused.
- Windows concurrency, with a probe outside the repository, 30 credentials stored and deleted per thread or process:
  - one thread: none came back;
  - four threads: 8 of 120 deleted credentials were back 2 s later; eight threads: 31 of 240, and 37 in a second run;
  - eight threads with a lock around each call, or around each store-and-delete: none;
  - four processes, one thread each, no lock: 1 to 5 of 30 per process came back, 20 to 50 ms after the delete; a second delete, with nothing else running, removed them;
  - four processes overwriting their own credential 60 times: each read back its last value, also after 3 s.
- Mutation checks, each reverted afterwards:
  1. without `OsStore`'s lock: `calls_from_many_threads_leave_nothing_behind` failed, with 10 deleted secrets back (and 6 parts left in Credential Manager, removed by hand);
  2. without removing the old parts: `replacing_a_secret_leaves_only_the_new_one` failed (8 credentials instead of 4);
  3. without removing the parts of a failed part write, and 4. of a failed header write: the two failure tests failed;
  5. without the replaced-vault check: `a_vault_replaced_by_another_must_be_unlocked_again` failed;
  6. the vault storing its contents unencrypted, with a placeholder tag: `the_vault_file_holds_no_plaintext` failed ("hunter2-database-password" is in the file), and so did the wrong-password test.

Verified afterwards, in CI: `check:int (ubuntu-22.04)` of run 49082820380 (pull request #25, head `b4b2ee9`) ran `int_os_store` against gnome-keyring under `dbus-run-session`: 5 tests passed in 4.43 s, including `without_a_secret_service_the_store_is_unavailable`. Recorded in T2.5.

Not verified:
- macOS: the Keychain code is not compiled anywhere yet, because no macOS build includes the crate.
- Other Secret Service providers (KDE Wallet, KeePassXC), and Linux desktops where the keyring is locked and asks for a password.
- Whether the Linux store works when called from inside a Tokio runtime; the API is blocking and callers are to use `spawn_blocking`.
- The vault on a network drive, where file locks may not work.
