# ADR-0006: Self-contained dependencies: TLS, credentials, SQLite
- Status: accepted
- Date: 2026-12-05

## Context

MASTER.md §13 T1.6c: "Self-contained dependencies: TLS stack, keyring backend on Linux, bundled SQLite; confirm no OpenSSL in the tree". Its AC asks this ADR to state what was measured and what was not.

What the spec and earlier ADRs require:
- R5: nothing a user must install separately; no OpenSSL, no native-tls, no libmysqlclient. §5: rustls everywhere with the `ring` provider preferred, `rusqlite` with `bundled`, and `keyring` with a pure-Rust Secret Service backend on Linux, not libdbus.
- §7.8: secrets go to the OS credential store first, then to an encrypted vault, never to plaintext.
- ADR-0001 left two rows open for this spike: the source of trusted root certificates, and the keyring backend.
- ADR-0004 point 3: `mysql_async` turns off its bundled root list (`webpki-roots`) and gets the operating system's roots instead. How they are read was left to T1.6c and T2.3.
- ADR-0002: `webpki-roots` (CDLA-Permissive-2.0) is allowed for `mysql_async` only.

## How it was measured

- Spike code on the branch `spike/T1.6c-self-contained`, pushed to GitHub and not merged: `spikes/t1-6c-self-contained/`, with the raw output in `results/`. It is its own Cargo workspace, so the repository's `Cargo.lock` did not change.
- Exact versions:
  - TLS: rustls 0.23.48 with `ring` (no other provider), rustls-native-certs 0.8.5, rustls-platform-verifier 0.7.1;
  - mysql_async 0.37.1 with `default-rustls-ring`;
  - reqwest 0.13.5 with `rustls-no-provider`;
  - rusqlite 0.43.0 with `bundled` (SQLite 3.54.1);
  - keyring-core 1.1.0 with windows-native-keyring-store 1.1.0, zbus-secret-service-keyring-store 1.0.1 (`rt-tokio-crypto-rust`) and apple-native-keyring-store 1.0.3 (`keychain`);
  - for the tree checks only: tauri 2.13.0 with the app's features, and tauri-plugin-updater 2.14.1 with its default features (`rustls-tls`, `system-proxy`, `zip`).
- Run on the maintainer's Windows 11 machine (10.0.26300, x86_64, Rust 1.100.1, release build) on 2026-12-04.
- MySQL: a `noila-test` container (`mysql:8`, 8.4.10) on 127.0.0.1 with a test CA and server certificate from the spike, and `--require-secure-transport=ON`. The container and its password file were removed afterwards.
- Keyring: only test values under the service `dev.noiladb.noila.spike-t1-6c`; the entry was deleted.
- `cargo tree` and `cargo metadata` for the four targets in `deny.toml`. `cargo deny` with the repository's policy plus two candidate entries for `webpki-roots`.

## Results

**Trusted roots**

| Check | Result |
|---|---|
| rustls-native-certs on Windows | 52 roots in 4 ms, no errors; all pass `RootCertStore::add`; 60 KB of DER |
| Compared with `webpki-roots` (112 roots) | 30 in both; 82 Mozilla roots are not in this machine's store (for example Amazon Root CA 1 and ISRG Root X2; ISRG Root X1 and DigiCert Global Root G2 are); 21 store roots are not in the Mozilla list (for example Microsoft roots, older DigiCert, VeriSign and Entrust roots, and a machine-local root) |
| A server whose root is not in the store (Amazon's test site for Amazon Root CA 1), through reqwest and the platform verifier | HTTP 200 in 1.7 s. Windows fetched the root while verifying and added it to the store: 53 roots afterwards. rustls-native-certs only reads the store, so before that fetch it could not have trusted this server. |

**MySQL 8.4 with a test CA, through mysql_async**

| Roots passed, bundled list off unless stated | Result |
|---|---|
| OS roots only | `UnknownIssuer`, as expected |
| OS roots + test CA, as DER buffers | TLS 1.3, `TLS_AES_256_GCM_SHA384` |
| Bundled list on, no test CA (control) | `UnknownIssuer` |
| Test CA only, as a buffer or as a file path | TLS 1.3 |
| Connect time, 5 runs each | 2.8 to 3.3 ms with 53 OS roots + CA; 2.7 to 3.1 ms with the CA only |

- mysql_async parses every root again on each connection and calls `root_store.add(cert)?` for each, so one root that rustls cannot parse fails every connection. On this machine every root parsed, so that path was not exercised.
- `SslOpts::with_root_certs` takes `Vec<PathOrBuf>`, but 0.37.1 does not export `PathOrBuf`; values are built with `From<Vec<u8>>` and `From<PathBuf>`.

**Crypto provider and HTTPS**

| Check | Result |
|---|---|
| reqwest (`rustls-no-provider`): build a client before a provider is installed | Panics: "No rustls crypto provider is configured" |
| mysql_async: connect before a provider is installed | Works. rustls's `ClientConfig::builder()` installs `ring` as the process default, because it is the only provider feature in the tree. With a second provider feature it would panic instead. |
| `rustls::crypto::ring::default_provider()` | Deprecated since rustls 0.23.48: "no support for post-quantum algorithms". It still works; calling it needs `#[expect(deprecated)]` under clippy `-D warnings`. |
| reqwest with the platform verifier: local server with the test certificate | `UnknownIssuer` without extra roots; HTTP 200 with the test CA through `tls_certs_merge` (platform verifier plus the CA) or `tls_certs_only` |
| The updater endpoint (`https://github.com/noiladb/noila/releases/latest/download/latest.json`) | HTTP 404 in 0.75 s: TLS verified, no release yet |

**Credentials (Windows Credential Manager)**

| Check | Result |
|---|---|
| Unicode password (Uzbek Latin, Cyrillic, emoji) | Read back equal; set 4.2 ms, read 1.2 ms |
| Password length | 1,280 characters stored; 1,281 refused: the store encodes passwords as UTF-16 and the limit is 2,560 bytes |
| Secret (bytes) length | 2,560 bytes stored; 2,561 refused |
| Delete, then read | Deleted in 0.2 ms; the read gives `NoEntry` |

**SQLite and the Windows binaries**

| Check | Result |
|---|---|
| Bundled SQLite | 3.54.1, compiled with MSVC, `THREADSAFE=1`; JSON, FTS5 and R*Tree work; `ENABLE_LOAD_EXTENSION` is compiled in, but `SELECT load_extension(...)` is refused ("not authorized"). The full list of 51 compile options is in the spike results. |
| `target/release/noila.exe` (from `main`, which already has `crates/storage`) | Contains SQLite 3.54.1. Imports only Windows system DLLs: no `sqlite3.dll`, no OpenSSL, no `VCRUNTIME140.dll`. |
| The spike binary (a plain Cargo binary) | Also imports `VCRUNTIME140.dll`, the Visual C++ runtime that a clean Windows may not have. The app avoids it because `tauri-build` links the VC runtime statically by default (`build.windows.staticVCRuntime`). |

**Dependency trees (all four targets)**

| Check | Result |
|---|---|
| openssl, openssl-sys, openssl-src, native-tls, libdbus-sys, dbus, mysqlclient-sys | Absent |
| aws-lc-rs, aws-lc-sys | Absent. rustls has only the features `ring`, `std`, `tls12`, `logging` and `log`. |
| webpki-roots | Present only as a dependency of mysql_async (and of the spike itself, for the comparison) |
| webpki-root-certs | Absent (rustls-platform-verifier uses it only on wasm32) |
| Crates with a `links` key | libsqlite3-sys and ring (both compile bundled C code), tauri and the updater plugin (build metadata only); on Linux also the GTK and WebKitGTK `-sys` crates (the platform webview, ADR-0009); on macOS objc2-exception-helper |
| zbus | Linux only, 5.19.0, through the Secret Service store |

**cargo deny**

| Check | Result |
|---|---|
| Licenses | Pass, with the CDLA-Permissive-2.0 exception for `webpki-roots` (ADR-0004). All the new crates are MIT and/or Apache-2.0. |
| A ban on `webpki-roots` with `wrappers = ["mysql_async"]` | Fails while another crate (the spike) depends on it; passes when only mysql_async does |
| Advisories | Fail on Linux: zvariant 5.15.1, zbus_names 4.3.5 and zvariant_derive 5.15.1 are unmaintained (RUSTSEC-2026-0370, -0371, -0372). They were merged into zbus 6. zbus-secret-service-keyring-store 1.0.1 is the latest release and still uses secret-service 5 and zbus 5; its main branch has not moved either (checked on 2026-12-04). |

## Options considered

**Roots for MySQL.** The maintainer was asked, because Windows keeps only part of its trusted roots locally:
1. **OS roots plus the connection's CA file, bundled list off** (chosen). This keeps ADR-0004. A public-CA server whose root Windows has not fetched yet fails with `UnknownIssuer`, and the user adds the CA file. Most cloud MySQL services give their own CA file anyway.
2. **OS roots plus the bundled list.** More servers work with no setup, but this trusts roots that the operating system may have removed or distrusted, and it changes ADR-0004.
3. **The platform verifier inside mysql_async.** Not possible: 0.37.1 has no hook for our own verifier or rustls configuration (also found in ADR-0004). A patch or an upstream change would be needed.

**Linux credential store.** The maintainer was asked, because `cargo deny` fails:
1. **zbus-secret-service-keyring-store with advisory ignore entries until it moves to zbus 6** (chosen).
2. **Our own keyring-core store on secret-service 6.0.0** (zbus 6, no advisories). More code to own and test.
3. **dbus-secret-service-keyring-store.** Not allowed: it binds the system libdbus. **linux-keyutils-keyring-store** keeps secrets only until reboot, so it cannot be the main store.

**The `keyring` crate or `keyring-core`.** `keyring` 4.2.0 is a sample wrapper around keyring-core and the store crates. Its own documentation says applications that choose their stores should use keyring-core and the store crates directly. Its `v1` feature uses the Secret Service store with zbus's default runtime, which adds a second async runtime next to Tokio. Chosen: keyring-core and the store crates (a small, reversible decision taken here).

## Decision

The maintainer chose both options in a question dialog on 2026-12-05: "OS roots + CA file (Recommended)" and "Ignore until zbus 6 (Recommended)". They also chose to record the Linux run-time check as not measured ("No, mark not measured (Recommended)").

1. **One TLS stack: rustls with `ring` only.**
   - MySQL and MariaDB: mysql_async with `default-rustls-ring` (ADR-0004).
   - HTTPS for AI providers and the updater: reqwest with `rustls-no-provider`, which brings rustls-platform-verifier. tauri-plugin-updater keeps its default `rustls-tls` feature; `native-tls` stays off.
   - No crate may enable aws-lc-rs or another provider. `deny.toml` already bans OpenSSL and native-tls; the task that adds the first TLS crate also bans `aws-lc-rs` and `aws-lc-sys` there.
2. **The app installs the `ring` provider once, at startup, before anything uses TLS.**
   - It calls `rustls::crypto::ring::default_provider().install_default()`. While rustls marks that function deprecated, the call site has `#[expect(deprecated)]` and a comment pointing to this ADR.
   - A test checks that a default provider exists after startup. Without it, reqwest panics, and mysql_async depends on there being one provider feature.
3. **Trusted roots.**
   - HTTPS: the platform verifier, so the operating system decides, including Windows' on-demand root download. A task that needs extra roots adds them with `tls_certs_merge`.
   - MySQL and MariaDB, when the mode checks certificates without a CA file: the operating system's roots read with rustls-native-certs, plus the connection's CA file when it has one; the bundled list stays off.
     - The roots are read once and reused.
     - Each root is checked with `RootCertStore::add` before it is passed on, so one bad root cannot fail every connection. Load errors and skipped roots are logged as counts, never as certificate contents.
     - `UnknownIssuer` with system roots produces an error that tells the user to add the server's CA file.
   - T2.3 implements and tests this for every TLS mode.
4. **Guarding `webpki-roots`.** The task that adds mysql_async adds two `deny.toml` entries: the license exception from ADR-0004, and a ban on `webpki-roots` with `wrappers = ["mysql_async"]`. Then no other crate can bring in the bundled list without failing `pnpm check`.
5. **Credentials: keyring-core and one store per platform**, added in T2.4:
   - Windows: windows-native-keyring-store;
   - Linux: zbus-secret-service-keyring-store with `rt-tokio-crypto-rust`, never a `crypto-openssl` feature;
   - macOS: apple-native-keyring-store with `keychain`.
   - Linux advisories: T2.4 first checks for a release of the store on zbus 6 and uses it if there is one. Otherwise it adds ignore entries for RUSTSEC-2026-0370, -0371 and -0372, each with a reason and an expiry date, and a `KNOWN_ISSUES.md` entry, as `deny.toml` requires.
   - Size: one credential holds at most 2,560 bytes on Windows (1,280 UTF-16 code units for a password). T2.4 decides how larger secrets, such as SSH private keys (§7.9), are stored, and tests the limit.
   - When no store is available (for example Linux without a Secret Service), the encrypted vault is used (§7.8, T2.4).
6. **SQLite stays bundled** (ADR-0011). Extension loading is compiled in but off, as measured. Noila never turns it on, so SQL cannot load a library.
7. **The Visual C++ runtime stays statically linked.** `build.windows.staticVCRuntime` keeps its default (`true`). The DLL imports of `noila.exe` are checked again when installers are built (T1.8).
8. **`ring` stays the provider despite the deprecation** (§5, ADR-0001). With `ring`, rustls offers no post-quantum key exchange. A change of provider would be a new ADR, for example if rustls removes `ring` or post-quantum key exchange becomes a requirement.

## Consequences

- ADR-0001: the TLS row (root source) and the credentials row are decided by this ADR. ADR-0002 gets an update. ADR-0004's point 3 is now measured, with the details in point 3 above.
- No dependency changes on `main` now. `deny.toml` changes in the task that adds mysql_async (point 4) and in T2.4 (point 5). `NOTICE` gets the `webpki-roots` entry in the mysql_async task (ADR-0004).
- T2.3 carries point 3, T2.4 carries point 5, and the first task that uses TLS carries point 2.
- On Windows, a MySQL server with a public certificate may need its CA file until Windows has fetched the root. This is a documented limit, not a bug. If users hit it often, option 2 or 3 for roots can be reopened in a new ADR.

## What was verified, and what was not

Verified on 2026-12-04, with the results above:
- on Windows 11: rustls-native-certs, a root fetched on demand, the six mysql_async cases against MySQL 8.4.10, reqwest with the platform verifier, the updater endpoint, Credential Manager limits, the bundled SQLite, and the DLL imports of the spike and of `noila.exe`; the `load_extension` check on 2026-12-05;
- for all four targets: the dependency trees, crates with a `links` key, and `cargo deny`.

Not verified:
- anything at run time on Linux or macOS: the Secret Service and Keychain round trips, `ldd` or `otool -L` of a binary, and the roots rustls-native-certs finds there. The maintainer chose to leave this to the Linux CI job (T1.7) and the tests of T2.4;
- the Secret Service store with Tokio, and its behavior when no Secret Service is running;
- size limits of the Linux and macOS stores;
- MariaDB, client certificates, and the TLS modes per server version (T2.3);
- an operating-system root that rustls cannot parse;
- tauri-plugin-updater making a request (only reqwest was measured), system proxies, and certificate revocation;
- Windows machines that block the automatic root download, such as some company networks;
- the size the TLS crates add to the release binary.

## Update in T1.9 (2026-12-07)

T1.9 is the first task that makes TLS connections, through tauri-plugin-updater. As points 1 and 2 of the decision asked (ADR-0015):
- `tls::install_crypto_provider` installs rustls's `ring` provider first in `main`, with `#[expect(deprecated)]`, and a unit test checks that the process default is `ring`'s;
- `deny.toml` bans `aws-lc-rs` and `aws-lc-sys`; `cargo tree --target all` shows neither;
- the app's direct `rustls` dependency is pinned at 0.23.48 with only the `ring` and `std` features.

Verified on Windows 11: a release build started through File Explorer made its automatic update check 10.7 seconds after start-up; the TLS connection to GitHub worked, and the endpoint's error status (no release yet) was logged as `UPDATE_CHECK_FAILED`. This closes the item "tauri-plugin-updater making a request" in the list below, for Windows; system proxies and revocation stay unverified.

## Update in T2.3 (2026-12-12)

T2.3 carries out points 3 and 4 (ADR-0019):
- The operating system's roots are read once per process with `rustls-native-certs`, each checked with `RootCertStore::add`, and only counts are logged. An unknown issuer in verify-CA or verify-identity tells the user to add the CA file, or to check it.
- Preferred and required get the operating system's roots too, although they accept any certificate: `mysql_async` builds its verifier in every TLS mode and refuses an empty root store. Without any root, a TLS connection fails before it starts.
- `deny.toml` bans `webpki-roots` except through `mysql_async`.
- On Linux, `rustls-native-certs` found usable roots on the CI runner (Ubuntu 22.04): the driver's TLS tests passed there, and without roots they fail before connecting (ADR-0019).
- Not verified: the roots on macOS and on other Linux distributions, and a server whose certificate is trusted only through them.

## Update in T2.4 (2026-12-13)

T2.4 carries out point 5 (ADR-0020):
- The store crates are added as point 5 says, each only on its platform and without default features.
- `zbus-secret-service-keyring-store` 1.0.1 is still the latest release, on zbus 5 (checked on 2026-12-13). `deny.toml` ignores RUSTSEC-2026-0370, -0371 and -0372 until 2027-03-13, each only for the zbus crates that depend on it; KNOWN_ISSUES.md KI-22.
- Size, by the maintainer's choice on 2026-12-13 ("Bo'laklarga bo'lish (Recommended)"): a secret of up to 64 KiB is split into credentials of at most 2,560 bytes, on every platform. The limit was measured again: 2,560 bytes stored, 2,561 refused.
- The encrypted vault is `noila_secrets::Vault`: Argon2id (64 MiB, 3 passes) and XChaCha20-Poly1305.
- Found while testing: Windows Credential Manager does not keep the order of calls made at the same time, so the crate makes its calls one at a time (ADR-0020, KI-23).
