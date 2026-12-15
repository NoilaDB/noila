# ADR-0025: Object tree: metadata sessions, the tree, structure and DDL tabs, and the WebDriver smoke test
- Status: accepted
- Date: 2026-12-14

## Context

T2.8 (MASTER.md §13) is the object tree UI: lazy loading, refresh, filter, and a context menu with open, copy name and show DDL. Its acceptance criteria are component tests with a mocked IPC layer, and a WebDriver smoke test that opens a table from the tree.

What existed before:
- T2.5 (ADR-0021) put the saved connections in the sidebar as buttons in nested lists. They had no arrow keys (KI-25), and a double click edited a connection.
- T2.7 (ADR-0024) gave the driver its four metadata operations, which no command used yet.
- No command kept a connection open: "Test connection" connects and closes again (ADR-0021, ADR-0023).
- T2.9 is the session manager of §7.2: a metadata session and one session per tab, reconnect, and clean shutdown.

So T2.8 needs some way to keep a connection open, but not all of T2.9.

The repository had no WebDriver test. On Windows, Tauri's WebDriver support is `tauri-driver` in front of Microsoft Edge WebDriver, whose version must match the installed WebView2 Runtime. On Linux it is `WebKitWebDriver`. macOS has no WebDriver for its webview.

The maintainer answered three questions before work started (2026-12-14):
1. Where the WebDriver tools come from: "Repo ichiga (Recommended)". A script installs them inside the repository's ignored `target/webdriver`, and nothing is installed system-wide. Edge WebDriver is downloaded from Microsoft at the WebView2 Runtime's version. On CI Linux, the distribution's `webkit2gtk-driver` and `xvfb` are used.
2. The tree's shape: "Ulanish ichida (Recommended)". There is one tree, and a connection expands into its databases, folders and objects. Enter or a double click connects; editing moves to F2 and the menu.
3. What "open" does: "Tuzilma tab (Recommended)". It opens a workspace tab with the table's columns, indexes and foreign keys (`describe_table`); the data grid joins it in v0.3.

## Options considered

1. **Open connections before T2.9.**
   - a. A minimal metadata session per connection, in the app crate. Its commands are the ones T2.9 extends.
   - b. Connect for each request, like "Test connection". Each expand would pay a TCP, TLS and SSH handshake.
   - c. Do T2.9 first. That is out of order, and §13 lists the tasks in this order.
2. **The tree's markup.**
   - a. A flat list of `treeitem` rows with `aria-level`, `aria-posinset` and `aria-setsize`, and a roving tab stop.
   - b. Nested `group` elements, like T2.5's lists. They are harder to keep in step with a filter, and to move through with the keys.
3. **WebDriver tools.** See the maintainer's answer 1. The other choices were global installs, or tools on PATH that the user installs.
4. **How Edge WebDriver reaches WebView2.**
   - a. The driver's own way, the `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` environment variable. This was tried first and does not work with Tauri (see Decision 6).
   - b. `--remote-debugging-port=0` in the window's `additionalBrowserArgs`, only in a configuration used for the smoke build.
   - c. Opening the port from Rust when `TAURI_WEBVIEW_AUTOMATION` is set. That would ship a way to open a debugging port in the release app.

## Decision

1. **Metadata sessions (option 1a), in `apps/desktop/src-tauri/src/sessions.rs`.**
   - `Sessions` holds at most one open session per saved connection. Each sits behind its own `tokio::sync::Mutex`, so one connection's commands run one at a time, and a slow server does not hold up another connection.
   - Six new commands:
     - `open_connection` connects through the saved settings and secrets, with the tunnel if any (`connections::open_tunnel`, factored out of "Test connection"). It returns the server's name and version, or the host key prompt of an unknown SSH server, as "Test connection" does (ADR-0023). A second open of an open connection returns at once.
     - `close_connection` closes the session, then its tunnel.
     - `list_databases`, `list_objects`, `describe_table` and `get_ddl` call the driver's operations (ADR-0024).
   - A command on a connection that is not open fails with the new code `CONNECTION_NOT_OPEN`. The UI then opens the connection again and repeats the command once.
   - Editing a connection closes its session, so the next expand connects with the new settings. Deleting one closes it first.
   - Reconnecting after a dropped connection, the sessions of query tabs, and closing everything at exit stay in T2.9 (KI-33).
   - The DTOs (`DatabaseItem`, `ColumnItem`, `DefaultItem`, `IndexItem`, `ForeignKeyItem`, `TableStructure`) are the app's IPC shapes, converted from `noila-core`'s types. The core's types are not exported over IPC (ADR-0007).
2. **The tree (option 2a), in `apps/desktop/src/tree/`.**
   - `tree-store.ts` holds the state; `tree-model.ts`, a pure function, turns it into visible rows; `tree-actions.ts` holds the commands; `ObjectTree.tsx` renders the rows.
   - Levels: group, connection, database, then six folders (Tables, Views, Procedures, Functions, Triggers, Events), then objects.
   - User databases come first, then the server's own (`DatabaseInfo.system`, ADR-0024), which are shown muted.
   - Loading is lazy:
     - expanding a connection opens it and lists its databases;
     - expanding a folder lists its objects;
     - what was loaded is kept when a node is collapsed;
     - an answer that arrives after a newer request for the same node is dropped.
   - Refresh (F5, or the menu) reloads a node. On a connection it reloads its databases and every expanded folder that still exists.
   - Connecting, loading, empty, failed and "nothing matches" are rows of their own. Enter or a double click on a failed row tries again, and the error's detail is its tooltip.
   - The filter matches loaded databases and objects by substring, ignoring case. It expands and loads nothing. A database whose name matches keeps all its loaded content; groups and connections always stay.
   - Keys follow the ARIA tree pattern:
     - the arrows, Home and End move;
     - Right expands, and Left collapses or goes to the parent;
     - Enter activates: it toggles a group, database or folder, connects a connection, and opens an object;
     - F2 and Delete edit and delete a connection, as in T2.5;
     - F5 refreshes, and Ctrl+C copies the name;
     - the tree does not handle Shift+F10 or the menu key itself: the webview turns them into the same `contextmenu` event as a right-click, which opens the row's menu. This is not tested.
   - The mouse:
     - a click toggles a group, database or folder;
     - a click selects a connection, and a double click opens it;
     - a double click opens an object;
     - the chevron toggles any row.

     A double click no longer edits a connection; Edit is on F2 and the menu (the maintainer's answer 2).
   - Context menus:
     - connection: Connect or Disconnect, Refresh, then T2.5's Edit, Clone and Delete;
     - database: Refresh and Copy name;
     - folder: Refresh;
     - table or view: Open, Show DDL and Copy name;
     - procedure, function, trigger or event: Show DDL and Copy name.
   - Copy uses `navigator.clipboard.writeText`; a failure is shown under the tree.
3. **Workspace tabs, in `apps/desktop/src/workspace/` and `shell/Workspace.tsx`.**
   - "Open" on a table or view opens a structure tab: columns with type, nullability, default (NULL, a value, or an expression) and auto-increment or generated; indexes with their parts; foreign keys with their references.
   - "Show DDL" opens a DDL tab, with selectable text and a Copy button.
   - Opening the same object again selects its tab.
   - The strip follows the ARIA tabs pattern: the arrows, Home and End move between tabs, and Delete, a middle click or the close button closes one. The tab after the closed one is selected, otherwise the one before.
   - Every open tab stays mounted, hidden while another is selected, so that it keeps what it loaded. A tab's Refresh loads it again.
   - Deleting a connection closes its tabs. Tabs are not kept across restarts (KI-34).
4. **New messages** for `CONNECTION_NOT_OPEN`, `DB_OBJECT_NOT_FOUND`, `DB_DEFINITION_HIDDEN` and `DB_SESSION_CLOSED`. `SSH_HOST_KEY_EXPIRED` now says "Try again." instead of "Test the connection again.", because opening a connection can show it too.
5. **WebDriver tools (the maintainer's answer 1), in `scripts/lib/webdriver.mjs` and `pnpm webdriver:setup`:**
   - `cargo install tauri-driver --version 2.2.0 --locked --root target/webdriver`;
   - on Windows:
     - it reads the WebView2 Runtime's version from EdgeUpdate's registry key, and downloads `https://msedgedriver.microsoft.com/<version>/edgedriver_win64.zip` into a new, empty directory;
     - it extracts `msedgedriver.exe` with Windows' own `tar.exe`, and accepts it only if `Get-AuthenticodeSignature` says Valid and the signer's organization is Microsoft Corporation;
     - only then does it run the file, to check that `--version` matches, and it copies it to `target/webdriver/msedgedriver.exe`;
     - a driver that already has the runtime's version is kept;
   - on Linux, it checks that `WebKitWebDriver` is on PATH, and names the `webkit2gtk-driver` package if not. It runs `WebKitWebDriver --help`, because the driver has no `--version`: version 2.50.4, Ubuntu 22.04's, prints its usage and exits with 1. The first CI run of this pull request failed there; the flags were then checked in an Ubuntu 22.04 container labeled `noila-test`;
   - on macOS, it says that there is no driver, and fails.
6. **The smoke build (option 4b).** `pnpm check:int` has a new step, "smoke app":
   - It checks that the tools are there. On Windows it also checks that Edge WebDriver still has the WebView2 Runtime's version, because the runtime updates itself.
   - It writes `target/webdriver/tauri.webdriver.conf.json` from `tauri.conf.json`:
     - the identifier `dev.noiladb.noila.webdriver`;
     - `app.appDirectoriesOverride: "./noila-data"`, so the app database, log, window state and WebView2 data are next to the executable, in `target/webdriver/noila-data`;
     - the app's windows, copied with `additionalBrowserArgs` set to wry's default arguments plus `--remote-debugging-port=0`.
   - It runs `pnpm tauri build --debug --no-bundle --config` with that file, and copies the binary to `target/webdriver/noila(.exe)`, because `cargo test` builds `target/debug/noila` again. An old copy is removed first, so a failed build leaves none to test.
   - A failed step fails the run, but the other integration tests still run.

   Why the port is in the configuration: Edge WebDriver asks WebView2 for the port through the `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` environment variable. WebView2 ignores that variable when the app passes arguments of its own, and wry always does. The agent checked this on WebView2 158.0.4370.61: the browser process's command line had wry's arguments and not the variable's. The variable `WEBVIEW2_USER_DATA_FOLDER`, however, was used. Without the port the session failed with "DevToolsActivePort file doesn't exist".

   The windows are copied because Tauri merges `--config` as a JSON merge patch, which replaces arrays whole. A unit test checks that the copy equals the app's windows plus the one field, and that the app's own configuration has no debugging port.
7. **The smoke test, `apps/desktop/src-tauri/tests/int_smoke.rs`, with `crates/test-support/src/webdriver.rs`.**
   - The harness part:
     - `TauriDriver` starts `tauri-driver` on free ports of `127.0.0.1` and waits for `/status`;
     - on Windows it stops it with `Child::kill`: tauri-driver puts itself in a job object that ends the drivers and the app with it. On Unix it sends `SIGTERM`, which tauri-driver handles by stopping WebKitWebDriver;
     - `AppSession` is a minimal W3C client: find by XPath with a wait, click, double click and right-click through pointer actions, text, and closing the session;
     - it uses `reqwest`, already in the tree, without default features: plain HTTP to `127.0.0.1` only.
   - The test:
     - starts MySQL 8.4 through the harness, and takes its endpoint only from `connection_config` (R3);
     - creates a user without a password, so that nothing is written to the operating system's credential store, whose service name is fixed;
     - empties `target/webdriver/noila-data`, and writes the connection and `updater.check_automatically = false` into a new app database with `noila-storage`, so that the app makes no request to the update server;
     - starts the app, double-clicks the connection, expands `noila_fixture` and Tables, and double-clicks `texts`;
     - checks the structure tab's title and its columns, types and primary key;
     - opens the table's context menu, chooses Show DDL, and checks the DDL tab's title and the DDL's text;
     - checks each tab's title by its text in the DOM, with an XPath that also requires the tab to be selected, and the panel and the DDL with WebDriver's Get Element Text. The first Linux CI run showed why: WebKitWebDriver 2.50.4 returned `""` for the selected tab. Its element-text script counts an element with `overflow: hidden` that holds only text as hidden by overflow, and drops its text; the title is such an element, a truncated `span`. This was checked in an Ubuntu 22.04 container labeled `noila-test`, with `MiniBrowser` and a test page: such an element gave `""`, the same element without `overflow: hidden` gave its text, and `innerText` gave the text in both. The app shows the title; only the driver's check is wrong.
   - The test runs in `pnpm check:int`.
8. **CI.** The `check:int (ubuntu-22.04)` job:
   - installs `libwebkit2gtk-4.1-dev`, `webkit2gtk-driver` and `xvfb`;
   - runs `pnpm webdriver:setup`;
   - runs `pnpm check:int` under `xvfb-run`, inside the existing D-Bus session;
   - has a 45-minute timeout instead of 30, because it now builds the app.

## Consequences

- KI-25 is closed: the sidebar is a tree with the arrow keys, Home and End.
- New known issues:
  - KI-33: no reconnect after a dropped connection, and no clean shutdown, until T2.9;
  - KI-34: tabs are not kept across restarts;
  - KI-35: the filter sees only loaded names, and long lists are not virtualized;
  - KI-36: the smoke test covers one path, on Windows and Linux only.
- `pnpm check:int` now needs `pnpm webdriver:setup` once, and again after each WebView2 Runtime update on Windows. It also builds the app.
- While the smoke test runs, the test build has a DevTools port on `127.0.0.1`. The release app's configuration never has one.
- T2.9 replaces `Sessions` with the session manager of §7.2. The commands and `CONNECTION_NOT_OPEN` stay, so the UI does not change for it.
- `tokio` (with only `sync`) is now a direct dependency of the app crate; it was already in the tree through Tauri.

## What was verified, and what was not

- Verified: see `docs/PROGRESS.md`, entry T2.8: the component, unit and smoke tests, `pnpm check` and `pnpm check:int`. The smoke test passed on Linux in CI on the pull request's third run (run 49348347833, 29.16 s under Xvfb); the first failed in `pnpm webdriver:setup`, the second at the tab's title, both fixed (see point 5 and point 7).
- Not verified:
  - macOS;
  - a screen reader;
  - copy to the clipboard in the running app: copying is tested with a mocked clipboard only;
  - the context menu opened with Shift+F10 or the menu key;
  - large schemas (KI-35).

## T2.9 update (2026-12-15)

ADR-0026 replaces `Sessions` with the session manager of §7.2, in `sessions/manager.rs`. The tree's commands and `CONNECTION_NOT_OPEN` stay as this ADR describes them. New:
- A lost session fails with `CONNECTION_LOST` until the user reconnects. The tree shows "Connection lost" and offers Reconnect, and a failed tab offers it too (KI-33 is closed).
- The app closes every session and tunnel when it quits.
- The smoke test also kills the tree's connection on the server, reconnects it, and quits the app by closing its window. Only the smoke build's configuration has the capability that lets the page close the window (`webdriver-close`).
- `tokio` in the app crate now also has `time`, for the time limits.
