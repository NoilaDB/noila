# Architecture

This document explains how Noila's parts fit together. The rules themselves are in [MASTER.md](MASTER.md); where this document and MASTER.md disagree, MASTER.md wins. Decisions and their reasons are in [adr/](adr/).

Status (2026-12-04): this is the design. Nothing is implemented yet; application code starts in Phase 1. Points marked "proposed" are decided in the task named next to them.

## 1. Overview and trust boundaries

Noila is one native desktop process. A Rust core owns everything that touches the outside world: database connections, SSH tunnels, AI providers, secrets, app storage, logs and updates. A webview renders the React user interface. The webview loads from assets embedded in the binary and has no network, file system or shell access. It talks to the Rust core only through typed IPC.

```
 +----------------------------------------------------------------------------+
 |  Noila process                                                             |
 |                                                                            |
 |   Webview: React UI (apps/desktop/src)                                     |
 |   - embedded assets, strict CSP, no network, no file system, no shell      |
 |        |  typed commands, Channels (MASTER.md §7.6)        ^ events,       |
 |        v                                                    | chunks       |
 |   Tauri app crate (apps/desktop/src-tauri)                                 |
 |   - command layer, session manager, IPC type export, updater, logging     |
 |        |                                                                   |
 |        v                                                                   |
 |   Workspace crates: core, driver-mysql, driver-postgres, ssh, secrets,    |
 |                     storage, ai (providers, tools, policy, audit), transfer|
 +--------+----------------+------------------+----------------+-------------+
          |                |                  |                |
          | TLS or SSH     | HTTPS (rustls)   | HTTPS          | local only
          v                v                  v                v
   Database servers   AI endpoints       GitHub Releases   OS credential store,
   (user-configured)  (user-configured)  (update check)    app-data SQLite, log dir
```

Trust boundaries:

| Boundary | What crosses it | Trust |
|---|---|---|
| Webview to Rust core | Typed commands and their results; streamed chunks | The UI is treated as untrusted input to the core. It holds no secrets and cannot reach the network. |
| Core to database servers | SQL and results | Results are untrusted data: they are rendered safely and, for the AI, delimited as data. |
| Core to AI providers | Prompts, schema, allowed data, tool calls | Model output is untrusted. The policy engine decides what runs (R8). |
| Core to GitHub | The update manifest (`latest.json`) and the update artifacts | Artifacts are accepted only with a valid signature from the embedded public key. The manifest itself is not signed: it is treated as untrusted, and its release notes are rendered without raw HTML. |
| Core to the OS | Credentials, files in the app-data and log directories | Trusted, but a compromised user account is out of scope (section 6). |

## 2. Components

The repository layout is MASTER.md §6.

| Component | Responsibility | Key libraries (stack: ADR-0001; licenses: ADR-0002) |
|---|---|---|
| `apps/desktop/src` | React UI: sidebar with connections and object tree, tabbed workspace, AI panel, status bar (MASTER.md §4.1). Since T2.5: the connection list, the connection, group and delete dialogs, and the master-password prompt (ADR-0021). Since T2.8: the object tree, which replaces the connection list (`tree/`), and the workspace's structure and DDL tabs (`workspace/`, ADR-0025). Since T3.2: the data grid, whose wrapper `results/DataGrid.tsx` is the only module that imports Glide Data Grid, its cell renderers (`results/cell-model.ts`) and theme (`results/grid-theme.ts`), and the data tab of a table or view on a tab session of its own (`workspace/DataView.tsx`, ADR-0030) | React, TypeScript, Tailwind, shadcn/ui, Lucide, Zustand, TanStack Query, i18next, CodeMirror 6, data grid (ADR-0005) |
| `apps/desktop/src-tauri` | Tauri app crate: commands, the session manager (§7.2), exporting IPC types, updater wiring, logging setup, capabilities. It contains no engine-specific SQL. Since T2.5: the connection commands and "Test connection" (`connections.rs`), the choice between the credential store and the vault (`credentials.rs`), and the native file dialogs, used only from Rust (`files.rs`, ADR-0021). Since T2.6b: "Test connection" through an SSH tunnel, the app's `known_hosts` file and the host keys that wait for the user's decision (`tunnel.rs`, ADR-0023). Since T2.8: the object tree's commands (`sessions.rs`, ADR-0025) and the WebDriver smoke test (`tests/int_smoke.rs`). Since T2.9: the session manager (`sessions/manager.rs`, ADR-0026): each open connection's SSH tunnel, metadata session and tab sessions, lost sessions and reconnecting, and closing everything when the app quits (`main.rs`). Since T3.1b: running SQL and streaming its results to the webview (`execute.rs`, ADR-0029) and its end-to-end test (`tests/int_execute.rs`). Since T3.2: `browse_table`, which writes a table's SELECT through the dialect and streams it as `execute` does (ADR-0030) | Tauri 2 and its plugins, tauri-specta (ADR-0007), tauri-plugin-dialog (ADR-0021) |
| `crates/core` | Domain types (`ConnectionConfig`, `ServerInfo`, `DbValue`, `DbError`); the `DbDriver`, `DbSession` and `SqlDialect` traits (§7.1). Since T3.3: `Browse`, the data tab's SELECT with its filters, sort and page, built through the dialect, and `TableDescription::row_key` (ADR-0031). Since T3.4: `plan_edits` and `apply_plan`, the staged edits' statements and their transaction (ADR-0032) | async-trait, thiserror |
| `crates/driver-mysql` | MySQL and MariaDB: connect, TLS modes, metadata, streaming execution, cancel, timeouts; behavior is chosen from `ServerInfo` flavor and version. Since T2.3: connecting, `utf8mb4`, `server_info` and the five TLS modes (ADR-0019). Since T2.7: databases, objects of each kind, table descriptions and DDL from `information_schema` and `SHOW CREATE`, in one form for both flavors (`metadata.rs`, ADR-0024). Since T3.1a: `execute_stream` for SQL text and batches, values read from the column metadata, chunks, the row limit and each statement's status (`execute.rs`, `values.rs`, ADR-0028) | `mysql_async` at an upstream commit (ADR-0004, ADR-0019), rustls, `rustls-native-certs` |
| `crates/driver-postgres` | PostgreSQL (v0.7) | `tokio-postgres`, `deadpool-postgres`, rustls |
| `crates/ssh` | SSH tunnels: password and key authentication, `known_hosts` checks, a local forwarder on `127.0.0.1` with an ephemeral port, keepalive (§7.9). Since T2.6a: `Tunnel`, and `KnownHosts`, which reads the app's own file and, read-only, the user's `~/.ssh/known_hosts`, and writes a key only after the user trusts it (ADR-0022) | `russh` with `ring` |
| `crates/secrets` | OS credential store, with an encrypted vault as fallback (§7.8). Since T2.4: `OsStore`, which splits secrets longer than one Windows credential, and `Vault`, one file locked against a second instance (ADR-0020) | `keyring-core` with one store crate per platform (ADR-0006), `argon2`, `chacha20poly1305` |
| `crates/storage` | App SQLite: connections (secret IDs only), settings, query history, AI threads, audit log; forward-only migrations (§7.7). Since T2.5: migration 2, the tables `connection_groups` and `connections` (ADR-0021) | `rusqlite` (`bundled`) |
| `crates/ai` | `LlmProvider` and its adapters; tools (§8.4); the policy engine (`crates/ai/policy`); versioned system prompts (`crates/ai/prompts`); masking; the audit writer | `reqwest` (rustls), `sqlparser` |
| `crates/transfer` | MySQL to PostgreSQL transfer (v0.9) | both drivers |
| `crates/test-support` | Test containers labeled `noila-test` for MySQL 8.0 and 8.4 and MariaDB 10.11 and 11.8, the `noila_fixture` seed, the 1,000,000-row generator, the R3 endpoint check (ADR-0018), servers with test certificates or without TLS (ADR-0019), `tauri-driver` and a minimal W3C WebDriver client for the app's smoke test (`webdriver.rs`, ADR-0025), the servers of the manual test scripts for `pnpm manual:servers` (`manual.rs`, ADR-0027), later `MockProvider`; a development dependency only | `testcontainers`, `rcgen`, `reqwest` (plain HTTP) |

Dependency rules, from MASTER.md:

- Driver crates are the only place for engine-specific SQL (§7.1); T7.3 enforces this with a lint or a test.
- Secrets live only in the OS credential store or the encrypted vault, through `crates/secrets` (R6, §7.8). No other crate stores them.

Decided in T2.1 (ADR-0017):

- `core` depends on no other workspace crate, and a driver crate depends on no workspace crate except `core`.
- The session manager in the app crate opens the SSH tunnel and hands the driver a dial address on `127.0.0.1`, so the driver never knows about SSH. `ConnectionConfig` carries the dial address (`dial`) and the server's host name (`server_host`) separately, so TLS identity checks still use the real server host name through a tunnel.

Proposed rule, decided and recorded in an ADR in T5.1 (AI tools):

- The tools live in `crates/ai` (§6), and the policy engine classifies SQL with the connection's `SqlDialect` from `core`. Executing a tool call goes through an interface implemented by the app layer (section 3.4), so model-facing code cannot reach a database session without passing the policy engine.

## 3. Data flows

### 3.1 Connect

1. The UI calls `connect(connection_id)`.
2. `storage` loads the connection configuration, which contains no secrets.
3. `secrets` resolves the password, key or passphrase by ID.
4. If the connection uses SSH, `ssh` opens the tunnel. It verifies the host key: an unknown key shows its fingerprint and asks once; a changed key blocks.
5. The driver connects with `utf8mb4` and the configured TLS mode, then reads `ServerInfo`: flavor, version and session time zone.
6. The session manager registers a metadata session (§7.2) and returns a session handle and `ServerInfo` to the UI.

Failures come back as structured errors (§7.6).

Since T2.8 (ADR-0025) the object tree runs steps 1 to 6 with `open_connection(id)`: the session manager keeps the session under the connection's ID, and the tree's commands (`list_databases`, `list_objects`, `describe_table`, `get_ddl`) name the connection, not a handle. A command on a connection that is not open fails with `CONNECTION_NOT_OPEN`, and the UI opens it again once.

Since T2.9 (ADR-0026) a session whose connection drops, or whose command gets no answer within 60 seconds, is marked lost: every later command on it fails with `CONNECTION_LOST` without reaching the driver, and the UI offers Reconnect. `reconnect_connection(id)` runs steps 2 to 5 again; nothing that failed is run again by itself (§7.2). `open_tab_session(connection_id)` opens a tab's own session on an open connection, through the connection's tunnel, and returns its ID; Phase 3's data and query tabs use it. When the app quits, every session and tunnel is closed, within 3 seconds.

### 3.2 Query execution and streaming

1. Each tab has its own user session (§7.2). The UI calls `execute(session, sql, options, channel)`.
2. The driver streams rows into a `ResultSink`, which sends chunks (default 1,000 rows) over the Tauri `Channel`.
   - The row limit defaults to 1,000, with "load more", and is configurable.
   - The grid requests windows of rows, so the webview never holds an unbounded result (§7.3).
3. Transport rules (§7.3):
   - integers beyond 2^53 and all decimals travel as strings;
   - binary values travel as their length plus a preview, and the full value is fetched on demand.
4. Cancel goes through a separate command that uses the session's `CancelHandle`. MySQL and MariaDB run `KILL QUERY` from a side connection; PostgreSQL uses its cancel token. Statement timeouts follow §7.4.
5. A dropped connection marks the session dead and offers to reconnect. Statements are never replayed silently.

Since T3.1a (ADR-0028) the MySQL driver does step 2's part: it runs SQL text, which may hold several statements, reads each value by its column's metadata, and passes rows in chunks to the sink, reading the next row only after the sink has taken the chunk. Rows past the row limit are read and dropped, so the statement ends at once; each statement's status is reported when it ends.

Since T3.1b (ADR-0029) the app does steps 1 to 3:
- The `execute` command runs SQL on a tab session, without the 60-second command timeout (`execute.rs`). Its events travel over a `Channel`: started, each result's columns, rows and status, then finished or failed.
- The webview acknowledges each chunk with `acknowledge_rows`. At most 2 chunks are on their way, so a page that falls behind holds back the driver and the server, not the app's memory. A page that takes nothing for 30 seconds ends the execution.
- Cells follow the transport rules as plain JSON values (`execute/cells.rs`). Binary values and geometry travel as their length and a 64-byte preview; the full value is read on demand (`cell_value`, T3.6).
- `src/results/execute.ts` collects the events for the UI. Its `loadMore` runs a SELECT that the app wrote again, and adds the rows after those already held (`skipRows`).

Since T3.2 (ADR-0030) the data tab shows a table's or view's rows:
- It opens a tab session of its own and runs `browse_table`, for which Rust writes `SELECT *` with the dialect's quoting; the webview writes no SQL. The session closes with the tab.
- Since T3.3 (ADR-0031) the request also holds filters, the user's SQL condition, a sort and a page. `noila-core`'s `Browse` builds the WHERE, ORDER BY and LIMIT through `SqlDialect` (literals, pagination, and a check that the condition stays one expression); Rust reads the table's key on the tab session before each page and orders by it after the sort, so each row is on one page.
- The rows go to the data grid: Glide Data Grid behind the `DataGrid` wrapper, which reads each row by its index and shows a loading cell for a row that it does not have (ADR-0005). Each cell is drawn by its type (§7.5): NULL in its own style, numbers on the right, binary values in hex.
- One page comes at a time: 1,000 rows by default, and one more row tells whether another page follows.

### 3.3 Editing data in the grid

1. Edits are staged in the UI and visibly marked.
2. Rust generates the SQL through the dialect and shows it as a preview.
3. Apply runs every staged statement in one transaction. Each statement must affect exactly one row; otherwise the whole Apply rolls back and reports which statement failed (T3.4).
4. Editing requires a primary key or a NOT NULL unique key. Without one, the table is read-only, with an explanation (§7.5).

Since T3.4 (ADR-0032):
- The data tab keeps the edits of its page in the webview (`workspace/edit-model.ts`) and sends them as values with their kinds; `table_editing` says which columns can be set. `noila-core`'s `plan_edits` writes the statements through `SqlDialect`: an update locks its row with `SELECT 1 … FOR UPDATE`, found by its key and by the values that the user saw in the columns that it changes (`<=>`), then updates it; deletes and inserts affect their row directly. Deletes run first, then updates, then inserts.
- `apply_plan` runs them on the tab's session between `START TRANSACTION READ WRITE` and `COMMIT`. A statement that finds or affects another number of rows, warns, or fails rolls everything back, and the outcome names the edit and its statement. A failed rollback or COMMIT closes the tab's session.
- On a production connection, Apply shows the statements and asks first. Closing a tab with staged edits asks too (§7.2).

Since T3.5 (ADR-0033):
- `begin_transaction`, `commit_transaction` and `rollback_transaction` (`transaction.rs`) act on a tab's session. While its transaction is open, Apply sets a savepoint instead of beginning a transaction, a failed Apply goes back to it, and only the user's Commit saves.
- Whether a transaction is open is asked of the server before each Apply and Commit, because the server can end one by itself, as after a deadlock. If it does not agree with the webview, nothing runs.
- The webview keeps each tab's transaction in the tabs store. Closing a tab with an open one asks whether to commit or roll back.

Since T3.6 (ADR-0034):
- `copy_rows` (`copy.rs`) writes the selected cells as values, CSV, TSV, JSON or SQL `INSERT` with `noila-core`'s `copy_text`; the webview puts the text on the clipboard. Values of which the webview holds only the start are read first, by the row's key, and must still have that start and length; otherwise nothing is copied.
- The cell viewer (`workspace/CellViewer.tsx`) shows the selected cell's whole value as text, JSON, a hex dump or an image, and stages edits of text and of bytes as the grid does. `cell_value` reads a cut value on the tab's session.

### 3.4 AI assistant tool call

```
user message
   -> app layer builds the request:
        system prompt from crates/ai/prompts
        + schema and data allowed by the connection's privacy level (MASTER.md §8.6)
        + masking applied in Rust
   -> LlmProvider.chat_stream (HTTPS from Rust; the key never reaches the webview)
   -> the model proposes a tool call, for example run_query("...")
   -> policy engine: parse with sqlparser in the connection's dialect
        -> class: Read | Write | Ddl | Dcl | Destructive | Unknown
           (a parse failure is Unknown and is treated as Write; multi-statement input takes the most dangerous class)
   -> mode rules (MASTER.md §8.2): run | ask for confirmation | refuse
        -> confirmation dialog: exact SQL, class, connection and database, estimated affected rows, risk notes
   -> execution:
        reads inside START TRANSACTION READ ONLY (or a PostgreSQL read-only transaction), with a statement timeout
        row cap (default 200) and byte cap on what is returned to the model
   -> result -> masking -> delimited as untrusted data -> back to the model
   -> exactly one audit row for every executed tool call (§8.7)
```

Invariants (R8):
- The model never decides what may run.
- Destructive statements always need confirmation, in every mode.
- AUTO mode is unavailable on connections tagged as production.
- Only the user changes the mode, in the UI. The model has no tool that changes the mode, the limits or the privacy settings.

### 3.5 Update check

1. Shortly after startup and once a day (unless the user turned this off), or on "Check for updates", the core fetches `latest.json` from the GitHub endpoint.
2. If a newer version exists, the UI shows its version, date and sanitized release notes.
3. After the user clicks, the core downloads the artifact, verifies its signature against the embedded public key, installs it and restarts.
4. A failed verification aborts the update and is logged (ADR-0003).

Since T1.9 (ADR-0015): the UI's timers start the automatic checks, the core's `updater::is_update` decides which release is newer, and each signature must also name its version (`requireSignedVersion`).

## 4. IPC contract (MASTER.md §7.6)

- **Typed commands.** Every command is a typed Tauri command. Its TypeScript wrapper and types are generated from the Rust code by tauri-specta (ADR-0007), never written by hand a second time. A test fails when the committed bindings differ from a fresh export.
  - One list of commands, in `apps/desktop/src-tauri/src/ipc.rs`, gives both the command handler and the bindings. A new command also needs its entry in `build.rs` and a permission in a capability.
  - `pnpm ipc:bindings` writes the bindings to `apps/desktop/src/ipc/bindings.ts`, which is committed. The app never writes them at start-up.
  - The UI calls `commands.<name>()` from that file and checks each rejection with `isCommandError` (`apps/desktop/src/ipc/command-error.ts`), because a refusal by Tauri rejects with a plain string.
- **Structured errors.** Errors have the shape `{ code, message, detail?, serverCode?, position? }`; never a bare string. Error messages never contain secrets.
- **Streaming.** Large results use Tauri `Channel`s in chunks (section 3.2).
- **Least privilege.** The webview is granted only the plugin permissions it needs:
  - native open and save dialogs;
  - window-state persistence;
  - logging.

  The updater and opening links in the system browser are Noila's own commands, not plugin permissions (ADR-0015): `check_for_update`, `install_update` (which also restarts the app), the two settings commands, and `open_external_link`, which opens only https URLs. It gets no shell access, and no file access beyond the dialogs.
- **Strict CSP.** No remote scripts and no network access from the webview. All network I/O happens in Rust.
- **Secrets.** A secret crosses IPC once, from the UI to the command that stores it in `crates/secrets`. Reads return only whether a secret is set, never its value. The same applies to AI provider keys (T5.3).
- **Sanitized Markdown.** Markdown shown in the UI (AI output, release notes) is rendered without raw HTML. Links open in the system browser.
- **Native feel (§4.1).** No HTTP server and no port serves the UI. The browser context menu, reload, back and forward, zoom shortcuts and drag-and-drop navigation are disabled. The app provides its own context menus and keyboard shortcuts.

## 5. Storage, secrets, logs and network

- **App storage:** one SQLite file, `noila.sqlite3`, in the OS app-data directory, opened at start-up. Migrations are forward-only and tested from every earlier schema version; a newer or foreign file is refused without being changed (ADR-0011). Secrets are referenced by ID only (§7.7).
- **Secrets:** the OS credential store comes first: Windows Credential Manager, macOS Keychain, or Secret Service on Linux through a pure-Rust backend. If none is available, an encrypted vault is used (Argon2id and XChaCha20-Poly1305), unlocked by a master password. There is never a plaintext fallback (§7.8).
- **Logs:** `tracing` events go through `tauri-plugin-log` to `noila.log` in the OS log directory, rotated at 5 MB with five files kept. A formatter removes secrets from every line. Release builds log info and above; SQL text is logged only at debug level, and never with parameter values that could be credentials (§7.10, ADR-0012). The status bar's help menu opens the log folder.
- **Network:** the app connects only to the databases the user configured, the AI endpoints the user configured, and the GitHub update endpoint. There is no telemetry (R6).
- **Listeners:** the only listener is the SSH tunnel forwarder: `127.0.0.1`, an ephemeral port, closed with its session (§4.1).

## 6. Threat model summary

Assets:
- database credentials and SSH keys;
- AI provider keys;
- database contents;
- the integrity of the user's databases;
- the integrity of the installed application;
- the user's control over what is sent to AI providers.

| Threat | Main mitigations | Spec |
|---|---|---|
| Hostile content in a database (rows, comments, identifiers) injects script into the webview | UI rendering without raw HTML; sanitized Markdown; strict CSP; the webview has no network, file or shell capability | §7.6 |
| Prompt injection through database content or tool results; malicious or wrong model output | The policy engine decides, not the model. Parse failures count as writes. Destructive statements are always confirmed. AUTO is blocked on production. No tools change modes or limits. Reads run in read-only transactions, so the database also refuses writes. An injection test suite (T6.2) covers this. | R8, §8.3, §8.5 |
| Sensitive data sent to an AI provider | Per-connection privacy level; column masking in Rust before any provider call, with tests proving masked values never leave; a "local provider only" flag; a preview of what will be sent | §8.6 |
| Secrets read from a lost or stolen machine | Secrets live only in the OS credential store or the encrypted vault (Argon2id with 64 MiB and 3 passes, XChaCha20-Poly1305; ADR-0020); never in SQLite, config files or logs | R6, §7.8, T2.4 |
| Secrets leaking through logs, errors, IPC or the webview | Log redaction; structured errors without secrets; keys never sent to the webview; no crash upload; a secret-leak scan in T6.4 | R6, §7.10 |
| Network attacker between the app and a database, AI endpoint or GitHub | rustls with verifying TLS modes: the operating system's roots plus the connection's CA file, no bundled root list, and settings that do not fit together refused (ADR-0019); SSH host key verification (an unknown key asks once, a changed key blocks); HTTPS for AI and updates | §7.9, T2.3, T2.6 |
| A forged or malicious update | Signed update artifacts verified with the embedded public key; the private key exists only offline and in a protected CI environment; drafts are tested before publishing | §9.2, §9.3 |
| A compromised dependency or CI action | `cargo deny` (advisories, licenses, bans) and the JavaScript license checker; committed lock files; actions pinned by SHA; minimal CI permissions | R2, §9.3 |
| The user damages a production database by mistake | Production tag and banner; confirmations; staged edits with an SQL preview; one-transaction Apply with one-row checks; no silent replay after a reconnect | §4.1, §7.2, §8.2, T3.4 |
| Development or tests touch a real database | Tests connect only to `noila-test` containers; `ensure_harness_endpoint` refuses any endpoint that is not a running test container of the same process, and proves the port reaches it | R3, T2.2 (ADR-0018) |
| Another local process abuses a listening port | No UI server; only the SSH forwarder, on `127.0.0.1` with an ephemeral port, closed with its session | §4.1, §7.9 |

Out of scope:
- an attacker who controls the user's OS account or has administrator rights;
- vulnerabilities in database servers, AI providers or the operating system themselves.

Residual risks:
- A malicious database server can send unexpected protocol data. It is handled by memory-safe Rust drivers and by streaming limits, but not otherwise sandboxed.
- Model output can mislead the user in its text, even when the policy engine holds.

The full security model is written in T6.4 (`docs/SECURITY-MODEL.md`).

## 7. Platform notes

| Platform | Webview | Installer | Credential store | Notes |
|---|---|---|---|---|
| Windows 11 (first) | WebView2 (built in; the installer embeds the bootstrapper) | NSIS, per-user | Windows Credential Manager | C runtime statically linked (to verify, §9.1) |
| Linux | WebKitGTK (system library; licensing question in ADR-0002) | AppImage (primary), .deb, .rpm | Secret Service through a pure-Rust backend; vault fallback | Built on `ubuntu-22.04` for a low glibc floor |
| macOS | WKWebView | Universal .dmg (arm64 and x86_64) | Keychain | Best effort; unsigned until the maintainer provides Apple credentials |

The runtime-dependency gate (T1.8) checks every built binary against the allowlist in `docs/runtime-deps.md`.

## 8. Decision records

| ADR | Subject | Status |
|---|---|---|
| [0001](adr/0001-stack.md) | Technology stack | accepted |
| [0002](adr/0002-licenses.md) | Licenses | accepted |
| [0003](adr/0003-updater-and-release.md) | Updater and release process | accepted |
| [0004](adr/0004-mysql-driver.md) | MySQL and MariaDB driver: `mysql_async`, with a license exception for `webpki-roots` | accepted (spike T1.6a) |
| [0005](adr/0005-data-grid.md) | Data grid: Glide Data Grid 6.0.4-alpha24 | accepted (spike T1.6b) |
| [0006](adr/0006-self-contained-dependencies.md) | Self-contained dependencies: rustls with `ring`, OS roots, `keyring-core` stores, bundled SQLite | accepted (spike T1.6c) |
| [0007](adr/0007-ipc-type-generation.md) | IPC type generation: tauri-specta with specta (release candidates) | accepted (spike T1.6d) |
| [0008](adr/0008-workspace-skeleton.md) | Workspace skeleton conventions | accepted |
| [0009](adr/0009-tooling.md) | Tooling, checks and license exceptions | accepted |
| [0010](adr/0010-ui-shell.md) | UI shell: layout, themes, preferences, native feel | accepted |
| [0011](adr/0011-storage.md) | App database and migrations | accepted |
| [0012](adr/0012-logging.md) | Log file, redaction and the first IPC command | accepted |
| [0013](adr/0013-ci.md) | CI: `pnpm check` on Windows and Linux, the changelog gate, required checks | accepted |
| [0014](adr/0014-release-pipeline.md) | Release pipeline: installers, signatures, draft release, runtime-dependency gate | accepted |
| [0015](adr/0015-updater-ui.md) | In-app updater: commands, version rule, dialog, release notes, links | accepted |
| [0016](adr/0016-phase-close.md) | Phase 1 close: release:prepare, the v0.1 test script, install instructions, code signing policy | accepted |
| [0017](adr/0017-core-crate-and-driver-traits.md) | Core crate and driver traits | accepted |
| [0018](adr/0018-test-harness.md) | Test harness: `noila-test` containers, the seed, `pnpm check:int` | accepted |
| [0019](adr/0019-mysql-connect-and-tls.md) | MySQL driver: connecting and TLS, `mysql_async` at an upstream commit | accepted |
| [0020](adr/0020-secrets.md) | Secrets: the credential store, split long secrets, and the encrypted vault | accepted |
| [0021](adr/0021-connection-manager.md) | Connection manager: storage, secret order, the vault prompt, file dialogs | accepted |
| [0022](adr/0022-ssh-tunnels.md) | SSH tunnels: the `ssh` crate, `known_hosts` checks and the test server | accepted |
| [0023](adr/0023-ssh-in-the-app.md) | SSH tunnels in the app: settings, secrets, the host key prompt and "Test connection" | accepted |
| [0024](adr/0024-metadata.md) | Metadata: databases, objects, table descriptions and DDL on MySQL and MariaDB | accepted |
| [0025](adr/0025-object-tree.md) | Object tree: metadata sessions, the tree, structure and DDL tabs, and the WebDriver smoke test | accepted |
| [0026](adr/0026-session-manager.md) | Session manager: metadata and tab sessions, lost connections, reconnect, and closing at exit | accepted |
| [0027](adr/0027-phase-2-close.md) | Phase 2 close: the manual test servers and the v0.2 test script | accepted |
| [0028](adr/0028-driver-streaming.md) | Streamed execution in the MySQL driver: values, chunks, the row limit and each statement's status | accepted |
| [0029](adr/0029-app-streaming.md) | Streaming results to the webview: the `execute` command, credits, "load more" and the transport rules | accepted |
| [0030](adr/0030-data-grid-component.md) | The data grid component and the data tab: the wrapper, cell renderers, NULL, the theme, `browse_table` | accepted |
| [0031](adr/0031-sort-filter-paginate.md) | Sorting, filtering and paging the data tab: `Browse` in `noila-core`, the dialect's literals and condition check, the row key | accepted |
| [0032](adr/0032-staged-edits.md) | Editing a table's rows: staged edits, the lock-then-update plan, one transaction, rollback reports, the cell editor | accepted |
| [0033](adr/0033-manual-transactions.md) | Manual transactions in a tab: Begin, Commit and Rollback, a savepoint for each Apply, the transaction's state from the server, and the question before closing | accepted |
| [0034](adr/0034-copy-and-cell-viewer.md) | Copying cells as values, CSV, TSV, JSON and SQL, written in Rust; reading cut binary values by key; the cell viewer and its edits | accepted |
| [0035](adr/0035-performance-benchmark.md) | How the performance budgets are measured: `pnpm perf` on a release build | accepted |
| [0036](adr/0036-phase-3-close.md) | Phase 3 close: a shorter manual test script, and the data and commands that it needs | accepted |

New ADRs use the [template](adr/0000-template.md).
