# ADR-0021: Connection manager: storage, secrets, vault prompt, file dialogs
- Status: accepted
- Date: 2026-12-14

## Context

T2.5 (MASTER.md §13): "Connection manager UI. Create, edit, clone, delete; groups; colors; production flag; "Test connection" with structured errors. AC: component tests; passwords never appear in the storage database (test)."

Rules and decisions this task builds on:
- R6 and §7.8: passwords and private keys live only in the operating system's credential store or the encrypted vault, never in the app database, logs, error messages or the webview.
- §7.6: typed commands with `{ code, message, detail? }` errors and least-privilege capabilities; ADR-0007 for the command list and the bindings.
- ADR-0011: the app database and its migrations; ADR-0020: `noila-secrets` (`OsStore`, `Vault`, `SecretId`); ADR-0019: the MySQL driver, its TLS modes and `MySqlSession::details()`.
- ADR-0010 and ADR-0015: native `<dialog>` modals, because a library modal injects a `<style>` element that the CSP blocks; Radix menus with `modal={false}` for the same reason.

The maintainer decided two questions on 2026-12-13, in a question dialog:
1. "T2.5 ga kirsin (Recommended)": the vault's prompts are part of T2.5. Where there is no credential store, the first saved secret asks for a new master password, and later runs ask to unlock the vault. Changing the master password comes later.
2. "Hammasi (Recommended)": the dialog has every TLS setting of ADR-0019: the mode, a CA file, and a client certificate with its private key, chosen in native open dialogs. The webview gets none of the dialog plugin's commands. Rust reads the client key and stores it in the credential store; the webview never sees it. The database keeps only the paths of the CA file and the certificate.

## Options considered

**Where the settings are stored**
- A JSON document per connection in a key-value table: no migration for new fields, but nothing checks the values.
- **Two tables in the app database, migration 2** (chosen): `connection_groups` and `connections`, with typed columns and `CHECK` constraints for every value (name length, the eight colors, the five TLS modes, port 1 to 65535, 32-hex secret IDs). A row refers to its secrets by `SecretId` only (`password_secret`, `client_key_secret`). An `engine` column (`mysql` for now) leaves room for PostgreSQL (§13, later phases); a row with an engine, color or TLS mode the app does not know is reported as damaged (`CONNECTION_DAMAGED`), not guessed.

**Groups**
- Nested folders: not asked for, and the object tree (T2.8) will hang under the connections.
- **One level of groups** (chosen). Names are unique ignoring case. Deleting a group keeps its connections, outside any group (`ON DELETE SET NULL`).

**Order of secret and row writes**, so that a failure never leaves a secret that no row refers to
- **Chosen rules** (`connections.rs`):
  - a new secret is written before the row that refers to it; if the row write fails, the secret is removed again (the `NewSecrets` guard);
  - a changed secret replaces the stored one under the same ID;
  - a removed secret is deleted before the row stops referring to it;
  - deleting a connection deletes its secrets first;
  - a clone copies each secret under a new ID, so that deleting one connection never removes the other's password.
- The result: no orphaned secret from Noila's own steps. The worst case is a row that refers to a secret that is gone, which reads as "no password", for example when the row write fails after a removal. A changed password whose row write then fails stays changed.

**Which store**
- **Chosen once per run, on first use** (`credentials.rs`): `OsStore::open()`, and the vault in the app data folder (`secrets.vault`) only when it returns `Unavailable`. The webview can ask which one is used (`get_secret_store_status`).
- A command that needs the vault while it is missing or locked fails with `SECRETS_VAULT_MISSING` or `SECRETS_VAULT_LOCKED`. The UI (`withSecrets`) then shows the master-password prompt, creates or unlocks the vault (`create_vault`, `unlock_vault`), and runs the command once more. Cancel shows the original error. The vault stays unlocked until Noila exits. A master password has at least 8 characters, entered twice when it is created.

**The client certificate's private key**
- The webview reads the key file, or gets the file dialog's path and sends it back: the key, or a path that Rust then reads, comes from the webview.
- **Rust opens the dialog, reads and checks the key, and keeps it in memory under a random token** (chosen, `files.rs`). The webview gets the token and the file name. The key is stored in the credential store when the connection is saved, or forgotten on `discard_client_key` (cancel, or another key chosen), or when Noila exits. A key over 64 KiB (`MAX_SECRET_LEN`), one that is not PEM, and an encrypted one are refused when chosen. Test connection can use a chosen key before it is saved.
- The CA file and the client certificate are public: their paths are stored, and the files are read when connecting (ADR-0019).

**Native file dialogs**
- **tauri-plugin-dialog 2.9.0** (chosen), with its default `gtk3` feature, which uses the GTK that Tauri already links on Linux. It brings `rfd` 0.18.0 and `tauri-plugin-fs` 2.8.0 (a library dependency for its path type; the fs plugin is not registered), and `objc2-uniform-type-identifiers` on macOS. `Cargo.lock` gains these four packages and changes no version.
- Only Rust calls it (`choose_certificate_file`, `choose_client_key`). The capability grants no `dialog:` permission; a test compares the capability with the command list in `build.rs`, so a plugin permission there fails `cargo test`.

**Minimum macOS version** (found by the release dry run of pull request #26, run 49212608773: the macOS build compiled, and the runtime-dependency gate refused `UniformTypeIdentifiers.framework`, which `rfd` links through `objc2-uniform-type-identifiers` without weak linking, and which exists since macOS 11)
- Keep Tauri's default of macOS 10.13 and weak-link the framework from `build.rs`: the open dialogs use `setAllowedFileTypes` and would not touch it, but the save dialog would, and nobody can test macOS 10.13 to 10.15.
- **Require macOS 11 or later** (chosen by the maintainer on 2026-12-14, "macOS 11+ (Recommended)"): `bundle.macOS.minimumSystemVersion` is `11.0` in `tauri.conf.json`, so the bundle and the x86_64 build declare it, and `docs/runtime-deps.md` allows the framework. macOS 10.15 has had no security updates since 2022.

**Test connection**
- **`test_connection`** opens a session with the dialog's settings (not the saved ones), with a 15-second connect timeout, and closes it. It returns the server, its version, the TLS version and cipher (`MySqlSession::details()`), and the elapsed milliseconds. A kept password or key is read from the store for the saved connection.
- Errors keep the driver's stable code (`DB_*`), its English message and, when the server sent one, the server's error code (`serverCode`, a new optional field of `CommandError`). The UI translates the code, shows the server's message when it differs, and the server code on its own line.

**UI parts**
- The sidebar lists the groups, then the connections outside any group. A connection shows its color dot and a "PROD" badge (read as "Production connection" by screen readers). Click selects, double-click or F2 edits, Delete asks before deleting; a context menu has Edit, Clone and Delete. A group's menu has "New connection in this group", Rename and Delete.
- The context menu is `@radix-ui/react-context-menu` 2.4.1 (MIT, exact version), with `modal={false}`; it shares `@radix-ui/react-menu` 2.2.1 with the existing dropdown menu, so pnpm adds one package. `components/ui/context-menu.tsx` is adapted from shadcn/ui and listed in `NOTICE`.
- Dialogs (connection, group, delete, vault) are native `<dialog>` elements through a shared `Modal` component.
- Colors: eight named colors (red, orange, yellow, green, teal, blue, purple, pink), stored by name, so that a theme can change their shades.
- Names have at most 100 characters, counted in Unicode code points on both sides, as Rust's `chars()` counts them. A clone is named "<name> (copy)", with the name shortened to stay within the limit.

## Decision

As chosen above. New commands, each with its permission: `list_connections`, `create_connection`, `update_connection`, `clone_connection`, `delete_connection`, `create_connection_group`, `rename_connection_group`, `delete_connection_group`, `test_connection`, `choose_certificate_file`, `choose_client_key`, `discard_client_key`, `get_secret_store_status`, `create_vault`, `unlock_vault`.

A saved password is never sent to the webview: a connection carries `hasPassword` and `hasClientKey` flags, and an edit sends `keep`, `set` or `clear`. A password the user types is in the webview until it is sent to Rust, which wraps it in a `Secret` (wiped when dropped, `Debug` redacted).

## Consequences

- The release binary grows from 16,929,792 to 20,794,368 bytes, the first build with the driver, the secrets crate and the dialog plugin in it.
- The macOS app requires macOS 11 (Big Sur) or later.
- The store is chosen per run. If the credential store is available in one run and not in another, the secrets saved in one are not found in the other (KI-24).
- The connection list has no arrow-key navigation between items yet; Tab moves through them (KI-25).
- The vault's master password cannot be changed, and a forgotten one cannot be recovered (KI-26).
- The log names connections by their ID, a test by its host and port, and a secret that could not be removed by its ID, which is not secret. Secret values are never logged or put in error messages.

## What was verified, and what was not

Verified on 2026-12-13 and 2026-12-14, on the maintainer's Windows 11 machine:
- Storage (`noila-storage`, 41 tests): migration 2 and its schema snapshot `schema/v0002.sql`; a version 2 seed with Uzbek and Russian text and an emoji; groups unique ignoring case; every field round-trips; `CHECK` constraints refuse bad values; deleting a group keeps its connections.
- App (`noila`, 69 tests): the connection service against an in-memory store and a real vault, including:
  - **the acceptance test** `passwords_and_client_keys_never_appear_in_the_app_database`: after create, update, clone and a test with two passwords and a client key, the database file contains none of them, nor any 12-byte piece of them, and no journal is left;
  - a failed row write leaves no secret; an expired key token changes nothing; a certificate and its key go together; keep, set and clear for both secrets; a clone gets its own copies; delete removes the secrets; a locked vault blocks a delete; damaged rows; every TLS mode reaches the driver; driver errors keep their code and server code; the JSON shapes the webview sees;
  - the vault flow: missing, created, locked, wrong master password, unlocked;
  - the capability grants exactly the app's commands plus `core:window:allow-set-theme`.
- UI (Vitest, 24 files, 249 tests in the workspace): the list (groups, colors, badge, collapse, selection, F2, empty and failed states, clone, delete with failure), the group dialog (taken names), the connection dialog (draft shape, validation and focus, keep, change and remove a password, test success and failure with server code, a chosen key sent only as its token and discarded on cancel, certificate and key pairing), the vault prompt and its retry, and the character counts.
- Mutation checks, each reverted afterwards, each failing its test:
  1. the password written into the database name column: the acceptance test failed;
  2. the guard not removing new secrets of a failed row write;
  3. delete keeping the secrets;
  4. a clone sharing the source's secret IDs;
  5. clearing a password without removing the secret;
  6. (UI) cancelling the dialog without discarding the chosen key;
  7. a `dialog:default` permission added to the capability.
- `pnpm check:int`: `int_connect` 4, `int_os_store` 5 and `int_harness` 5 passed; no container left.
- `pnpm tauri build --no-bundle`: exit 0; `node scripts/runtime-deps.mjs`: PASS (29 direct dependencies, all allowed). The release binary, started once, migrated its own app database to schema version 2.

Not verified:
- The dialogs in the running app: the native file dialogs, the master-password prompt, Test connection against a server, and the context menus under the CSP. The agent's shell runs elevated, so the build it starts cannot be controlled; started through File Explorer instead, it would migrate the maintainer's real app database to schema 2, which the installed v0.1.1 refuses (KI-9). Left for the maintainer, or the manual test script of T2.10.
- `test_connection` end to end against a server: the driver's connect is covered by `int_connect`, the command's mapping by unit tests.
- Linux and macOS in the running app: CI compiles and tests on Linux; the macOS release dry run compiled the Keychain code and the dialog plugin (run 49212608773), and the app has not been started on macOS.
- Screen readers and high-contrast themes for the new parts.

## Update in T2.8 (2026-12-14)

The object tree replaces the connection list (ADR-0025). Groups and connections are the tree's first two levels, with the arrow keys, Home and End (KI-25 closed). Click, F2, Delete and the context menus stay as decided here. A double click on a connection no longer edits it: it connects and expands it, by the maintainer's answer "Ulanish ichida (Recommended)". The connection's menu gains Connect or Disconnect, and Refresh.
