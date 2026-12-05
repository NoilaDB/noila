# Spike T1.6c: self-contained dependencies

Throwaway code for MASTER.md §13 T1.6c: the TLS stack, the source of trusted roots, the keyring backend per platform and the bundled SQLite, with a check that no OpenSSL, native-tls or libdbus is in the dependency tree. The result is ADR-0006. This branch is kept as evidence and is not merged.

## What is here

- `Cargo.toml`: its own workspace (an empty `[workspace]` table), so the repository's workspace and `Cargo.lock` are untouched. Exact versions:
  - TLS: rustls 0.23.48 (features `ring`, `std`, `tls12`, `logging`), rustls-native-certs 0.8.5, tokio-rustls 0.26.6;
  - mysql_async 0.37.1 with `default-rustls-ring` (ADR-0004);
  - reqwest 0.13.5 with `rustls-no-provider` (rustls-platform-verifier 0.7.1, no bundled crypto provider);
  - rusqlite 0.43.0 with `bundled` (libsqlite3-sys 0.40.0, SQLite 3.54.1), as in `crates/storage`;
  - keyring-core 1.1.0 with one store crate per platform: windows-native-keyring-store 1.1.0, zbus-secret-service-keyring-store 1.0.1 (`rt-tokio-crypto-rust`) and apple-native-keyring-store 1.0.3 (`keychain`);
  - rcgen 0.14.10 for the test certificates, and webpki-roots 1.0.12 only to compare root lists;
  - feature `tree` (never built): tauri 2.13.0 with the app's features and tauri-plugin-updater 2.14.1 with its default features, for the tree and cargo-deny checks.
- `src/main.rs`: one binary with subcommands:
  - `certs <dir>`: a test CA and an ECDSA P-256 server certificate for `127.0.0.1` and `localhost`, written to the scratchpad. The test key is never committed.
  - `roots`, `roots-compare`: the operating system's roots through rustls-native-certs (count, time, how many `RootCertStore::add` accepts), compared with webpki-roots by public key.
  - `mysql-tls <port> <dir>`: six root-source cases against a `noila-test` MySQL container, then connect times.
  - `https <dir>`, `get <url>`: reqwest without a provider, then with ring: a local TLS server with the test certificate, the project's updater endpoint, and any URL.
  - `keyring`: Unicode round trip, size limits, delete, read after delete, in the platform store.
  - `sqlite`: version, compile options, JSON, FTS5, R*Tree, and whether SQL can call `load_extension()`.
- `deny.toml`: the repository's `deny.toml` plus two candidate entries (a CDLA-Permissive-2.0 exception for webpki-roots and a ban of webpki-roots with `wrappers = ["mysql_async"]`).
- `results/`: the raw output. Paths, the user name and the name of a machine-local root certificate are replaced with placeholders.

## How it was run

- Windows 11 Pro 10.0.26300, x86_64, Rust 1.100.1, `cargo build --release` in this folder, on 2026-12-04.
- The MySQL case: container `noila-test-t16c-mysql`, label `noila-test`, image `mysql:8` (8.4.10), port bound to 127.0.0.1, server started with the test certificates and `--require-secure-transport=ON`. The random root password was in a scratchpad file and reached the spike by environment variable; it was never printed. The container (with `-v`) and the file were removed afterwards.
- The keyring case stored only test values under the service `dev.noiladb.noila.spike-t1-6c` and deleted the entry.
- The PE import tables were read with a small Python script (no dumpbin on this machine), including delay-load imports.

## Files in `results/`

| File | What |
|---|---|
| `windows-roots.txt` | `roots` and `roots-compare` on Windows |
| `windows-on-demand-root.txt` | Windows fetching a missing root during platform verification, and the store before and after |
| `windows-https.txt` | reqwest: no provider, platform verifier, `tls_certs_merge`, `tls_certs_only`, the updater endpoint |
| `mysql-tls.txt` | the six mysql_async root-source cases and connect times |
| `windows-keyring.txt` | Windows Credential Manager: round trip, size limits, delete |
| `windows-sqlite-and-imports.txt` | the bundled SQLite, and the DLL imports of the spike and of `target/release/noila.exe` built from `main` |
| `trees.txt` | per target: which crates are present, dependents of webpki-roots, rustls features, crates with a `links` key |
| `cargo-deny.txt` | two cargo-deny runs: the wrappers ban firing and passing, and three advisories on the Linux keyring chain |

## Not measured here

- Anything at run time on Linux or macOS: the Secret Service and Keychain round trips, `ldd` or `otool -L` of a binary, the roots rustls-native-certs finds there. Only the dependency trees were resolved for those targets.
- MariaDB: the root handling is in the client, the same code path as MySQL; the TLS modes per server version are T2.3.
- An operating-system root that rustls cannot parse: all 53 Windows roots parsed, so the "one bad root fails every connection" path in mysql_async was not exercised.
- A system proxy, and certificate revocation.
