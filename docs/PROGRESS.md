# Progress

## Now
- Phase: 3 — v0.3 Data grid. Phase 2 closed with Checkpoint D on 2026-12-24.
- Checkpoint D: closed on 2026-12-24 by the maintainer, who approved closing it with the merge of its results (#39) and with KI-64 open. T3.1 to T3.4 were built before it passed, by the maintainer's decision of 2026-12-16 ("Ha, T3.1ni boshla"); their pull requests waited for it.
- Current task: Checkpoint D for v0.3, with `docs/manual-tests/v0.3.md`. Part 1 is on `chore/release-v0.3.0`, at the maintainer's "Ha, PR och, CI o'tsa birlashtir va v0.3.0 tag'ini qo'y" (2026-12-24): the pull request, its merge when CI passes, and the tag, by the agent. T3.8 (#44) was merged as `3bdd0ba` on 2026-12-24 with all required checks passed.
- Next action: the maintainer approves the release run (step 1.3) and runs parts 2 to 10; the agent checks the draft (1.4) and the log (9.2). After the checkpoint: "Checkpoint o'tgach, v0.3.0 ni e'lon qil", then "v0.3.0 e'lon qilingach, T4.1 ni boshla", and "T4.1 tayyor bo'lgach, PR och va CI o'tsa birlashtir" (all 2026-12-24).
- The visual checks of T3.2 to T3.6, open until now, are steps 4.1 to 8.4 of that script.
- Watch:
  - five advisory entries in `deny.toml` expire: `paste` on 2027-03-05 (KI-13), `astral-tokio-tar` on 2027-03-12 (KI-19), and the three zbus crates on 2027-03-13 (KI-22). Before then, adopt releases without them or ask the maintainer;
  - `mysql_async` comes from a git commit until a release has the verify-CA fix and the fix for upstream issue #406 (KI-21). When one does, adopt it and run `pnpm check:int` again (ADR-0019).

## Blockers and questions for the maintainer
- MASTER.md §9.1 still names the Linux AppImage as a release artifact. Releases ship .deb and .rpm only, by the maintainer's decision of 2026-12-05 (ADR-0014, KI-16); the maintainer updates §9.1 (§10.6). Does not block T1.8.

### Other notes
- GitHub: the organization `noiladb` (shown as `NoilaDB`) and the public repository `NoilaDB/noila` exist since 2026-12-04, with private vulnerability reporting, secret scanning and push protection on. Issues, wiki and projects have GitHub's defaults (on). Since Checkpoint B: the ruleset `main` and the environment `release` (`CLAUDE.md`, "Constants"; ADR-0003).
- Each task gets its own branch. Since the remote exists, the branch is pushed, a pull request is opened and squash-merged on GitHub, and the branch is deleted (MASTER.md §10.1). Since T1.7 a pull request is merged only after its CI checks pass. Earlier tasks were merged locally with `git merge --squash`.
- Every `eslint-disable` comment needs a description; type-aware ESLint rules apply to all TypeScript.
- Linux system theme: decided in T1.3 to settle it once the app is tested on Linux, after T1.7 (KI-5, ADR-0010).
- CI (ADR-0013): every pull request needs `check (windows-latest)`, `check (ubuntu-22.04)`, `check:int (ubuntu-22.04)` and `changelog` to pass. `check:int` runs `pnpm check:int` against Docker Hub images; if Docker Hub fails it, re-run the job. A change without a user-visible effect carries the trailer `Changelog: skip` (or the label `skip-changelog`). Renaming a CI job means updating the ruleset's required checks in the same change.
- Notes for the MySQL driver (T2.7 to T4.4), from ADR-0004 and ADR-0019:
  - done in T2.3: the `webpki-roots` exception, ban and `NOTICE` entry; verify-CA, through the upstream commit (KI-21); `SET NAMES utf8mb4` on every connection; a session whose command was interrupted is closed for good (`MySqlSession`'s `in_command` flag);
  - the other rules of ADR-0004 point 5 each need a test in their task: finish every result with `drop_result()`, take each statement's status at its end, cancel only with `KILL QUERY` on a second connection;
  - the session's other operations return `NotSupportedYet` until their tasks; `MySqlSession::details()` gives the TLS version and cipher for "Test connection" (T2.5).
- Notes for TLS and credentials, from ADR-0006:
  - done in T1.9: the `ring` provider is installed once at start-up (`tls.rs`, with `#[expect(deprecated)]`), a test checks it, and `deny.toml` bans `aws-lc-rs` and `aws-lc-sys`;
  - done in T2.3 (ADR-0019): `webpki-roots` is banned except through `mysql_async`; the operating system's roots are read once with `rustls-native-certs`, each checked with `RootCertStore::add`, plus the connection's CA file; an unknown issuer tells the user to add the server's CA file, or to check it;
  - done in T2.4 (ADR-0020): `keyring-core` with the three store crates; the Linux store is still on zbus 5, so the three advisories are ignored until 2027-03-13 (KI-22); secrets of up to 64 KiB are split across credentials of 2,560 bytes.
- Notes for the app's use of secrets (T2.5 and later), from ADR-0020:
  - `OsStore::open()`, and `Vault` when it returns `Unavailable`; the methods block, so call them through `spawn_blocking`;
  - the app database stores only the `SecretId`;
  - done in T2.5 (ADR-0021): the app chooses the store once per run, keeps only `SecretId`s in the database, and asks for the vault's master password when a command needs it; the binary was measured and `node scripts/runtime-deps.mjs` passed; the macOS release dry run of its pull request compiled the Keychain code for the first time (run 49212608773), and the app now requires macOS 11;
  - the vault cannot yet change its master password or its Argon2id settings (KI-26);
  - a delete on Windows can be undone by another program using Credential Manager at the same moment (KI-23).
- Notes for IPC commands, from ADR-0007:
  - a new command goes into the `collect_commands!` list in `apps/desktop/src-tauri/src/ipc.rs`, the app manifest in `build.rs` and a capability; then `pnpm ipc:bindings` regenerates `apps/desktop/src/ipc/bindings.ts`, which is committed (`cargo test` fails while it is out of date);
  - the default error mode stays ("Throw"): an ACL refusal rejects with a plain string, so the UI checks every rejection with `isCommandError`;
  - no global cast of 64-bit integers to `number`: each `i64` and `u64` that crosses IPC gets a per-field decision; values that can pass 2^53 (cell values, §7.5) are strings on the wire;
  - a channel is typed with the binding's own type (the deserialize phase) until upstream types channel payloads with the serialize phase;
  - the next tauri-specta release removes `#[specta::specta]` and needs Tauri's command metadata (Tauri 2.13.0 or later).
- Notes for the data grid (T3.1 to T3.7), from ADR-0005 and ADR-0030:
  - done in T3.2: `@glideapps/glide-data-grid` at exactly `6.0.4-alpha24`, with `lodash` and `react-responsive-carousel` pinned and `marked` 18 allowed for its peer (KI-53); only `src/results/DataGrid.tsx` imports it, which ESLint enforces; the choice was reviewed on 2026-12-16 and kept, as there is still no stable 6.0.4;
  - going to a row past 33,554,432 px of grid height must set scrollTop proportionally, because Glide's `scrollTo` lands short (6,640 rows short at row 500,000 of 1,000,000); nothing goes to a row yet (KI-50);
  - done in T3.6 (ADR-0034): copying keeps NULL, the empty string and the text "NULL" apart; Glide's own copy stays off; the accessibility table gets a Narrator check (human check of T3.2);
  - Vitest replaces only Glide's `DataEditor`, with `src/test/fake-data-editor.tsx`; the real grid is tested by `int_smoke`.
- Spike branches are pushed to GitHub and kept, unmerged, as the evidence for their ADRs (`spike/T1.6a-mysql-driver`, `spike/T1.6b-data-grid`, `spike/T1.6c-self-contained`, `spike/T1.6d-ipc-types`). After a spike that changes the app, the release binary is rebuilt from `main`, so that a normally started `noila.exe` is not the spike build.
- Programs the agent starts from its tools run under its host app, a packaged (MSIX) Windows app, so their app-data writes are redirected to `%LOCALAPPDATA%/Packages/<host app>/LocalCache/…` (found in the T1.5 check). The agent's runs of Noila therefore have their own app database and log file, apart from the ones a normally started Noila uses. To test the app as the maintainer sees it, start it through File Explorer (`explorer.exe` with the path of `noila.exe`), but not a build whose app database schema is newer than the installed release: it would migrate the maintainer's database, which the older version then refuses (KI-9). Since T2.5 the agent's shell runs elevated, so a build started from it cannot be driven with computer use (KI-27).
- Tool caches outside the repository: pnpm keeps its package store at `E:/.pnpm-store/v11` (its default on drive E:); rustup keeps toolchains, and cargo keeps installed tools (`cargo-deny`) and the advisory database, in the user profile.

## Human checkpoints
| ID | Status | Date | Result as reported by the maintainer |
|---|---|---|---|
| A | passed | 2026-12-04 | Approved starting application code and accepted ADR-0001 to ADR-0003. All answers are in the "Checkpoint A" entry under Done. |
| B | passed | 2026-12-05 | Part 1 (2026-12-04): the maintainer created the organization and chose a public repository; the agent created `NoilaDB/noila` and pushed `main`. Part 2 (2026-12-05): the maintainer chose the branch rules and the release environment, which the agent applied; the maintainer generated the signing key, set the two secrets and gave the public key; 2FA is on. Details in the "Checkpoint B" entries under Done. |
| C | passed | 2026-12-12 | Steps 1.1 to 3.8 passed: v0.1.0 tagged (by the agent, at the maintainer's request), built in run 47879470659, checked by the agent and tested from the draft by the maintainer ("Sinovlar o'tdi"). Steps 4.1 to 6.6: v0.1.0 published (by the maintainer, as a pre-release; the agent set it as the latest release at the maintainer's request); v0.1.1 tagged, built in run 48039628864 and published, by the agent at the maintainer's request; the in-app update from v0.1.0 to v0.1.1 passed on Windows 11 ("Hammasi o'tdi"). Steps 4.2 and 5.3 were not run, by the maintainer's decision. Step 7.1, uninstalling, passed ("7.1 ham o'tdi"). Details in "Checkpoint C, part 1" and "part 2" under Done. |
| D | passed, 10.7 failed through SSH (KI-64) | 2026-12-24 | The script, `docs/manual-tests/v0.2.md`, is written in T2.10. Part 1 (2026-12-15): v0.2.0 prepared by the agent and merged (#33). Part 2 (2026-12-15): the maintainer tagged `v0.2.0` and approved the release run, run 49521280866 passed, and the agent checked the draft. Details in "Checkpoint D, part 1" and "part 2" under Done. Parts 3 to 12 (2026-12-24): the short route passed except 10.7 through SSH (KI-64); v0.2.0 published. Closed by the maintainer with the merge of #39. |
| D (v0.3) | in progress | 2026-12-24 | The script, `docs/manual-tests/v0.3.md`, is written in T3.8. Part 1: v0.3.0 prepared by the agent. |
| E | pending | | |
| F | pending | | |

## Done (newest first)

### Checkpoint D for v0.3, part 1 — v0.3.0 prepared — 2026-12-24
- Step 1.1 of `docs/manual-tests/v0.3.md`, on `chore/release-v0.3.0` from `main` at `3bdd0ba`.
- `KNOWN_ISSUES.md` and the status line of `README.md` were reviewed in T3.8, the change before this one.
- `pnpm release:prepare 0.3.0`: "Known issues: 57 open entries copied from KNOWN_ISSUES.md", "Release notes for 0.3.0: 78 lines", "PASS release:prepare 0.3.0 (2026-12-24)". The version is 0.3.0 in `Cargo.toml`, in the seven workspace packages of `Cargo.lock` and in nothing else there, in `tauri.conf.json` and in both `package.json` files. A script compared each of the 57 entries with its title and detail in `KNOWN_ISSUES.md`: no differences.
- `pnpm check`: 10/10 passed on Windows 11. `pnpm check:int` was NOT RUN here: only versions and texts changed since its run in T3.8, and CI runs it on the pull request.

### T3.8 — Phase close — 2026-12-24
- Branch `docs/T3.8-phase-close`, from `main` at `ce57b49`, at the maintainer's "T3.7 birlashtirilgach, T3.8 ni boshla" (2026-12-24).
- Scope: MASTER.md §13 T3.8, "Phase close", with Checkpoint D of §12. This task prepares the checkpoint; the checkpoint is the maintainer's.
- The agent's choices are in ADR-0036: a script of about an hour with what is new since v0.2 and KI-64, a database of its own to edit, and commands of the helper for the password and for a second user.
- What was built:
  - `docs/manual-tests/v0.3.md` (new): ten parts, what the script does not cover, the coverage of the Phase 3 acceptance criteria, and an empty results table;
  - `crates/test-support/sql/noila_manual.sql` (new), `src/manual.rs` and `src/bin/manual-servers.rs`: `noila_manual` on every server, `big_rows` with 1,000,000 rows on MySQL 8.4, and the commands `password`, `people` and `change`; `int_manual_servers` checks the data, `people` and `change`;
  - docs: ADR-0036, `README.md` (the status for v0.3), `KNOWN_ISSUES.md`, `docs/ARCHITECTURE.md`, `CLAUDE.md`, `CONTRIBUTING.md`.
- Evidence:
  - every text that the script quotes was compared with the sources by a script; those not found word for word are templates with values, such as "Rows 1–5,000", or texts of Windows and GitHub;
  - the helper ran with `password`, `people`, `change`, `people`, `help` and `quit` piped in: `change` raised the balance from 300.25 to 301.25, and no container and no `target/manual-servers` was left. For `password`, a stand-in took the place of `clip.exe`, so that the maintainer's clipboard was not touched; it received the password;
  - every open entry of `KNOWN_ISSUES.md` was read again: KI-27, KI-34, KI-36 and KI-37 were out of date.
- `pnpm check`: 10/10 passed on Windows 11.
- `pnpm check:int`: 4/4 passed, 16 test targets, no `noila-test` container left.
- CHANGELOG: no entry, because nothing changes for users (`Changelog: skip`).
- Not verified: the script itself in the installed app (Checkpoint D), and `password` with the real clipboard.

### T3.7 — Performance — 2026-12-24
- Branch `perf/T3.7-benchmark`, from `main` at `8aceea2`, at the maintainer's "T3.6 birlashtirilgach, T3.7 ni boshla" (2026-12-24).
- Scope: MASTER.md §13 T3.7, with the budgets of §11.5. No change to the app itself.
- The agent's choices are in ADR-0035: `pnpm perf` drives a release build through WebDriver, runs by hand and on Windows only, and fails on wrong behavior, not on slow numbers.
- What was built:
  - `apps/desktop/src-tauri/tests/perf_app.rs` (new): starts, memory of the app and its webview, scrolling, every page of 1,000,000 rows, and a table with large texts;
  - `scripts/perf.mjs`, `scripts/lib/perf.mjs` with 3 tests (new); `scripts/lib/repo-io.mjs` (new), moved out of `scripts/check-int.mjs`; `buildSmokeApp` takes `release`;
  - docs: ADR-0035, `docs/perf.md`, `KNOWN_ISSUES.md`, `docs/ARCHITECTURE.md`, `CLAUDE.md`, `CONTRIBUTING.md`.
- Acceptance criteria and evidence:
  - **numbers recorded:** `docs/perf.md`, "The release build against the budgets", from the second of two runs of `pnpm perf`, both 4/4 PASS: first content after 0.52 s; 119 to 120 frames a second while scrolling; at most 287 MB through the 200 pages and 154 MB 20 s later; 92 MB idle by the private working set and 387 MB by the working set; an installer of 8.7 MB;
  - **gaps entered:** KI-67 (no mid-range laptop, no start after a restart, and which memory the budget means) and KI-68 (pages far into a table load more slowly). KI-47 now has numbers: 66 MB of text in one chunk took the memory to 559 MB for a moment. KI-35, KI-50 and KI-58 updated.
- The last pages took 103 ms and the first ones 37 ms. To find out why, the benchmark goes back to the first page at the end: 36 ms, so the reason is the place in the table and not the webview's memory.
- `pnpm check`: 10/10 passed on Windows 11 (Vitest 42 files, 426 tests).
- `pnpm check:int`: 4/4 passed, 16 test targets, 55 tests, no `noila-test` container left. It ran with the changed scripts, before the last addition to `perf_app.rs`, which it does not run.
- CHANGELOG: no entry, because nothing changes for users (`Changelog: skip`).
- Not verified: a laptop, a start after a restart of Windows, a mouse wheel or a touchpad, a screen reader, a slow link, Linux and macOS, and the benchmark's check for a covered window, which was not made to fail.
### T3.6 — Copy and cell viewer — 2026-12-24
- Branch `feat/T3.6-copy-viewer`, from `main` at `2af5bdf`. The maintainer said "Ha, 8 ta branch'ni o'chir va T3.6 ni boshla" on 2026-12-24; the eight merged branches were deleted first, on GitHub and locally, each after its tip was compared with its pull request's.
- Scope: MASTER.md §13 T3.6, with §7.3 and §7.5. AC: unit tests for each format with the fixture's awkward values (below).
- The agent's choices are in ADR-0034:
  - Rust writes every format; Ctrl+C copies the values alone, and the menu CSV, TSV, JSON and SQL INSERT;
  - NULL is an empty field, the empty string `""`, and the word NULL is quoted; DECIMAL values and integers beyond 2^53 are strings in JSON;
  - a binary value of which the webview holds only the start is read by the row's key and checked; if that is not possible, nothing is copied (KI-66);
  - the viewer is a panel under the grid, and its edits are staged like the grid's; spatial and VECTOR values stay read-only (KI-59).
- What was built:
  - `crates/core/src/copy.rs` (new): `copy_text`; `edit.rs`: `cell_value_sql`; `driver.rs`: `quote_bits`, `quote_geometry`; `exec.rs`: `ResultColumn::fraction_digits`; `tests/copy.rs` (new);
  - `crates/driver-mysql`: the literals and the fraction digits; `tests/int_copy.rs` (new);
  - `apps/desktop/src-tauri/src/copy.rs` (new, 6 tests): `cell_value` and `copy_rows`; `execute/cells.rs`: times with their column's digits; the command list, `build.rs`, the capability and the bindings;
  - `apps/desktop/src/results/value-view.ts`, `clipboard.ts`, `workspace/copy-model.ts`, `CopyMenu.tsx`, `CellViewer.tsx` (new); `DataGrid.tsx`, `DataView.tsx`, `edit-model.ts`, `i18n/en.ts`; `DataView.copy.test.tsx` (new, 11 tests) and tests of each new module;
  - docs: ADR-0034, `docs/ARCHITECTURE.md`, `KNOWN_ISSUES.md` (KI-44, KI-45 and KI-49 closed, KI-66 added, KI-43, KI-47 and KI-59 updated), `CHANGELOG.md`, `CLAUDE.md`.
- Evidence:
  - **unit** (`noila-core`, `tests/copy.rs`): each format with NULL, the empty string, the text "NULL", tabs, line breaks, quotes, backslashes, numbers beyond 2^53, bytes, bits, sets and geometry;
  - **integration** (`int_copy`, MySQL 8.0 and 8.4, MariaDB 10.11 and 11.8): the copied SQL puts the same values into copies of `all_types`, `texts`, `zero_dates` and a table with a 100,000-byte value and SRID 4326, under three SQL modes (`zero_dates` under two, because the default mode refuses its dates); the server's JSON parser reads the copied JSON; a whole value is read by its key; TIME(3) and DATETIME(6) report their digits; an edit of bytes and bits applies, and does not when the original differs;
  - **end to end** (`int_smoke`): in the built app, "SQL INSERT" and Ctrl+C copy the selected cell, and the cell viewer shows it. The test keeps the copied text in the page, so the system's clipboard was not tested;
  - **mutations**, each restored after: line breaks not kept, no key sent for a cut value, the empty string not quoted, a changed value accepted, and an answer for replaced rows accepted. The first four failed tests at once; the last passed at first, so its test was strengthened, and then failed.
- The first full `pnpm check:int` failed: `int_execute` still expected times without a zero fraction, the behaviour that KI-45 described. It now expects each column's own digits, with two values written out.
- `pnpm check`: 10/10 passed on Windows 11 (Vitest 41 files, 423 tests).
- `pnpm check:int`: 4/4 passed: 16 test targets, `int_copy` 4 passed in 10.30 s, `int_smoke` 1 passed in 12.14 s; no `noila-test` container left.
- `node scripts/runtime-deps.mjs` on a new release binary: passed, 30 of 30 allowed (`noila-core` now uses `serde` and `serde_json`, which were already in the tree).
- CHANGELOG: "Added" (copying, the cell viewer), and the editing entry's last sentence.
- Visual items for the human check, with those of T3.2 to T3.5: (1) the cell viewer in the light and the dark theme, with text, JSON, hex and an image; (2) the tab's heading with its new buttons in a narrow window; (3) Ctrl+C and "Copy", pasted into a spreadsheet and a text editor; (4) a selection of rows, columns and a range.
- Not verified: macOS, Narrator, the system's clipboard on Linux, and pasting into other programs.

### T3.5 — Manual transaction mode — 2026-12-24
- Branch `feat/T3.5-transactions`, from `main` at `4cb239f`. The maintainer said "#38 dan keyin T3.5 ni boshla" on 2026-12-24.
- Scope: MASTER.md §13 T3.5, with §7.2. AC: integration tests (below).
- The agent's choices are in ADR-0033:
  - Apply in an open transaction sets a savepoint instead of `START TRANSACTION`, which would commit the open transaction; a failed Apply undoes only itself;
  - whether a transaction is open is asked of the server (`DO 0` and its status flag) before each Apply and Commit; if it does not agree with the webview, nothing runs;
  - Commit has no time limit and does not ask on a production connection, because Apply asked; Commit and Rollback are disabled while edits are staged, because they read the rows again.
- Found on the way:
  - MariaDB 11.8 rolls back the whole transaction, not only the statement, when an edit locks a row that another session changed since the transaction's snapshot (error 1020, `innodb_snapshot_isolation`). MySQL 8.0 and 8.4 and MariaDB 10.11 keep it open. `int_transaction` holds both behaviours;
  - tables without transactions, such as MyISAM, cannot be rolled back, which also concerns T3.4's Apply: KI-65;
  - a tab closed while Begin ran left its transaction in the store, so the table opened again would have said "Transaction open": fixed. The first version of its test passed without the fix, because it compared with `toMatchObject({ transactions: {} })`, which any object matches.
- What was built:
  - `crates/core/src/driver.rs`: `in_transaction`, `savepoint` and `rollback_to_savepoint`; `edit.rs`: `ApplyIn` and `ApplyError::TransactionChanged`; 4 tests;
  - `crates/driver-mysql/src/session.rs`; `tests/int_transaction.rs` (new);
  - `apps/desktop/src-tauri/src/transaction.rs` (new, 3 tests): `begin_transaction`, `commit_transaction`, `rollback_transaction`; `edit.rs`: `inTransaction` (1 test); `ipc.rs`, `main.rs`, `build.rs`, the capability; `src/ipc/bindings.ts`;
  - `apps/desktop/src/workspace/TransactionControls.tsx` (new), `DataView.tsx`, `tabs-store.ts`, `shell/Workspace.tsx`, `tree/tree-actions.ts`, `i18n/en.ts`; `DataView.transaction.test.tsx` (new, 13 tests);
  - docs: ADR-0033, `docs/ARCHITECTURE.md`, `KNOWN_ISSUES.md` (KI-65 added, KI-62 updated), `CHANGELOG.md`, `CLAUDE.md`.
- Evidence:
  - **integration** (`int_transaction`, MySQL 8.0 and 8.4, MariaDB 10.11 and 11.8): another session sees the changes only after the commit; a rollback saves none; a duplicate key undoes its own Apply and keeps the earlier one; another session's change is not overwritten; after a deadlock (error 1213) the transaction is reported as ended and an Apply that expects it runs nothing; a killed connection saves nothing;
  - **end to end** (`int_smoke`): in the built app, Begin marks the tab, closing the tab asks, Cancel keeps it, and Rollback ends the transaction;
  - **mutations**, each restored after: Apply that does not say that a transaction is open, ignoring that the server ended it, and Begin without the closed-tab guard each failed 1 test.
- `pnpm check`: 10/10 passed on Windows 11 (Vitest 37 files, 391 tests).
- `pnpm check:int`: 4/4 passed: 15 test targets, `int_transaction` 4 passed in 9.84 s, `int_smoke` 1 passed in 12.98 s; no `noila-test` container left.
- CHANGELOG: "Added" (manual transactions).
- Visual items for the human check, with those of T3.2 to T3.4: (1) "Transaction open", Commit and Rollback in the tab's heading and the dot on the tab, in the light and the dark theme; (2) the heading in a narrow window; (3) the question when closing the tab, also with staged edits.
- Not verified: macOS, Narrator, isolation levels other than the servers' defaults, and MyISAM tables (KI-65).

### KI-64 fixed — SSH tunnels close cleanly — 2026-12-24
- Started at the maintainer's "KI-64 ni tuzatishni boshla" on 2026-12-24; branch `fix/ssh-tunnel-clean-close` from `main` at `4e90cff`.
- Cause: `Tunnel::close` stopped the forwarder at once. The goodbye (`COM_QUIT`) that the session had just written to the tunnel's local port was then often not passed on, and the server saw the connection end without it.
- Fix, in `crates/ssh/src/tunnel.rs`: `close()` tells the forwarder to stop accepting connections and to wait up to 1 s for the open ones to end; then it ends the SSH connection as before (ADR-0022, decision on closing). Dropping a tunnel does not wait.
- Evidence:
  - `int_ssh_tunnel` now closes ten sessions through tunnels, five with TLS and five without, and drops one. Without the fix it failed on MySQL 8.4.13 and MariaDB 11.8.10 with `Aborted_clients` 6 higher instead of 1; with the fix it passed three times in a row on both, and again in `pnpm check:int`. So the fault was not only MariaDB's, as step 10.7 may have looked;
  - `int_tunnel` checks that closing with a client that keeps its connection open takes less than 2.5 s and ends that connection.
- `pnpm check`: all ten steps pass. `pnpm check:int`: all four steps pass (docker, smoke app, integration tests, leftover containers).
- Not verified: step 10.7 again in an installed build; the smoke test quits the app without a tunnel.

### Checkpoint D, the short route — 2026-12-24
- Steps 5.1, 6.1 and 6.2 passed, as reported by the maintainer; Noila's log has the test and the saved connection at 05:20 UTC. Before it, the log has failed tests to `172.17.0.5`, the address on Docker's network, which Windows cannot reach; that is not a fault of Noila.
- Steps 6.3 to 6.10 were reported as passed too, but the log has no connection test and no save after 6.1, and the app database had one connection instead of four. The agent did not record them as passed and told the maintainer.
- The maintainer's decision ("Qisqa yo'l bilan boramiz", let us take the short route), on the agent's proposal: run 6.3 (rows 4 and 5), 6.6, 7.1, 7.3, 7.4, 8.1, 8.2, 9.1, 9.3, 10.2, 10.3, 10.7 and parts 11 and 12; the other steps of parts 6 to 10 are recorded as not run. The agent compares each step with Noila's log.
- The window of `pnpm manual:servers` was closed, which left its containers behind, as did a second start that was closed before it was ready. At the maintainer's "Ha, o'chirib qaytadan ishga tushir", the agent removed the nine containers by name, each labeled `noila-test`, and started the servers again in the app's terminal.
- 6.3, rows 4 and 5: passed. "Verify identity" with `ca.pem` was refused on MySQL 8.4 at 05:41 UTC ("certificate not valid for name "127.0.0.1"; certificate is only valid for DnsName("noila-server.test")"). "Verify CA" with `ca.pem` connected on MySQL 8.0, in 6.6, not on MySQL 8.4.
- 6.6: passed. The agent set a new random password for `noila_x509` on the MySQL 8.0 test container at 05:57:51 UTC, because the maintainer could not copy the printed one; the account still needs the client certificate (`ssl_type` X509). Without the certificate, the test at 05:58:02 was refused with error 1045; with `client-cert.pem` and `client-key.pem` it connected at 05:58:40: "Connected to MySQL 8.0.46 in 18 ms.", "Encrypted with TLSv1.3 (TLS_AES_256_GCM_SHA384)." (the maintainer's screenshot). Credential Manager then held two entries, the password and the key.
- 7.1: passed. At 06:02:33 UTC the unknown key `ssh-ed25519 SHA256:TTkjrzX2IuipxS3BBQrrYtZUDDIQFU4UVCQuzxLjVJs` was presented, equal to the one that `ssh-keygen -l` shows in the container; after "Trust and connect" the test connected ("Connected to MariaDB 11.8.10-MariaDB-ubu2404 in 6 ms.", "Through the SSH server [127.0.0.1]:45891, …", the maintainer's screenshot), and the key is in Noila's own `known_hosts`.
- 7.3: passed, with an encrypted copy of the test key `ssh-ed25519` that the agent made with a new random passphrase, because the printed passphrase was hard to copy. Without a passphrase: "the private key is encrypted: its passphrase is needed" (06:05:33 UTC); with a wrong one: "the passphrase does not decrypt the private key" (06:05:42); with the right one it connected at 06:05:47 and was saved.
- The maintainer then asked the agent to imagine that the rest had passed, or to test it itself ("Hammasini ishladi deb tasavvur qil yoki o'zing testlab o'tkazaver"). The agent did not record untested steps as passed; it ran the rest itself in the installed v0.2.0 with computer use, which the maintainer allowed for Noila's window. It used the two saved connections and typed no password, so parts 8 to 10 ran on `MariaDB 11.8 via SSH`, not on MySQL 8.4. In place of the helper's `clients`, `kill`, `aborted` and `hostkey` it ran the same SQL and shell commands in the containers:
  - 8.1 and 8.2: passed. The three fixture databases come first, then the four system ones; `noila_empty` has its six folders, and Tables, the one expanded, shows "None"; each folder of `noila_meta` lists the names of the script;
  - 9.1 and 9.3: passed. `customers` shows its columns, four indexes and no foreign keys; the DDL that "Copy" put on the clipboard equals the server's own;
  - 10.2: passed. After the `KILL`, F5 showed "Connection lost", and the server had no connection of Noila. "Press Enter to reconnect." is only for screen readers, and the reason is a tooltip whose text the agent could not read, so the script's expected text is not what a sighted user sees;
  - 10.3: passed. "Reconnect" brought the databases and the open folders back on one new connection;
  - 10.7: failed through SSH. Noila quit at once and left no connection. `Aborted_clients` stayed 0 on MySQL 8.0, but rose from 3 to 4 on MariaDB 11.8, whose log has "Aborted connection … (Got an error reading communication packets)" for this close at 06:10:16 UTC, and also for the two connection tests through SSH that succeeded (06:02:35 and 06:05:47). The counter did not change while Noila was closed (KI-64);
  - 7.4: passed. With new host keys, "Test connection" was refused with the warning, the new fingerprint, and `known_hosts:1`;
  - 11.1: passed. The log has no ERROR or WARN line, none of the first 12 characters of the MySQL 8.4, MySQL 8.0, MariaDB 11.8 and SSH passwords, no private key block, and no hexadecimal text of 12 or more digits except the two connection IDs, which covers the `noila_x509` password and the key's passphrase, both hexadecimal;
  - also seen: the status bar says "Not connected" while connections are open. KI-52, on the branches of Phase 3, already records it.
- The maintainer's decision on KI-64, on the agent's proposal: "Ha, KI-64 ni qo'shib, v0.2.0 ni e'lon qil" (yes, add KI-64 and publish v0.2.0). The fix follows in its own pull request.
- 12.1: passed. The agent added KI-64 to the end of the draft's "Known issues" and changed nothing else in the text, then published v0.2.0 as the latest release, not a pre-release, at 2026-12-24T06:12:38Z. The public `latest.json` says 0.2.0 with 11 platform entries; its notes are those of the tag, without KI-64. The Windows installer downloaded from its URL has the SHA-256 of step 4.1 (`770ab947…0374`). `CHANGELOG.md` gets the same KI-64 entry in its 0.2.0 section.
- 12.2: passed (agent). "Check for updates…" in the installed app says "Noila 0.2.0 is the latest version."
- 12.3: passed (agent), at the maintainer's "Ha, hammasini tozalab, natijalar uchun PR och" (yes, clean everything and open a pull request for the results). The two test connections and the group `Test servers` were deleted in the app; the sidebar says "No connections yet", and Credential Manager has no entry of Noila.
- 12.4: not run as written. The app does not let the agent stop a terminal tab in which the maintainer has typed, so the agent removed the five containers by name and the folder `target\manual-servers` itself; no container, network or volume labeled `noila-test` is left. What `quit` does in the helper was not tested here; `int_manual_servers` tests it.
- Seen on the way: a key left from the first servers was refused with the new certificate, with "the private key does not belong to the client certificate", before connecting.

### Checkpoint D, parts 3 and 4 — the draft not offered, v0.2.0 installed over v0.1.1 — 2026-12-24
- Script: `docs/manual-tests/v0.2.md`, steps 3.1 to 4.3, run by the maintainer on Windows 11 and started at "Checkpoint D ni boshlaymiz" on 2026-12-24.
- Before the start, Noila was not installed on this computer, so the maintainer installs v0.1.1 first, as the script says.
- First report: "3.1, 4.1, 4.2, 4.3 o'tdi" (passed). The agent then read Noila's log and found no start of 0.1.1 in it: the last start before 0.2.0 (2026-12-24, 04:59 UTC) was a 0.0.0 build of 2026-12-07. So 3.1 and the "as in 0.1.1" part of 4.3 had no evidence, and the agent asked for a second run, from an uninstall with the application data deleted.
- Second run:
  - 3.1 passed ("Qayta o'tkazdim, 3.1 va 4.3 o'tdi"): the log has "Noila 0.1.1 starting" at 05:04:43 UTC and "no update available" twice. 0.2.0 was not installed yet at that report, so the agent asked for 4.2 and 4.3 again;
  - 4.1 passed: the maintainer's output shows the installer's SHA-256 (`770ab947…0374`) equal to its line in `SHA256SUMS.txt`;
  - 4.2 and 4.3 passed ("0.2.0 ni ustidan o'rnatdim, 4.3 o'tdi"): the installed version is 0.2.0, the log has "Noila 0.2.0 starting" at 05:07:14 UTC and no `start-up failed`, the app database went from schema 1 to 3, and the saved window size and position are the same as after 0.1.1 (960 × 761 at 1122, 212). The theme, the panel widths and the update setting are as the maintainer reported them.

### T3.4 — Editing — 2026-12-16
- Branch `feat/T3.4-editing`, from `feat/T3.3-sort-filter` at `b59ac9a`, under the same exception as T3.1: its pull request is not merged until Checkpoint D passes, and after #34 to #37. The maintainer said "Davom et" on 2026-12-16.
- Scope: MASTER.md §13 T3.4, with §7.5 (the key rule), §7.2 (closing a tab with unapplied edits asks) and §8.2 (production connections). AC: integration tests including the concurrent-change case and the table without a key (below).
- The agent's choices are in ADR-0032:
  - an update locks its row with `SELECT 1 … FOR UPDATE`, found by the key and by the values that the user saw in the changed columns (`<=>`), which must return one row; then the UPDATE may affect one row or none, because MySQL and MariaDB count changed rows. `CLIENT_FOUND_ROWS` was rejected because it changes every statement's count, and the server's info message because it is the server's text;
  - deletes, then updates, then inserts; each statement with a row limit of 2; any warning, another row count or an error rolls back the whole Apply, and the report names the row and the statement;
  - FLOAT, JSON and geometry originals are not compared (`SqlDialect::compares_exactly`); a key of such a type makes the table read-only;
  - binary, BIT, geometry and VECTOR cells and generated columns are read-only until T3.6;
  - on a production connection, Apply shows the statements and asks; closing a tab with staged edits asks; staged edits lock the page.
- Found on the way:
  - Glide's overlay editor needs `<div id="portal">` in `index.html`, and its editor location counts the row numbers' column, unlike its other callbacks: both found by the smoke test, which edited the wrong column and then nothing;
  - the cell editor put the caret before a key typed to open it, so typing "New" gave "ewN": found by the smoke test, fixed by placing the caret after the value;
  - the data tab closed a session that opened after the tab had closed once for each call waiting for it; with two such calls (rows and editing info), it closed it twice. The calls now share one opening;
  - the test stand-in of the grid read a text cell's drawn text, while Glide gives screen readers its data; it now reads the data.
- What was built:
  - `crates/core/src/edit.rs` (new): the edits, `plan_edits`, `apply_plan` and their errors; `driver.rs`: `not_distinct` and `compares_exactly`; `src/tests/edit.rs` (new): 5 tests;
  - `crates/driver-mysql/src/dialect.rs` and `session.rs`: `<=>`, the types that do not compare exactly, and `begin`, `commit` and `rollback`; `src/tests.rs`: 1 test; `tests/int_edit.rs` (new); `tests/int_connect.rs`: transactions instead of `NotSupportedYet`;
  - `apps/desktop/src-tauri/src/edit.rs` (new): `table_editing`, `preview_edits`, `apply_edits`; `edit/tests.rs` (new): 5 tests; `ipc.rs`, `main.rs`, `build.rs`, the capability; `src/ipc/bindings.ts`;
  - `apps/desktop/src/workspace/edit-model.ts` and `EditControls.tsx` (new), `DataView.tsx`: the toolbar, the report, the preview and the production dialog; `tabs-store.ts` and `shell/Workspace.tsx`: the question before closing; `results/DataGrid.tsx`: the cell editor, the marks, the selection and DEFAULT; `grid-theme.ts` and `index.css`: the marks' colors; `index.html`: the editor's portal; `i18n/en.ts`;
  - tests: `edit-model.test.ts` and `DataView.edit.test.tsx` (new), `DataGrid.test.tsx`, `grid-theme.test.tsx`, `Workspace.test.tsx`, `test/fake-data-editor.tsx`; `tests/int_smoke.rs`, and `crates/test-support/src/webdriver.rs` (key actions);
  - docs: ADR-0032, `docs/ARCHITECTURE.md`, `KNOWN_ISSUES.md` (KI-59 to KI-63; KI-49 updated), `CHANGELOG.md`, `CLAUDE.md`.
- Evidence:
  - **integration** (`int_edit`, MySQL 8.0 and 8.4, MariaDB 10.11 and 11.8): a table without a key and a view are read-only (`NoKey`); an update, a delete and an insert applied together, with the largest BIGINT UNSIGNED key, a FLOAT that is not compared, strings with `NO_BACKSLASH_ESCAPES`, and an update to `3.0` of a DECIMAL that holds `3.00`; **the concurrent change**: another session changes the value that the user changed, and the whole Apply rolls back, the delete before it too; a change of another column merges; a row deleted by another session gives `Rows{0}`; a duplicate key gives error 1062 and a rollback; a too-long value gives `Warnings` without strict mode and `Failed` with it; a table with a BINARY(4) key;
  - **Rust**: `noila-core` 5 tests (the SQL and its order, the refusals, applies, rollbacks that name the edit, session failures); `noila-driver-mysql` 1; the app's `edit/tests.rs` 5 (the JSON, the editing info, the preview and its refusals, the outcomes, closing or losing the session);
  - **Vitest**: `edit-model.test.ts` 7, `DataView.edit.test.tsx` 9 (read-only, stage and apply, add, NULL, delete and discard, values that cannot be sent, a rollback report, the server's refusal and warnings, the preview, the production question, a lost connection), `DataGrid.test.tsx` 16 (5 new), `Workspace.test.tsx` 8 (1 new);
  - **end to end** (`int_smoke`): in the real grid, a key typed on row 8's value opens the editor, "New value" is staged and marked "changed", Apply reports "Saved: 0 added, 1 changed, 0 deleted.", the server holds "New value", and closing the tab with a staged new row asks "Discard the edits?";
  - **mutations**, each restored after: without the comparison with the value that the user saw, `int_edit` failed on MySQL 8.4; in the webview, sending the new value as the original failed 3 tests, a restore that does nothing 1, closing without asking 1, and Apply without the production question 1.
- `pnpm check`: 10/10 passed on Windows 11 (Vitest 36 files, 378 tests), after one run that failed `cargo test` on the IPC test's count of commands (36, now 39), updated.
- `pnpm check:int`: 4/4 passed (docker, smoke app, integration tests, leftover containers): 14 test targets, `int_edit` 4 passed in 8.83 s, `int_smoke` 1 passed in 11.32 s; no `noila-test` container left. A run before it failed `int_connect` on 4 servers, which still expected `commit` to be `NotSupportedYet`; the test now runs a transaction of each mode, and passed alone before the full run.
- CHANGELOG: "Added" (editing a table's rows).
- Visual items for the human check, with those of T3.2 and T3.3, in a build of this branch: (1) the marks of changed, new and deleted cells in the light and the dark theme, also on a selected cell; (2) the cell editor over a cell, with a long value and a value with line breaks; (3) the edit toolbar and its line in a narrow window, and the preview dialog with long statements.
- Not verified: Linux and macOS (CI runs `int_edit` and `int_smoke` on Linux), Narrator with the marks and the editor, other display scales, and tables with triggers that change other rows.

### T3.3 — Sort, filter, paginate — 2026-12-16
- Branch `feat/T3.3-sort-filter`, from `feat/T3.2-grid` at `0c6b111`, under the same exception as T3.1: its pull request is not merged until Checkpoint D passes, and after #34, #35 and #36. The maintainer said "Ha, T3.3" on 2026-12-16.
- Scope: MASTER.md §13 T3.3, with §7.1, §7.3, §7.5 and §8.2. AC: the generated SQL is covered by dialect unit tests and integration tests (below).
- The agent's choices are in ADR-0031:
  - `noila-core`'s `Browse` builds the SELECT through `SqlDialect`, which gains `quote_string`, `quote_bytes`, `pagination` and `check_condition`; `TableDescription::row_key` finds the key of §7.5;
  - MySQL strings: quotes doubled, or UTF-8 hex with `_utf8mb4` when the value has a backslash or a control character, so that no SQL mode reads them otherwise; `LIKE` escapes with `!`; numbers as checked number literals; bytes as `X'…'`;
  - the SQL condition is refused with a semicolon or a backslash anywhere, or a comment or an unmatched parenthesis outside strings, so it stays one condition of one SELECT;
  - pages of 100, 500, 1,000 or 5,000 rows, asked with one row more; ordered by the sort, then the table's key; the data tab no longer uses "load more";
  - the webview checks each value at its field; Rust checks again (`FILTER_INVALID`, `CONDITION_INVALID`, `PAGE_SIZE_INVALID`).
- Found on the way:
  - MySQL compares an integer column with a string as doubles, so a filter value of a number column is sent as a number literal: `int_browse` tells 2^53 from 2^53 + 1, and the two largest BIGINT UNSIGNED values apart;
  - the WebDriver harness had no way to type: `AppSession::type_text` sends keys to an element.
- What was built:
  - `crates/core/src/browse.rs` (new): `Browse`, `CheckedBrowse`, the filters, sort keys and errors, `row_key`; `driver.rs`: the dialect's new methods; `tests.rs`: 7 tests;
  - `crates/driver-mysql/src/dialect.rs`: the MySQL literals, pagination and condition check; `src/tests.rs`: 3 tests; `tests/int_browse.rs` (new);
  - `apps/desktop/src-tauri/src/execute/browse.rs` (new): `BrowseRequest` and its check; `execute.rs`: `Query`, the key read before the page, `browse_table` with the request; `execute/tests.rs`: 5 tests; `src/ipc/bindings.ts`;
  - `apps/desktop/src/workspace/browse-model.ts` and `FilterPanel.tsx` (new), `DataView.tsx`: the panel, the sort and the pages; `results/DataGrid.tsx`: the header click and the arrow; `results/execute.ts`: `browseRows`; `i18n/en.ts`;
  - tests: `browse-model.test.ts` (new), `DataView.test.tsx`, `DataGrid.test.tsx`, `execute.test.ts`, `ObjectTree.objects.test.tsx`; `tests/int_smoke.rs` and `crates/test-support/src/webdriver.rs`;
  - docs: ADR-0031, `docs/ARCHITECTURE.md`, `KNOWN_ISSUES.md` (KI-54 to KI-58; KI-40, KI-48 and KI-50 updated), `CHANGELOG.md`, `CLAUDE.md`.
- Evidence:
  - **dialect unit tests**: `noila-core` 7 (every operator, all or any, the condition, sort keys with the row key, values that are not what they claim, the refused condition, the row key's rules); `noila-driver-mysql` 3 (strings in every mode, bytes and pages, 9 accepted and 13 refused conditions with where);
  - **integration** (`int_browse`, MySQL 8.0 and 8.4, MariaDB 10.11 and 11.8): the row keys of a table, a table with only a unique key and a view; each operator; all and any; strings with a quote, a backslash, a tab, Uzbek text and `LIKE`'s wildcards in the default mode, with `NO_BACKSLASH_ESCAPES` and with `ANSI_QUOTES`; numbers beyond 2^53 and a DECIMAL(30,10) exactly; bytes; the condition; sorting with NULLs; pages of 3 that hold each row once in the full order; a table ordered by its unique key; a view without an ORDER BY;
  - **Rust**: `execute/tests.rs`: the request's JSON, its refusals with their codes and the condition's position, the key read before the page with `LIMIT page + 1`, a table whose key cannot be read, and a session lost while reading it, which runs nothing;
  - **Vitest**: `browse-model.test.ts` 4, `DataView.test.tsx` 14 (pages, the header sort, the panel with its checks, Rust's refusal of a condition, a failed page, a lost session), `DataGrid.test.tsx` 11, `execute.test.ts` (`browseRows`);
  - **end to end** (`int_smoke`): the filter panel sorts `texts` by id descending with the condition `id > 6`: "2 rows", row 8 first, "Sorted by id, descending";
  - **mutations**, each restored after: without the rule that writes a string with a backslash in hex, `int_browse` failed on MySQL 8.4 (`Equal a\\b`: no rows); without the webview's number check, 2 tests of `browse-model.test.ts` and `DataView.test.tsx` failed; without the header click's mapping through the column order, the grid's sort test failed; without the return to the first page on Apply, 2 tests of `DataView.test.tsx` failed
- `pnpm check`: 10/10 passed on Windows 11 (Vitest 34 files, 356 tests), after one run that failed ESLint and the type check on three lines of the new tests (an unused helper, a type assertion, an `any` from `expect.objectContaining`), fixed in the tests.
- `pnpm check:int`: 4/4 passed (docker, smoke app, integration tests, leftover containers): 13 test targets, `int_browse` 4 passed in 9.58 s, `int_smoke` 1 passed in 9.78 s; no `noila-test` container left.
- CHANGELOG: "Added" (sorting, filters and pages); the T3.2 entry no longer mentions "Load more".
- Visual items for the human check, with those of T3.2, in a build of this branch: (1) the filter panel, in the light and the dark theme, with three filters and an error at a value; (2) the sort arrow at the right of a header, next to a long column name and a narrow column; (3) the footer's page size and page buttons, at the right of the status line, in a narrow window.
- Not verified: Linux and macOS (CI runs `int_browse` and `int_smoke` on Linux), Narrator with the panel, other display scales, and pages of a table of 1,000,000 rows (T3.7).

### T3.2 — Grid component — 2026-12-16
- Branch `feat/T3.2-grid`, from `feat/T3.1b-app-streaming` at `bee2dcb`, under the same exception as T3.1: its pull request is not merged until Checkpoint D passes, and after #34 and #35. The maintainer said "Start T3.2" on 2026-12-16.
- Scope: MASTER.md §13 T3.2, with §4.1, §7.1, §7.5 and ADR-0005. AC: component tests for the renderers (below); the visual items are listed for the human check (below).
- The review that ADR-0005 asked of T3.2: on 2026-12-16 npm had `latest` 6.0.3 and `beta` 6.0.4-alpha24 (2025-10-08), nothing newer, so Glide stays at 6.0.4-alpha24 (ADR-0030).
- The agent's choices are in ADR-0030:
  - "Open", a double click or Enter on a table or view opens its rows in a data tab; "Show structure" opens the structure, in a tab named "<name> structure";
  - the data tab has a tab session of its own, closed with the tab; Rust writes its `SELECT *` through the dialect (`browse_table`); 1,000 rows, then "Load more";
  - NULL in muted italic, heard as "NULL, no value"; numbers on the right, or on the left when they do not fit; binary and geometry in hex in the monospaced font; TIMESTAMP labeled with the session time zone (`ServerSummary.sessionTimeZone`); text cut at 500 characters with line breaks as "↵";
  - the theme from the app's tokens, converted from OKLCH; copying off until T3.6;
  - `marked` 18 allowed for Glide's peer (`pnpm-workspace.yaml`).
- Found on the way:
  - jsdom has no canvas, so the real `DataEditor` renders nothing in Vitest: the test setup replaces only it, with a stand-in that renders the wrapper's cells;
  - Glide's theme parser reads only `rgb()` and hex, not the app's OKLCH tokens;
  - KI-45 named T3.2 for the column's fraction digits; the values are written in Rust's transport and the fixture has no TIME(3) column, so it moves to T3.6;
  - the agent's visual check found two faults, fixed before the commit: DATETIME(6) values were cut at 170 px, and a number wider than its cell lost its sign and first digits (a negative DECIMAL looked positive);
  - Refresh first unmounted the grid, so it lost its column widths; it now shows the old rows until the new ones come;
  - an explorer-started build still ran elevated, so computer use could not capture it (KI-27); the agent took the screenshots through `tauri-driver` instead.
- What was built:
  - `apps/desktop/src/results/DataGrid.tsx` (new): the wrapper, the NULL and number renderers, the header, resizing and moving; `cell-model.ts`, `grid-theme.ts` and `grid-colors.ts` (new);
  - `apps/desktop/src/workspace/DataView.tsx` (new): the data tab; `tab-parts.tsx` (new): the heading, Refresh and loading line, moved out of `ObjectTabs.tsx`; `tabs-store.ts`, `shell/Workspace.tsx`, `tree/ObjectTree.tsx` and `tree/tree-actions.ts`: the "data" view, its icon and title, "Show structure";
  - `apps/desktop/src/results/execute.ts`: `tableRows`, through `browse_table`;
  - `apps/desktop/src-tauri/src/execute.rs`: `browse_table` and `table_rows_sql`; `sessions.rs`: `ServerSummary.session_time_zone`; `ipc.rs`, `build.rs`, `capabilities/main.json` and `src/ipc/bindings.ts`: the command;
  - tests: `cell-model.test.ts`, `grid-theme.test.tsx`, `DataGrid.test.tsx`, `DataView.test.tsx` (new), `src/test/fake-data-editor.tsx` and `src/test/channel.ts` (new), the tree's and workspace's tests, `execute.test.ts`, `execute/tests.rs`, and `tests/int_smoke.rs`;
  - `eslint.config.mjs`: only the wrapper imports Glide; `package.json`, `pnpm-lock.yaml` and `pnpm-workspace.yaml`: Glide and its peers;
  - docs: ADR-0030, ADR-0002 (update), `docs/ARCHITECTURE.md`, `KNOWN_ISSUES.md` (KI-49 to KI-53; KI-40, KI-41 and KI-43 to KI-48 updated), `CHANGELOG.md`, `CLAUDE.md`.
- Evidence:
  - **Vitest**: 33 files, 348 tests; new: `cell-model.test.ts` 8, `grid-theme.test.tsx` 4, `DataGrid.test.tsx` 10, `DataView.test.tsx` 11; `execute.test.ts` 11;
  - **Rust**: `a_table_is_browsed_with_sql_from_the_dialect`, with names that hold backticks and SQL;
  - **end to end** (`int_smoke`, MySQL 8.4): the data tab of `texts`, its accessibility table with the Uzbek text, "NULL, no value" and the empty string, "8 rows", two sessions on the server and one again after the data tab closed, then "Show structure" and "Show DDL";
  - **visual check by the agent**: screenshots through `tauri-driver` of `all_types`, `texts` and `zero_dates` in the smoke build against the MySQL 8.4 container of `pnpm manual:servers` (a user without a password, made for it), in the light and the dark theme; what they showed is in ADR-0030;
  - **mutations**, each restored: NULL drawn as text, Glide's copy on, the SELECT run after StrictMode's unmount, the old rows dropped on Refresh, and numbers always on the right each failed their tests.
- `pnpm check`: all ten steps pass; exit code 0 (the first run failed Prettier on `Workspace.test.tsx`, edited by a script and not formatted; formatted, then the second run passed). cargo test: `noila` 125 passed and 1 ignored; `noila-core` 11; `noila-driver-mysql` 49 passed and 16 ignored; `noila-secrets` 29 passed and 5 ignored; `noila-ssh` 20 passed and 9 ignored; `noila-storage` 43; `noila-test-support` 14 passed and 7 ignored; Vitest: 33 files, 348 tests.
- `pnpm check:int`: PASS docker, PASS smoke app ("Microsoft Edge WebDriver and the WebView2 Runtime are both 159.0.4402.55"), PASS integration tests, PASS leftover containers. `int_smoke` 1 passed in 9.53 s, `int_execute` 1 in 27.55 s, `int_connect` 4 in 17.18 s, `int_manual_servers` 1 in 15.70 s, `int_metadata` 4 in 8.82 s, `int_ssh_tunnel` 2 in 10.59 s, `int_stream` 4 in 12.00 s, `int_stream_memory` 1 in 35.46 s, `int_os_store` 5 in 3.86 s, `int_tunnel` 9 in 20.06 s, `int_harness` 5 in 13.95 s, `int_ssh_server` 2 in 3.07 s.
- CHANGELOG: "Added" (the data tab) and "Changed" ("Open" shows the rows).
- Visual items for the human check (MASTER.md §13 T3.2 AC), in a build of this branch, light and dark theme, against `pnpm manual:servers`:
  1. The grid's colors match the app: background, header, borders, row numbers, selection and hover, in both themes and after switching the theme.
  2. NULL looks different from an empty cell and from the text "NULL" (`noila_fixture.texts`, rows 5 and 6; `all_types` row 3).
  3. Numbers are on the right; a number too wide for its column (`all_types.c_decimal`, row 2) starts on the left and keeps its sign when the column is made narrow.
  4. Binary and geometry columns use the monospaced font; geometry shows its type and SRID.
  5. Each header shows the name and the type; TIMESTAMP columns show the session time zone, as does the tab's status line.
  6. Resizing a column by its header's edge and moving it by dragging its header feel right; Refresh keeps the widths.
  7. Scrolling is smooth with 1,000 rows and after "Load more" (a table with more than 1,000 rows, such as one made with `INSERT … SELECT`).
  8. Text with line breaks shows "↵"; long text ends with "…"; Uzbek, Cyrillic and emoji draw correctly.
  9. The grid is sharp at 100 %, 125 % and 150 % display scale.
  10. Narrator reads the cells as the arrow keys move, and reads NULL as "NULL, no value".
  11. Ctrl+C in the grid copies nothing yet (KI-49).
- Not verified: Linux and macOS (CI runs `int_smoke` on Linux), how the grid feels with a mouse and the keyboard, other display scales, Narrator, and 1,000,000 rows (T3.7).

### T3.1b — Streaming results to the webview — 2026-12-16
- Branch `feat/T3.1b-app-streaming`, from `feat/T3.1a-driver-streaming` at `93b3f7e`, under the same exception as T3.1a: its pull request is not merged until Checkpoint D passes, and after #34.
- Scope: MASTER.md §13 T3.1, §7.3 and §7.6, the app's part. AC of T3.1 covered here: integration tests for every fixture type through the app, and memory that stays bounded while 1,000,000 rows stream, measured end to end.
- The maintainer's decision: on 2026-12-16 the agent asked how "load more" should work, and the maintainer chose "Qayta ishga tushirish (Recommended)": the SELECT runs again and the rows after those held are added, only for SQL that the app writes (KI-48).
- The agent's choices are in ADR-0029:
  - every outcome is an event of the channel, and the command fails only when the channel cannot be reached;
  - credits: at most 2 chunks unacknowledged, an acknowledgement for each chunk, and the end of the execution after 30 seconds without one;
  - no command timeout for SQL until T4.4 (KI-46); a failed statement's message is logged only at debug level (§7.10);
  - cells as plain JSON values; binary and geometry as their length and a 64-byte preview; the full value with the cell viewer (KI-44); fractions with the value's digits (KI-45); chunks counted in rows (KI-47);
  - `CommandError` gains `position`.
- Found on the way:
  - Tauri's `Channel` has no backpressure: a page that falls behind leaves the chunks in Tauri's queue in the app's process. The test's first page acknowledged chunks while it held one back, so the credit was not seen; the page now holds every acknowledgement and is also busy for 4 seconds, and without the credit the app grew by 28.0 MiB;
  - specta exports `f32` and `f64` as `number | null`, so cells use the `u32` stand-in of ADR-0007 point 6; the first `pnpm check` failed ESLint on the bindings, whose union had `number` three times and whose `acknowledgeRows` returned `void`, so the numbers became one variant and `acknowledge_rows` returns a `Result` like every other command;
  - a server error quotes the SQL near the error, which may hold a password that the log's SQL rules do not see there.
- What was built:
  - `apps/desktop/src-tauri/src/execute.rs` (new), `execute/cells.rs` (new) and `execute/tests.rs` (new, 21 tests): the commands `execute` and `acknowledge_rows`, the credits, the skip of "load more" and the transport rules;
  - `sessions/manager.rs`: `run_sql`, without the command timeout; `error.rs`: `ErrorPosition`; `connections.rs`: the position of a server error; `main.rs`, `ipc.rs`, `build.rs`, `capabilities/main.json` and `src/ipc/bindings.ts`: the two commands;
  - `apps/desktop/src/results/execute.ts` (new) and `execute.test.ts` (new, 10 tests): `execute`, `rerunnableQuery` and `loadMore`;
  - `apps/desktop/src-tauri/tests/int_execute.rs` (new): the end-to-end test;
  - docs: ADR-0029, `docs/perf.md`, `docs/ARCHITECTURE.md`, `KNOWN_ISSUES.md` (KI-44 to KI-48), `CLAUDE.md`.
- Evidence:
  - **end to end** (`int_execute`, 1 passed), the app built for WebDriver on MySQL 8.4.13: every column of `all_types` as the transport rule makes the driver's values, and eleven written out; "load more" gave ids 1,001 to 2,000 after 1 to 1,000, each truncated; a failing batch ended with 1146 after its first statement; 1,000,000 rows, 62.1 MiB of JSON, in order, in 12.4 s with 6 s of pauses; the app's process grew by 0.8 MiB, and 1 chunk came while the acknowledgements were held (`docs/perf.md`);
  - **mutations**, each restored and compared: without the credit, two unit tests failed, and `int_execute` saw 200 chunks while the acknowledgements were held and 28.0 MiB of growth; without the 2^53 check, and without the skip, one unit test failed each; with the message logged at info level, the logging test failed;
  - **unit tests**: 21 in `execute/tests.rs`, and the position in `error.rs`'s serialization test; Vitest: 10 in `results/execute.test.ts`.
- `pnpm check`: all ten steps pass; exit code 0 (the first run failed ESLint on the bindings, see above). cargo test: `noila` 124 passed and 1 ignored; `noila-core` 11; `noila-driver-mysql` 49 passed and 16 ignored; `noila-secrets` 29 passed and 5 ignored; `noila-ssh` 20 passed and 9 ignored; `noila-storage` 43; `noila-test-support` 14 passed and 7 ignored; Vitest: 29 files, 314 tests.
- `pnpm check:int`: PASS docker, PASS smoke app ("Microsoft Edge WebDriver and the WebView2 Runtime are both 159.0.4402.55"), PASS integration tests, PASS leftover containers. `int_execute` 1 passed in 32.05 s, `int_smoke` 1 in 11.19 s, `int_connect` 4 in 20.43 s, `int_manual_servers` 1 in 15.24 s, `int_metadata` 4 in 9.65 s, `int_ssh_tunnel` 2 in 10.62 s, `int_stream` 4 in 10.29 s, `int_stream_memory` 1 in 40.31 s, `int_os_store` 5 in 4.28 s, `int_tunnel` 9 in 20.47 s, `int_harness` 5 in 12.93 s, `int_ssh_server` 2 in 3.16 s. Then `int_execute` once more with `--nocapture` on the same build, for the numbers in `docs/perf.md`: 1 passed in 26.99 s.
- CHANGELOG: no user-visible change (`Changelog: skip`); no UI runs SQL yet.
- Not verified: Linux and macOS (the pull request's CI runs `pnpm check:int` on Linux), release builds and throughput (T3.7), the webview's own memory (T3.7), results through an SSH tunnel, MariaDB through the app (its values are covered by the driver's tests).

### T3.1a — Streaming execution in the MySQL driver — 2026-12-16
- Branch `feat/T3.1a-driver-streaming`, started at the maintainer's "Ha, T3.1ni boshla" on 2026-12-16, from `main` at `63386db`, before Checkpoint D passed (the exception under "Now"). Its pull request, #34, waited for Checkpoint D, which closed on 2026-12-24; then `main` was merged into the branch, with conflicts only in `KNOWN_ISSUES.md` and this file.
- Scope: MASTER.md §13 T3.1, §7.3 and §7.5, the driver's part. T3.1 is split into T3.1a and T3.1b because it is larger than a day; the maintainer was told on 2026-12-16 (ADR-0028). AC of T3.1 covered here: integration tests for every fixture type, and memory that stays bounded while 1,000,000 rows stream, measured in the driver. Left for T3.1b: the `Channel`, backpressure from the webview, "load more" and the transport rules, and the end-to-end measurement.
- The agent's choices are in ADR-0028:
  - every statement runs as text (`query_iter`), and each value is read by its column's type, flags and character set, with no conversion;
  - chunks of `chunk_rows`; the next row is read only after the sink has taken the chunk;
  - rows past the row limit are read and dropped, so that the statement ends at once and its locks go; a pause at the limit was not chosen, because the open statement would hold metadata locks and the server drops it after `net_write_timeout`;
  - a result set's warnings are reported as unknown when the next statement has no result set; `StatementStatus::warnings` became `Option<u32>`;
  - after a sink failure the rest of the batch is read and dropped; statement timeouts return `NotSupportedYet` until T4.4;
  - memory is measured with `memory-stats` 1.2.0 (tests only), because the workspace forbids the `unsafe` code of a counting allocator.
- Found on the way:
  - `mysql_async`'s `QueryResult::next()` returns the end of a result set only after it has read the next statement's reply, whose OK packet replaces the result set's warnings; and an error in that reply cannot be told from an error in a row (KI-42);
  - a `QueryResult` that is dropped unread is read by the connection's next query, which then reports its errors: the first version of the failing-sink test passed without the drain, so the test now ends its batch with a failing statement;
  - the WebView2 Runtime was updated to 159.0.4402.55 overnight, so the first `pnpm check:int` failed its "smoke app" step on the WebDriver version (its tests passed); `pnpm webdriver:setup` installed Microsoft Edge WebDriver 159.0.4402.55, signed by Microsoft, into `target/webdriver`.
- What was built:
  - `crates/driver-mysql/src/values.rs` (new), with `values/tests.rs` (new, 14 tests): `ColumnReader`, the type names and the values of the text protocol;
  - `crates/driver-mysql/src/execute.rs` (new): the batch, chunks, the row limit, statuses and the drain;
  - `session.rs`: `execute_stream`; `lib.rs`: the crate's description;
  - `crates/core/src/exec.rs`: `StatementStatus::warnings` is `Option<u32>`;
  - tests: `crates/driver-mysql/tests/int_stream.rs` (new) and `int_stream_memory.rs` (new); `memory-stats` in the crate's development dependencies;
  - docs: ADR-0028, `docs/perf.md` (new), ADR-0001, `docs/ARCHITECTURE.md`, `KNOWN_ISSUES.md` (KI-40 to KI-43), `CLAUDE.md`.
- Evidence:
  - **integration tests** (`int_stream`, 4 passed in 9.65 s), on MySQL 8.0.46 and 8.4.13 and MariaDB 10.11.20 and 11.8.10: every column of `all_types` in its three rows, as the expected values per flavor say (MySQL's JSON normalized and typed `JSON`, MariaDB's as written and typed `TEXT`); the spatial values equal the server's `ST_SRID` and `ST_AsBinary`, and POINT(1 2) equals its WKB written by hand; MariaDB's INET6, UUID, INET4 and VECTOR; `texts`, `zero_dates` and `no_primary_key`; chunks of 1,000 (1,000, 1,000, 500) and of 7; the default limit with the next statement still run, a limit of the row count, a limit of 0, an empty result; the statuses of a six-statement batch, with the warning of `SELECT 1/0` kept before a result set and at the end, and unknown before `UPDATE` and `DO 1`; an error in the second statement of a batch and in the first, with the next call unaffected; a failing sink, after which the batch's INSERT ran and its missing table did not affect the next call; a statement timeout refused; a call dropped after 500 ms, after which the session is closed;
  - **mutations**: always reading the status after a result set, stopping at the row limit instead of reading on, and not draining after a sink failure each made `int_stream` fail on MySQL 8.4 (the last one after the test was strengthened); `execute.rs` was restored and compared;
  - **memory** (`int_stream_memory`, 1 passed in 41.24 s): 1,000,000 rows, 203.3 MiB of values, streamed in 8.9 s on MySQL 8.4.13 and 9.1 s on MariaDB 11.8.10 with a 2-second pause; the process grew by 0.5 MiB and 0.3 MiB, and not during the pause; the default limit took 2.7 s and 3.2 s (`docs/perf.md`);
  - **unit tests**: 14 in `values/tests.rs`.
- `pnpm check`: all ten steps pass; exit code 0. cargo test: `noila` 103 passed and 1 ignored; `noila-core` 11; `noila-driver-mysql` 49 passed and 16 ignored; `noila-secrets` 29 passed and 5 ignored; `noila-ssh` 20 passed and 9 ignored; `noila-storage` 43; `noila-test-support` 14 passed and 7 ignored; Vitest: 28 files, 304 tests.
- `pnpm check:int`, after `pnpm webdriver:setup`: PASS docker, PASS smoke app ("Microsoft Edge WebDriver and the WebView2 Runtime are both 159.0.4402.55"), PASS integration tests, PASS leftover containers. `int_smoke` 1 passed in 9.32 s, `int_connect` 4 in 17.14 s, `int_manual_servers` 1 in 15.64 s, `int_metadata` 4 in 9.34 s, `int_ssh_tunnel` 2 in 9.64 s, `int_stream` 4 in 9.65 s, `int_stream_memory` 1 in 41.24 s, `int_os_store` 5 in 4.15 s, `int_tunnel` 9 in 19.71 s, `int_harness` 5 in 13.22 s, `int_ssh_server` 2 in 3.05 s.
- CHANGELOG: no user-visible change (`Changelog: skip`); no UI runs SQL yet.
- Not verified: release builds, Linux and macOS (the pull request's CI runs `pnpm check:int` on Linux); results through an SSH tunnel; a server error in the middle of a result set's rows; MariaDB's `… RETURNING`. The release binary was not rebuilt: the new dependency is for tests only.

### Checkpoint D, part 2 — v0.2.0 tagged, built and checked — 2026-12-15
- Script: `docs/manual-tests/v0.2.md`, steps 2.1 to 2.3; the results are also in its "Results" table.
- Steps 2.1 and 2.2: the maintainer created the annotated tag `v0.2.0` ("Noila 0.2.0") on `63386db` and pushed it on 2026-12-15 at 10:41:39 UTC ("Teg push qildim", I pushed the tag).
- Step 2.3: [run 49521280866](https://github.com/NoilaDB/noila/actions/runs/49521280866), attempt 1. `draft release` passed at 10:41:59 UTC. The `bundle` jobs then waited for the `release` environment: the maintainer reported approving it twice, but the approvals API stayed empty and the run kept waiting; after the agent's step-by-step instructions (Review deployments, select `release`, Approve and deploy) the third approval, by Erkinbek, was recorded, and the bundle jobs started at 11:46:16 UTC. `bundle` on Windows, Linux and macOS and `checksums` passed (finished at 12:05:50 UTC); `PASS runtime-deps` in each bundle job and `PASS release assets` in `checksums`. The agent did not approve the environment.
- The agent's check of the draft ("Draftni tekshir", "Run finished, check"), on downloads in a new scratch folder outside the repository; nothing was run:
  - the draft is "Noila 0.2.0", tag `v0.2.0`, not a pre-release; its text is identical to the 0.2.0 section of `CHANGELOG.md` (58 lines), compared with `releaseNotes` from `scripts/lib/release-info.mjs`, before and after the bundle jobs;
  - the 11 files of step 2.3, with the sizes the API gives; `sha256sum --check --strict SHA256SUMS.txt`: OK for all 10 listed files, none missing or extra;
  - the four `.sig` files and every signature in `latest.json` verified against the public key in `tauri.conf.json` (key ID 534ADD5776746771) with the throwaway script of Checkpoint C: Ed25519 over the file's BLAKE2b-512 hash, and the global signature over the trusted comment. A copy of the Windows installer with one bit changed was refused ("file false"), and so was its `.sig` with the trusted comment changed to version 0.2.1 ("comment false"). As in v0.1.x, the trusted comment of the macOS signature names `Noila.app.tar.gz`;
  - `latest.json`: version 0.2.0, `pub_date` 2026-12-15T12:05:18Z; 11 platform entries, including the six required ones; each URL is a REST API URL of an asset of this release (ADR-0014), and each signature equals the asset's `.sig` file; the notes are equal to the 0.2.0 section. `checkUpdaterManifest` from `scripts/lib/release-info.mjs` returned ok.
- Not covered by this check: the installers themselves, which the maintainer installs and tests in parts 4 to 11.

### Checkpoint D, part 1 — v0.2.0 prepared — 2026-12-15
- Started at the maintainer's "Start part 1" on 2026-12-15, after #32 was merged; branch `chore/release-v0.2.0` from `main` at `32954bc`. Script: `docs/manual-tests/v0.2.md`, step 1.1.
- `KNOWN_ISSUES.md` and the status line of `README.md` reviewed once more: no change needed after T2.10.
- Found and fixed: the first run of `pnpm release:prepare 0.2.0` cut two entries of the release notes' "Known issues" short. `openKnownIssues` in `scripts/lib/release-prepare.mjs` ended an entry's detail at the first blank line, so the paragraph after the bullet list of KI-28 (only OpenSSH 10 is tested, the passphrase must be saved) and of KI-32 (MariaDB 10.11 cannot show such a table's DDL) was dropped. Now a blank line ends the detail only when the next line is not indented. Two new fixture entries test it: a list with an indented paragraph after it, and text after a blank line that is not indented. Without the fix the two tests of `openKnownIssues` and `knownIssuesSection` fail; with it the 17 tests of the file pass. The generated files of the first run were restored, and `pnpm release:prepare 0.2.0` ran again after the fix was committed.
- `pnpm release:prepare 0.2.0` (after the fix, commit `1a4dcb1`): "Known issues: 32 open entries copied from KNOWN_ISSUES.md", "Release notes for 0.2.0: 58 lines", "PASS release:prepare 0.2.0 (2026-12-15)". The version is 0.2.0 in `Cargo.toml`, in the seven workspace packages of `Cargo.lock` and in nothing else there, in `tauri.conf.json` and in both `package.json` files. `CHANGELOG.md` has `## [0.2.0] - 2026-12-15` with the Added, Changed and Fixed entries of Phase 2 and "Known issues" at its end, an empty `[Unreleased]`, and the link references `v0.1.1...v0.2.0` and `v0.2.0...HEAD`. A script compared each of the 32 entries with its detail in `KNOWN_ISSUES.md`: no differences.
- `pnpm check`: all ten steps pass. `pnpm check:int`: PASS docker, smoke app, integration tests and leftover containers; `int_smoke` 1 passed in 10.18 s.
- Merged: pull request #33, `chore(release): v0.2.0`, head `07419ee`:
  - CI passed: runs 49507851818 (`check` on Windows and Linux, `check:int (ubuntu-22.04)`), 49507851809 (`changelog`) and 49507851816 (the release dry runs on Windows, Linux and macOS);
  - squash-merged by the agent at the maintainer's "Check and merge" on 2026-12-15 at 09:38:02 UTC, as `63386db`; the branch was deleted on GitHub and locally. CI on `main` for `63386db` passed (run 49509760722).

### T2.10 — Phase close — 2026-12-15
- Branch `docs/T2.10-phase-close`, started at the maintainer's "Start T2.10" on 2026-12-15, from `main` at `d513dfc`.
- Scope: MASTER.md §13 T2.10: "Phase close. Manual test script, docs, Known issues. Checkpoint D." §12: at Checkpoint D the maintainer runs the script on Windows 11, reviews the known issues, and tags and publishes the release.
- The maintainer's answers before work started (2026-12-15), all three the recommended options:
  - servers: "Yordamchi buyruq (Recommended)": a new `pnpm manual:servers` starts the `noila-test` servers with the test data, prints how to connect, ends Noila's connections when asked, and removes everything at the end. The answer said "when Enter is pressed"; the helper reads commands instead, and `quit` or Ctrl+C removes everything, because it also needs `kill`, `hostkey`, `pause` and the rest while it runs (ADR-0027, option 2a);
  - release: "Draft'dan o'rnatish (Recommended)": as for v0.1, the v0.2.0 draft is checked as not offered in v0.1.1 (KI-18), installed over v0.1.1, tested, then published;
  - platforms: "Faqat Windows 11 (Recommended)": Linux and macOS stay untested at this checkpoint (KI-2, KI-15).
- What was built:
  - `crates/test-support/src/manual.rs` (new): `ManualServers`, which starts MySQL 8.0, MySQL 8.4 and MariaDB 11.8 with test certificates and MariaDB 10.11 without TLS, loads `noila_meta` next to `noila_fixture`, adds the account `noila_x509` (`REQUIRE X509`, random password) on the three servers with TLS, starts the SSH server with forwarding to the four, writes the CA, a second CA, the client certificate and key and two SSH keys into `target/manual-servers`, prints the report, and has `clients`, `kill_clients`, `aborted_clients`, `replace_host_keys`, `pause_ssh`, `resume_ssh` and `stop`;
  - `crates/test-support/src/bin/manual-servers.rs` (new): the command loop of `pnpm manual:servers`, reading standard input on its own thread and stopping at `quit` or Ctrl+C; it ignores the byte order mark that a pipe from PowerShell sends first;
  - `crates/driver-mysql/tests/int_manual_servers.rs` (new): one integration test of the helper, as the script uses it;
  - `docs/manual-tests/v0.2.md` (new): the Checkpoint D script in twelve parts, what it does not cover, the coverage of the Phase 2 acceptance criteria, and an empty results table;
  - `apps/desktop/src-tauri/tests/int_smoke.rs`: a failed step also prints every row of the tree and the page's recorded events, and the "Reconnect" menu is opened 40 pixels right of the "Refresh" one (KI-39); `crates/test-support/src/webdriver.rs`: `context_click` and `click_actions` take an offset from the element's center;
  - `README.md`: the status line for v0.2, a "Saved connections" section (where connections, secrets and trusted host keys are kept), and the uninstaller's note on Credential Manager (KI-38).
- Acceptance criterion and evidence:
  - **manual test script, docs, known issues:** `docs/manual-tests/v0.2.md` with the table "Coverage of the Phase 2 acceptance criteria", which maps each criterion of T2.1 to T2.10 and Checkpoint D to its evidence and to the steps that check it again. Every expected text in it was compared with `apps/desktop/src/i18n/en.ts`, the driver's error messages and the tree's code; that comparison corrected the first draft in many places, such as the databases of part 8 (`noila_empty` was missing), the TLS failure texts, and the order of the `kill` steps in part 10, whose sessions on other servers are lost too. The known issues were reviewed: KI-38 and KI-39 added, KI-2, KI-18, KI-27 and KI-36 updated.
- Also found:
  - on `main`, CI run 49464765319 for the T2.9 merge `d513dfc`: `check (windows-latest)` and `check (ubuntu-22.04)` passed; `check:int (ubuntu-22.04)` failed in `int_smoke`, the second Linux failure after Reconnect. Its new output showed the connection's row connected and collapsed, and the app's log a successful reconnect and no Disconnect, so the test now records the page's events for the next failure (KI-39, ADR-0027 point 4);
  - the cause, from the first CI run of pull request #32 (run 49483131088, head `878d2c4`), whose `check:int (ubuntu-22.04)` failed the same way and printed the events. WebKitWebDriver 2.50 sends a right click's release as a release of the main button: the second right-click on the connection, for "Reconnect", came as `mousedown button 2 detail 2`, then `mouseup`, `click` and `dblclick` of button 0 with detail 2, and the row's `aria-expanded` went from true to false. The two right-clicks at one point had become a double click, which collapses a connection. This also shows that T2.9's reasoning was wrong: WebDriver's click count does not reset for the right button when the button before it was the right one too. The fix opens the second menu 40 pixels from the first (`context_click` takes the offset), so the two are never one double click; the maintainer chose to fix it in this pull request ("Fix it here");
  - Python on this machine writes CRLF line endings; files changed with it were converted back to LF before the checks.
- Checks run:
  - `int_manual_servers`: 1 passed in 18.27 s, no container left. With the second CA written as `ca.pem` it failed as it should ("TLS failed: invalid peer certificate: UnknownIssuer"), then the line was restored;
  - `pnpm manual:servers` with its commands piped in: `clients`, `kill`, `aborted`, `hostkey`, `pause`, `resume`, `help` and `quit` each answered; afterwards no `noila-test` container and no `target/manual-servers`. A second run checked the aligned columns, the path without `..`, and that the first command after the byte order mark answers;
  - `int_smoke` with the step after Reconnect changed to a table that does not exist, three times on Windows: twice it failed at that step and printed the tree's 14 rows and the events, and once it failed earlier, at the click on "Refresh", with "stale element reference" (KI-39). The step was restored.
- `pnpm check`: all ten steps pass; exit code 0. cargo test: `noila` 103 passed and 1 ignored, and `int_smoke` 1 ignored; `noila-core` 11; `noila-driver-mysql` 35 passed and 11 ignored (`int_manual_servers` is new); `noila-secrets` 29 passed and 5 ignored; `noila-ssh` 20 passed and 9 ignored; `noila-storage` 43; `noila-test-support` 14 passed and 7 ignored. Vitest: 28 files, 304 tests. The R1 check scanned 281 text files.
- `pnpm check:int`: PASS docker, PASS smoke app ("Microsoft Edge WebDriver and the WebView2 Runtime are both 158.0.4370.61"), PASS integration tests, PASS leftover containers. `int_smoke` 1 passed in 10.05 s, `int_connect` 4 in 18.34 s, `int_manual_servers` 1 in 16.12 s, `int_metadata` 4 in 9.65 s, `int_ssh_tunnel` 2 in 10.72 s, `int_os_store` 5 in 3.76 s, `int_tunnel` 9 in 19.60 s, `int_harness` 5 in 12.85 s, `int_ssh_server` 2 in 3.33 s.
- After the smoke test's fix: `pnpm check` again all ten steps pass (`noila-test-support` 14 passed, with the offsets checked in `click_actions`); `pnpm check:int` again PASS docker, smoke app, integration tests and leftover containers, `int_smoke` 1 passed in 9.99 s. On Linux the fix is checked by this pull request's CI.
- Not verified: the script itself in the installed app (Checkpoint D); the helper on Linux and macOS.
- Known issues: KI-38 and KI-39 added; KI-2, KI-18, KI-27 and KI-36 updated. CHANGELOG: the README's saved-connections and uninstall notes, under Added.
- Decisions: ADR-0027 is new. `docs/ARCHITECTURE.md` gets `manual.rs` and ADR-0027. `CLAUDE.md` and `CONTRIBUTING.md`: the `pnpm manual:servers` row.
- Also recorded here: the merge of #31 (T2.9), in the T2.9 entry.
- Merged:
  - pull request #32, head `762a00b` (commits `878d2c4`, `762a00b`). On `878d2c4`, `check:int (ubuntu-22.04)` failed in `int_smoke` (CI run 49483131088), the third Linux failure, and printed the events that showed the cause; `762a00b` fixed the test, at the maintainer's "Fix it here". On `762a00b` the 4 required checks passed: `check (windows-latest)`, `check (ubuntu-22.04)` and `check:int (ubuntu-22.04)`, whose `int_smoke` passed in 26.20 s (CI run 49486711273), and `changelog` (run 49486711215); the release dry runs on Windows, Ubuntu and macOS passed too (run 49486711253);
  - squash-merged by the agent at the maintainer's "Check and merge" on 2026-12-15 at 08:12:21 UTC, as `32954bc`; the branch was deleted on GitHub and locally. CI on `main` for `32954bc` passed (run 49495073173). Recorded in Checkpoint D's change.
- Files:
  - root: `CHANGELOG.md`, `CLAUDE.md`, `CONTRIBUTING.md`, `KNOWN_ISSUES.md`, `README.md`, `package.json`;
  - `apps/desktop/src-tauri/tests/int_smoke.rs`;
  - `crates/driver-mysql/tests/int_manual_servers.rs` (new), `crates/driver-mysql/tests/sql/noila_meta.sql`;
  - `crates/test-support/`: `Cargo.toml`, `src/lib.rs`, `src/manual.rs` (new), `src/bin/manual-servers.rs` (new);
  - docs: `docs/ARCHITECTURE.md`, `docs/adr/0027-phase-2-close.md` (new), `docs/manual-tests/v0.2.md` (new), this file.

### T2.9 — Session manager — 2026-12-15
- Branch `feat/T2.9-session-manager`, started at the maintainer's "Pr ni birlashtirib davom et" on 2026-12-14, from `main` at `46683f3`.
- Scope: MASTER.md §13 T2.9 and §7.2: a metadata session and per-tab sessions, reconnect, clean shutdown. AC: tests for dropped connections and for shutdown with open sessions.
- The maintainer's answers before work started (2026-12-15), all three the recommended options:
  - tab sessions: "Rust'da tayyorlash (Recommended)": built and tested in Rust, with commands but no UI; the structure and DDL tabs stay on the metadata session, and Phase 3's data and query tabs are the first to use tab sessions;
  - drop detection: "Ishlatganda (Recommended)": found when the session is next used, nothing sent in the background, with a time limit for each command; then the connection is marked lost and Reconnect is offered;
  - shutdown: "Jim yopish (Recommended)": every session and tunnel closes at exit, waiting a few seconds at most, without asking.
- The agent's choices are in ADR-0026:
  - a slot per session (open, lost or closed), each with its own lock; a connection's sessions share its SSH tunnel;
  - `CONNECTION_LOST` for every command on a lost session, without calling the driver; 60 seconds for each command; reconnecting only at the user's request;
  - closing at `RunEvent::Exit`, within 3 seconds, 2 for each session;
  - the shutdown test closes the window from the page; only the smoke build has the capability for that (`webdriver-close`).
- Found on the way:
  - the smoke test's first run on Windows failed at the quit step: `Aborted_clients` was 2, not 1. The app's log had "there is no reactor running, must be called from the context of a Tokio 1.x runtime" at `main.rs`: the exit handler made its `tokio::time::timeout` before entering the async runtime, so the app panicked at exit and its connection was closed by the operating system. The time limit is now made inside `block_on`, and the test passes. The lost-connection and reconnect steps had passed in that run;
  - `KILL` on an idle connection gives `ConnectionLost` on the next command, on all four servers; no server error comes first, so the driver needed no change;
  - `mysql_async`'s `Conn` has no `Drop` that says goodbye to the server: a session dropped without `close()` is counted in `Aborted_clients`, which is what the clean-close tests measure.
- What was built:
  - `apps/desktop/src-tauri/src/sessions/manager.rs` (new) with `sessions/manager/tests.rs` (new): `Sessions`, `Target`, `run` with the time limit and the lost state, `open`, `reconnect`, `open_tab`, `reconnect_tab`, `close_tab`, `close` and `close_all`;
  - `sessions.rs`: the commands go through the manager; new commands `reconnect_connection`, `open_tab_session`, `reconnect_tab_session` and `close_tab_session`, with `TabSession` and `TabSessionOutcome`; in `ipc.rs`, `build.rs`, `capabilities/main.json` (33 permissions) and `bindings.ts`;
  - `main.rs`: the app is built, then run with an exit handler that closes every connection;
  - `Cargo.toml`: `tokio` gets `rt` and `time`, and `test-util` as a development dependency;
  - the UI: the `lost` state in `tree-store.ts` and `tree-model.ts`; `reconnectConnection` and the shared connect loop in `tree-actions.ts`; the "Connection lost" row, the connection's lost mark and Reconnect in `ObjectTree.tsx`; Reconnect in a failed tab in `ObjectTabs.tsx`; new messages in `i18n/en.ts`;
  - tests: `killed_connection` and `clean_close` in `crates/driver-mysql/tests/int_connect.rs`; the KILL, Reconnect and quit steps in `tests/int_smoke.rs`; `AppSession::execute` in `crates/test-support/src/webdriver.rs`; `APP_CAPABILITIES` and `SMOKE_CAPABILITY` in `scripts/lib/webdriver.mjs`.
- Evidence:
  - **WebDriver smoke test** (`int_smoke`), on Windows 11 with WebView2 158.0.4370.61 and MySQL 8.4.13 in a `noila-test` container: passed in 10.18 s in `pnpm check:int`. After T2.8's steps, the test found the app's one connection in the server's process list and `KILL`ed it. Refresh from the connection's menu showed "Connection lost", and no other connection appeared. Reconnect from the menu listed `texts` again under the expanded Tables folder, on one new connection. Closing the window quit the app: its connection left the process list, and `Aborted_clients` stayed the same;
  - **driver integration tests** (`int_connect`, 4 passed in 18.66 s, and again in 18.64 s after a clippy fix): on MySQL 8.0 and 8.4 and MariaDB 10.11 and 11.8, three times each, `KILL` made the next `list_databases` fail with `ConnectionLost` and the one after with `SessionClosed`; three sessions closed with `close()` left `Aborted_clients` unchanged, and one dropped session raised it by one. With `close()` replaced by `drop`, the test failed on MySQL 8.4 ("left: 8, right: 5"); the file was restored;
  - **Rust unit tests**: 16 in `sessions/manager/tests.rs`, with a fake session that answers, fails with a server error, loses its connection or never answers: not open; one connect for later opens; an unknown host key or a failure leaves it closed; two opens at once connect once; a server error keeps the session; a lost connection is marked lost, and no command reaches the driver again; a command without an answer loses the session after exactly 60 s (paused clock); reconnecting replaces a lost session and leaves an open one; a failed or refused reconnect keeps it lost; reconnecting a closed connection opens it; tab sessions need an open connection, are lost and reconnected on their own, and close; closing a connection closes its sessions, and one with a lost session closes the rest; closing waits for a running command; quitting closes every session of every connection; quitting waits at most 2 s for a session that does not close. 1 new in `sessions/tests.rs`: the outcomes' wire format;
  - **component tests**, with a mocked IPC layer, 3 new: the tree marks a lost connection, runs nothing again, does not open it when expanded, and reconnects with Enter on its row, then loads the databases and the expanded folder; a failed reconnect (F5) and a refused host key (the menu) keep it lost, and the menu's Reconnect then works; a lost structure or DDL tab shows the message and its reason, offers Reconnect instead of Try again, and loads again after it;
  - **script tests**: `smokeConfig` keeps the app's capabilities, adds `webdriver-close`, and names every capability file; the app's own configuration has no `allow-close`.
- `pnpm check`: all ten steps pass; exit code 0. cargo test:
  - `noila` 103 passed and 1 ignored, and `int_smoke` 1 ignored;
  - `noila-core` 11;
  - `noila-driver-mysql` 35 passed and 10 ignored;
  - `noila-secrets` 29 passed and 5 ignored;
  - `noila-ssh` 20 passed and 9 ignored;
  - `noila-storage` 43;
  - `noila-test-support` 14 passed and 7 ignored;
  - Vitest: 28 files, 304 tests.
- `pnpm check:int`: PASS docker, PASS smoke app ("Microsoft Edge WebDriver and the WebView2 Runtime are both 158.0.4370.61"), PASS integration tests, PASS leftover containers. `int_smoke` 1 passed in 10.18 s, `int_connect` 4 in 18.66 s, `int_metadata` 4 in 9.30 s, `int_ssh_tunnel` 2 in 10.53 s, `int_os_store` 5 in 4.06 s, `int_tunnel` 9 in 20.40 s, `int_harness` 5 in 14.14 s, `int_ssh_server` 2 in 3.36 s.
- Release binary: `pnpm tauri build --no-bundle` built `target/release/noila.exe` (26.4 MB) in 37 s; `node scripts/runtime-deps.mjs`: PASS, 30 direct dependencies, all on the Windows list of `docs/runtime-deps.md`.
- Not verified:
  - the new tests on Linux, before the pull request's CI;
  - macOS;
  - an SSH tunnel that drops in the running app: the manager takes the tunnel's reason when it has one, which only the unit tests' fake sessions reach;
  - a silent network drop, which the unit tests cover with a session that never answers;
  - tab sessions in a running app, because no tab uses them before Phase 3.
- Known issues: KI-33 closed; KI-37 added; KI-36 updated. CHANGELOG: lost connections with Reconnect, and closing at exit, under Added.
- Decisions: ADR-0026 is new. ADR-0025 gets a T2.9 update, and its Not-verified Linux bullet is now verified. `docs/ARCHITECTURE.md` gets `sessions/manager.rs`, the lost and reconnect flow, and ADR-0026. `CLAUDE.md`: the `pnpm check:int` row.
- Also recorded here: the merge of #30 (T2.8), in the T2.8 entry.
- Merged:
  - pull request #31, head `aed243e` (commits `fde1f86`, `aed243e`). On `fde1f86`, `check:int (ubuntu-22.04)` failed once in `int_smoke` (CI run 49451641935): after Reconnect, `texts` was not listed at level 4 within 20 s. `aed243e` made a failed step print the tree's text and the app's log. On `aed243e` the 4 required checks passed: `check (windows-latest)`, `check (ubuntu-22.04)` and `check:int (ubuntu-22.04)` (CI run 49463461212), and `changelog` (run 49463461214);
  - release dry runs (run 49463461198): Windows, Ubuntu and macOS passed; macOS finished after the merge. It is not a required check;
  - squash-merged by the agent at the maintainer's "Check and merge" on 2026-12-15 at 04:39:29 UTC, as `d513dfc`, knowing about the one failure. GitHub shows the merge as by Erkinbek, because `gh` uses the maintainer's token. The branch was deleted on GitHub and locally. CI on `main` for `d513dfc` (run 49464765319) then failed in `int_smoke` on Linux in the same step (KI-39, T2.10). Recorded in T2.10's change.
- Files:
  - root: `CHANGELOG.md`, `CLAUDE.md`, `KNOWN_ISSUES.md`;
  - `apps/desktop/src-tauri/`: `Cargo.toml`, `build.rs`, `capabilities/main.json`, `src/ipc.rs`, `src/main.rs`, `src/sessions.rs`, `src/sessions/tests.rs`, `src/sessions/manager.rs` (new), `src/sessions/manager/tests.rs` (new), `tests/int_smoke.rs`;
  - `apps/desktop/src/`: `i18n/en.ts`, `ipc/bindings.ts`, `shell/Workspace.test.tsx`, `tree/ObjectTree.tsx`, `tree/ObjectTree.objects.test.tsx`, `tree/tree-actions.ts`, `tree/tree-model.ts`, `tree/tree-store.ts`, `workspace/ObjectTabs.tsx`;
  - `crates/driver-mysql/tests/int_connect.rs`, `crates/test-support/src/webdriver.rs`;
  - `scripts/lib/`: `check-int.test.mjs`, `webdriver.mjs`, `webdriver.test.mjs`;
  - docs: `docs/ARCHITECTURE.md`, `docs/adr/0025-object-tree.md`, `docs/adr/0026-session-manager.md` (new), this file.

### T2.8 — Object tree UI — 2026-12-14
- Branch `feat/T2.8-object-tree`, started by the maintainer on 2026-12-14 ("Ha, boshla"), from `main` at `5ca242e`.
- Scope: MASTER.md §13 T2.8: lazy loading, refresh, filter, and a context menu with open, copy name and show DDL. AC: component tests with a mocked IPC layer, and a WebDriver smoke test that opens a table from the tree.
- The maintainer's answers before work started (2026-12-14), all three the recommended options:
  - WebDriver tools: "Repo ichiga (Recommended)": a script installs them into `target/webdriver`, nothing system-wide; Microsoft Edge WebDriver at the WebView2 Runtime's version from Microsoft; `webkit2gtk-driver` and `xvfb` on CI Linux;
  - the tree: "Ulanish ichida (Recommended)": one tree, a connection expands into databases, folders and objects; Enter or a double click connects, editing moves to F2 and the menu;
  - open: "Tuzilma tab (Recommended)": a workspace tab with columns, indexes and foreign keys; the grid joins it in v0.3.
- The agent's choices are in ADR-0025:
  - one metadata session per open connection in `sessions.rs`, until T2.9, with `CONNECTION_NOT_OPEN` and one retry in the UI;
  - a flat ARIA tree with a roving tab stop, built from the store by a pure function;
  - structure and DDL tabs that stay mounted while hidden;
  - the smoke build's configuration made from `tauri.conf.json` by the script, with `--remote-debugging-port=0` for WebView2 only there.
- Found on the way:
  - WebView2 ignores `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`, which Edge WebDriver uses to ask for its port, because wry always passes arguments of its own. The first smoke run failed with "DevToolsActivePort file doesn't exist". The agent started the test build with the variable set and read the WebView2 browser process's command line: wry's arguments, without the variable's. `WEBVIEW2_USER_DATA_FOLDER` was used. Hence ADR-0025 point 6;
  - the smoke test's `reqwest` is built with `rustls-no-provider` through the updater's feature, so the test installs the `ring` provider as `main` does (ADR-0006).
  - the first CI run of the pull request (run 49326460467) failed in `check:int (ubuntu-22.04)` at `pnpm webdriver:setup`: "FAIL  WebKitWebDriver", although apt had installed `webkit2gtk-driver` 2.50.4. In an Ubuntu 22.04 container labeled `noila-test`, `/usr/bin/WebKitWebDriver --version` printed the usage and exited with 1, because the driver has no `--version`; `--help` exited with 0. The check now runs `--help`, and its test expects that.
  - the second CI run (run 49329496625) got further on Linux: the app started under Xvfb, the connection opened, and the table's tab opened, but `int_smoke` failed at the tab's title: `left: ""`, `right: "texts"`. In the same kind of container, with `MiniBrowser` and a test page, WebKitWebDriver's Get Element Text returned `""` for an element with `overflow: hidden` that holds only text, while `innerText` returned the text; its element-text script, read from the binary, treats text-only children as having no size. The tab's title is a truncated `span`. The test now checks both tab titles with an XPath on the DOM text, which also requires the tab to be selected. On Windows it still passes (9.31 s), and with a wrong expected title it fails ("nothing matched … within 20 s"). In that run the macOS release dry run was cancelled because GitHub found no macOS runner ("The job was not acquired by Runner of type hosted even after multiple attempts"); in the first run it had passed.
- What was built:
  - `apps/desktop/src-tauri/src/sessions.rs` (new) with `sessions/tests.rs`: `Sessions` and six commands, `open_connection`, `close_connection`, `list_databases`, `list_objects`, `describe_table` and `get_ddl`, with their DTOs; in `ipc.rs`, `build.rs` and `capabilities/main.json`, and in `bindings.ts`;
  - `connections.rs`: `TestInput` is now `ConnectInput`; `saved_input` reads a saved connection's settings and secrets; `open_tunnel` is the host key logic of "Test connection", now shared; editing a connection closes its session, and deleting one closes it first;
  - `apps/desktop/src/tree/` (new): `tree-store.ts`, `tree-model.ts`, `tree-actions.ts` and `ObjectTree.tsx`, which replaces `connections/ConnectionList.tsx`; `shell/Sidebar.tsx` gets the filter;
  - `apps/desktop/src/workspace/` (new): `tabs-store.ts` and `ObjectTabs.tsx`; `shell/Workspace.tsx` gets the tab strip;
  - `connection-actions.ts`: saving, cloning and deleting update the tree and the tabs;
  - new messages in `i18n/en.ts`; `SSH_HOST_KEY_EXPIRED` says "Try again." (also in `tunnel.rs`);
  - `scripts/lib/webdriver.mjs` (new), `scripts/webdriver-setup.mjs` (new) and `pnpm webdriver:setup`; the "smoke app" step in `scripts/lib/check-int.mjs`;
  - `crates/test-support/src/webdriver.rs` (new) and `apps/desktop/src-tauri/tests/int_smoke.rs` (new);
  - CI: the `check:int (ubuntu-22.04)` job gets WebKitGTK, `webkit2gtk-driver`, `xvfb`, `pnpm webdriver:setup`, and 45 minutes.
- `pnpm webdriver:setup` on the maintainer's machine: `tauri-driver` 2.2.0 installed into `target/webdriver` with cargo, from crates.io; the WebView2 Runtime is 158.0.4370.61, and `edgedriver_win64.zip` of that version was downloaded from `msedgedriver.microsoft.com`; its `msedgedriver.exe` had a valid signature of Microsoft Corporation and reported 158.0.4370.61, so it was kept. Nothing was installed outside the repository.
- Evidence:
  - **WebDriver smoke test** (`int_smoke`), on Windows 11 with WebView2 158.0.4370.61 and MySQL 8.4.13 in a `noila-test` container: passed in 9.56 s in `pnpm check:int`. The app started with its own app database in `target/webdriver/noila-data` (its log there says so). It double-clicked the saved connection, expanded `noila_fixture` and Tables, and double-clicked `texts`. The structure tab was selected with the title `texts`, the type `varchar(40)` and the primary key. The table's context menu opened Show DDL, whose tab was `texts DDL` with `CREATE TABLE \`texts\`` and its primary key. After it, no `noila`, `tauri-driver`, `msedgedriver` or WebView2 process of the test was left, and no container;
  - **component tests**, with a mocked IPC layer, 36 new or rewritten:
    - `tree/ObjectTree.test.tsx`, 11: the 11 tests of the connection list, moved to the tree. Groups and connections are `treeitem`s with level, position and set size; focus selects a connection; F2 and the menu edit it; clone, delete, groups, and the empty and failed states;
    - `tree/ObjectTree.objects.test.tsx`, 13: expanding a connection opens it once and lists its databases, the server's own last; collapsing keeps what was loaded; the six folders, and each lists its objects on first expand; arrows, Home and End, and one tab stop; a failed connection as a row, retried with Enter; the host key prompt, trusted and not trusted; F5 and the menu's Refresh, which keeps what is expanded; the filter, and Escape; Open, Show DDL and Copy name from the menu, and Ctrl+C; Enter and a double click open a table's structure or a procedure's DDL, an open tab is selected again, and a procedure has no Open; Disconnect; `CONNECTION_NOT_OPEN` opens the connection again once; and an older answer is dropped;
    - `tree/tree-model.test.ts`, 6: order, status rows, the filter's rules, groups and positions, case-insensitive matching, and keys for names with quotes and brackets;
    - `shell/Workspace.test.tsx`, 6: a table's columns, indexes (prefix, expression, descending) and foreign keys; a view's empty sections; the DDL with Copy; a hidden definition, then Refresh; the tab keys, Delete, a middle click and the close button; which tab is selected after a close, and closing a deleted connection's tabs;
  - **Rust unit tests**: 8 in `sessions/tests.rs`: not open; one connect for later opens; an unknown host key or a failure leaves the connection closed; close, then a new connect; close waits for a running command; two opens at once connect once; and the wire names of the kinds and of `TableStructure`. 4 new in `crates/test-support`: the capabilities, the pointer actions, WebDriver errors, and the tools' paths;
  - **script tests**: 11 in `scripts/lib/webdriver.test.mjs` (download, signature, kept driver, refused signature, failed download, missing runtime, Linux, macOS, the parsers, the URL, and `smokeConfig` against the real `tauri.conf.json`), and 3 new in `check-int.test.mjs` (missing tools, a driver of another version, a failed build).
- `pnpm check`: all ten steps pass; exit code 0. cargo test:
  - `noila` 92 passed and 1 ignored, and `int_smoke` 1 ignored;
  - `noila-core` 11;
  - `noila-driver-mysql` 35 passed and 10 ignored;
  - `noila-secrets` 29 passed and 5 ignored;
  - `noila-ssh` 20 passed and 9 ignored;
  - `noila-storage` 43;
  - `noila-test-support` 14 passed and 7 ignored;
  - Vitest: 28 files, 301 tests.
- `pnpm check:int`: PASS docker, PASS smoke app ("Microsoft Edge WebDriver and the WebView2 Runtime are both 158.0.4370.61"; the debug build took about 30 s), PASS integration tests, PASS leftover containers. `int_smoke` 1 passed in 9.56 s, `int_connect` 4 in 17.7 s, `int_metadata` 4 in 9.6 s, `int_ssh_tunnel` 2 in 10.9 s, `int_os_store` 5 in 4.6 s, `int_tunnel` 9 in 18.6 s, `int_harness` 5 in 13.5 s, `int_ssh_server` 2 in 3.1 s.
- Release binary: `pnpm tauri build --no-bundle` built `target/release/noila.exe` (25.9 MB) in 38 s; `node scripts/runtime-deps.mjs`: PASS, 30 direct dependencies, all on the Windows list of `docs/runtime-deps.md`. The release dry runs run on this pull request, because it changes `apps/desktop/src-tauri/**` and `Cargo.lock`.
- Not verified:
  - the smoke test on Linux, before the pull request's CI: it passed there on the third run (see "Merged");
  - macOS, which has no WebDriver for its webview (KI-36);
  - a screen reader on the tree and the tabs;
  - copying to the clipboard in the running app, which is tested with a mocked clipboard only, and the context menu opened with Shift+F10 or the menu key;
  - the dialogs, the prompts and SSH in the running app (KI-27);
  - large schemas (KI-35), and a dropped connection (KI-33, T2.9).
- Known issues: KI-33 to KI-36 added; KI-25 closed by the tree's arrow keys; KI-2 and KI-27 updated. CHANGELOG: the object tree, the structure and DDL tabs, and Disconnect under Added.
- Decisions: ADR-0025 is new. ADR-0013, ADR-0018 and ADR-0021 get T2.8 updates. `docs/ARCHITECTURE.md` gets `sessions.rs`, `tree/`, `workspace/`, the test harness's `webdriver.rs`, the connect flow of the tree, and ADR-0025.
- Also recorded here: the merge of #29 (T2.7), in the T2.7 entry.
- Merged:
  - pull request #30, head `9498aa1` (commits `af9c408`, `174d24b`, `9498aa1`). The 4 required checks passed on the last head: `check (windows-latest)`, `check (ubuntu-22.04)`, `check:int (ubuntu-22.04)` (6 min 49 s) and `changelog`;
  - run 49348347833, `check:int (ubuntu-22.04)`, was the first Linux pass of `int_smoke`: 1 passed in 29.16 s, under Xvfb with WebKitWebDriver 2.50.4. `pnpm webdriver:setup` passed for tauri-driver 2.2.0 and WebKitWebDriver, and `pnpm check:int` passed docker, smoke app, integration tests and leftover containers;
  - release dry runs: Windows and Ubuntu passed on every head. macOS passed on `af9c408` (run 49326460554), and was cancelled on `174d24b` and `9498aa1` because GitHub found no runner ("The job was not acquired by Runner of type hosted even after multiple attempts"); the later commits changed only scripts, the smoke test and docs. It is not a required check;
  - squash-merged by the agent at the maintainer's "Pr ni birlashtirib davom et" on 2026-12-14 at 18:05 UTC, as `46683f3`. GitHub shows the merge as by Erkinbek, because `gh` uses the maintainer's token. The branch was deleted on GitHub and locally. Recorded in T2.9's change.
- Files:
  - root: `.github/workflows/ci.yml`, `Cargo.lock`, `CHANGELOG.md`, `CLAUDE.md` (the `pnpm check:int` row, and the new `pnpm webdriver:setup` row), `KNOWN_ISSUES.md`, `package.json`;
  - `apps/desktop/src-tauri/`: `Cargo.toml`, `build.rs`, `capabilities/main.json`, `src/connections.rs`, `src/connections/tests.rs`, `src/ipc.rs`, `src/main.rs`, `src/sessions.rs` (new), `src/sessions/tests.rs` (new), `src/tunnel.rs`, `tests/int_smoke.rs` (new);
  - `apps/desktop/src/`: `test-setup.ts`, `i18n/en.ts`, `ipc/bindings.ts`, `connections/connection-actions.ts`, `connections/ConnectionList.tsx` (removed), `shell/Sidebar.tsx`, `shell/Workspace.tsx`, `shell/Workspace.test.tsx` (new), `tree/ObjectTree.tsx` (new), `tree/ObjectTree.test.tsx` (moved from `connections/ConnectionList.test.tsx`), `tree/ObjectTree.objects.test.tsx` (new), `tree/tree-actions.ts` (new), `tree/tree-model.ts` (new), `tree/tree-model.test.ts` (new), `tree/tree-store.ts` (new), `workspace/ObjectTabs.tsx` (new), `workspace/tabs-store.ts` (new);
  - `crates/test-support/`: `Cargo.toml`, `src/error.rs`, `src/lib.rs`, `src/tests.rs`, `src/webdriver.rs` (new);
  - `scripts/`: `check-int.mjs`, `webdriver-setup.mjs` (new), `lib/check-int.mjs`, `lib/check-int.test.mjs`, `lib/webdriver.mjs` (new), `lib/webdriver.test.mjs` (new);
  - docs: `docs/ARCHITECTURE.md`, `docs/adr/0013-ci.md`, `docs/adr/0018-test-harness.md`, `docs/adr/0021-connection-manager.md`, `docs/adr/0025-object-tree.md` (new), this file.

### T2.7 — Metadata — 2026-12-14
- Branch `feat/T2.7-metadata`, started by the maintainer on 2026-12-14 ("Ha, boshla"), from `main` at `34587b1`.
- Scope: MASTER.md §13 T2.7: list databases and objects (tables, views, procedures, functions, triggers, events), describe a table (columns, indexes, foreign keys), get DDL; integration tests on every server version, including MariaDB differences. No IPC command and no UI: those come with T2.8 and T2.9.
- Before deciding, the agent ran the same `information_schema` and `SHOW CREATE` queries on the four servers, in `noila-test` containers started by the harness, with a throwaway test that was deleted. What differs is in ADR-0024, "Context".
- The agent's choices are in ADR-0024:
  - `information_schema` with parameters, and `SHOW CREATE` for DDL, read by its result column's name;
  - the session keeps its `ServerInfo` and chooses the index query by flavor and version;
  - column defaults in one form for both flavors (`ColumnDefault`: NULL, a value, or an expression), with `auto_increment` and `generated`;
  - index parts that say whether they are a column, a prefix or an expression;
  - `DatabaseInfo.system`;
  - two error kinds, `DB_OBJECT_NOT_FOUND` and `DB_DEFINITION_HIDDEN`;
  - `SYSTEM VIEW` listed as views on MySQL and as tables on MariaDB, and MariaDB's sequences not listed yet (KI-30);
  - every list sorted by the driver.
- What was built:
  - `crates/core`: `ColumnDefault`, `IndexPart`, the new fields, and the two error kinds;
  - `crates/driver-mysql`: `metadata.rs` (the queries and the conversions) and the four operations in `session.rs`;
  - the fixture `crates/driver-mysql/tests/sql/noila_meta.sql` and `tests/int_metadata.rs`.
- Evidence:
  - **every server version:** `crates/driver-mysql/tests/int_metadata.rs`, one test for each of MySQL 8.0.46 and 8.4.13 and MariaDB 10.11.20 and 11.8.10, all four passed in 11.2 s. Each loads `noila_meta`, then the flavor's own objects: a functional index on MySQL, and a table with history and a sequence on MariaDB. It checks:
    - the database list, with the system databases marked and an empty database listed;
    - each kind in name order: two tables, two views (one with a space in its name), a procedure and a function with the same name, a trigger and an event. A table name with Uzbek Latin, a backtick and a double quote is listed, described, and its DDL read;
    - an empty database: empty lists; a missing one: `DB_OBJECT_NOT_FOUND` for each kind;
    - all 19 columns of `customers` with their defaults, `auto_increment` and `generated`, and its five or four indexes. The index parts cover a primary key, a unique key, a prefix, a descending part, and on MySQL an expression;
    - foreign keys within the database, with two columns in an order that is not the primary key's, and to another database (`noila_fixture.texts`); and the index the server creates for a foreign key;
    - views with columns, and no indexes or foreign keys;
    - the DDL of each kind, and of MariaDB's table with history;
    - a missing object of each kind, a view asked for as a table, a table asked for as a view or a procedure, and a missing database: each `DB_OBJECT_NOT_FOUND`. The session goes on working;
    - binary defaults (KI-32), with each server's own result;
    - a second account with only `SELECT` and `EXECUTE`:
      - it sees only its databases, and `performance_schema` on MySQL;
      - the procedures are listed, but their DDL is `DB_DEFINITION_HIDDEN`;
      - no triggers or events are listed;
      - reading a trigger's DDL gives the server's own error 1227;
      - another database is not found;
    - the operations through `Box<dyn DbSession>`;
  - **MariaDB differences** checked per flavor in that test:
    - display widths (`int(11)`, `year(4)`);
    - expression defaults as each server writes them (`CURRENT_TIMESTAMP` and `current_timestamp()`);
    - `information_schema.TABLES`, a view on MySQL and a table on MariaDB, with its DDL;
    - `mysql.user`, a table on MySQL and a view on MariaDB;
    - the table with history, listed as a table, and the sequence, not listed;
    - which databases a user with fewer privileges sees;
    - binary defaults;
  - **unit tests:** 22 in `crates/driver-mysql/src/metadata/tests.rs`, with the rows that the servers returned:
    - MySQL's and MariaDB's defaults, and that both describe the same columns alike;
    - MariaDB's escapes, and its numbers, bits, hex and expressions;
    - binary defaults in one notation;
    - table types per flavor;
    - system databases, and the name order;
    - grouping and order of indexes and foreign keys;
    - the index query per version;
    - quoting in `SHOW CREATE`;
    - which server errors mean "not found";
    - reading the DDL column: a hidden definition, a view asked for as a table, and bytes that are not text;
  - `crates/driver-mysql/tests/int_connect.rs` no longer expects `list_databases` to be unsupported: it lists `noila_fixture`, and `commit` is still unsupported.
- Mutation checks, 19, each reverted and each caught. They ran against the unit tests and against `int_metadata` on the four servers:
  - caught by both: `SYSTEM VIEW` with the wrong kind; MySQL's NULL default lost; MariaDB's strings not unescaped; binary defaults not normalized; hex digits not uppercased; the primary key not first; index parts out of order; "not found" errors not mapped; a hidden definition reported as a driver error; index expressions never read; no system databases; lists not sorted; procedures and functions swapped; `auto_increment` not seen; MySQL's empty generation expression taken as generated;
  - caught by the unit tests only: foreign key columns out of key order. The servers already return them in order;
  - caught by the integration tests only: a missing database listing nothing; a missing table described as empty; tables listed regardless of their type.
- `pnpm check`: all ten steps pass; exit code 0. cargo test:
  - `noila` 84 passed and 1 ignored;
  - `noila-core` 11;
  - `noila-driver-mysql` 35 passed and 10 ignored;
  - `noila-secrets` 29 passed and 5 ignored;
  - `noila-ssh` 20 passed and 9 ignored;
  - `noila-storage` 43;
  - `noila-test-support` 10 passed and 7 ignored;
  - Vitest: 24 files, 262 tests.
- `pnpm check:int`: PASS docker, PASS integration tests, PASS leftover containers. `int_connect` 4 passed in 18.5 s, `int_metadata` 4 in 9.7 s, `int_ssh_tunnel` 2 in 12.3 s, `int_os_store` 5 in 4.3 s, `int_tunnel` 9 in 18.5 s, `int_harness` 5 in 13.6 s, `int_ssh_server` 2 in 3.6 s.
- Not verified:
  - servers outside the matrix, case-insensitive table names (`lower_case_table_names` 1 or 2), and the listing time of large schemas (KI-31);
  - the operations from the app: no command uses them yet (T2.8, T2.9);
  - CI on Linux was verified on the pull request (see "Merged").
- Known issues: KI-30, KI-31 and KI-32 added. CHANGELOG: no entry, because nothing is visible to the user yet; the commit has `Changelog: skip`.
- Decisions: ADR-0024 is new; ADR-0017 gets a T2.7 update. `docs/ARCHITECTURE.md` gets the driver's `metadata.rs` and ADR-0024.
- Also recorded here: the merge of #28 (T2.6b), in the T2.6b entry.
- Merged:
  - pull request #29, head `89c43f3`. The 4 required checks passed: `check (windows-latest)`, `check (ubuntu-22.04)`, `check:int (ubuntu-22.04)` and `changelog`. The release dry runs did not run, because #29 changed none of the paths in `release.yml`'s `pull_request` filter (`Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `apps/desktop/src-tauri/**`, the release workflow and its scripts, and `docs/runtime-deps.md`);
  - run 49310475142, `check:int (ubuntu-22.04)`, was the first Linux run of `int_metadata`: 4 passed in 11.35 s;
  - squash-merged by the agent at the maintainer's "Ha, birlashtir" on 2026-12-14 at 14:41 UTC, as `5ca242e`. GitHub shows the merge as by Erkinbek, because `gh` uses the maintainer's token. The branch was deleted on GitHub and locally. Recorded in T2.8's change.
- Files:
  - root: `CLAUDE.md` (the `pnpm check:int` row: the metadata tests, and about 80 s instead of 70 s), `KNOWN_ISSUES.md`;
  - `crates/core/src/`: `error.rs`, `lib.rs`, `meta.rs`, `tests.rs`;
  - `crates/driver-mysql/`: `src/lib.rs`, `src/session.rs`, `src/metadata.rs` (new), `src/metadata/tests.rs` (new), `tests/int_connect.rs`, `tests/int_metadata.rs` (new), `tests/sql/noila_meta.sql` (new);
  - docs: `docs/ARCHITECTURE.md`, `docs/adr/0017-core-crate-and-driver-traits.md`, `docs/adr/0024-metadata.md` (new), this file.

### T2.6b — SSH tunnels in the app — 2026-12-14
- Branch `feat/T2.6b-ssh-in-app`, started by the maintainer on 2026-12-14 ("Ha, boshla"), from `main` at `f7ddb4f`.
- Scope: the second half of T2.6 in the maintainer's split ("T2.6a + T2.6b (Recommended)", ADR-0022). Host keys are checked against the app's own `known_hosts` and, read-only, the user's `~/.ssh/known_hosts` ("Ikkalasi (Recommended)").
- The agent's choices are in ADR-0023:
  - the tunnel in seven columns of `connections`, with `CHECK` constraints written with `IS`;
  - the five secrets handled as slots: one not used is removed on save, and a new one for an unused slot is refused;
  - the key file read by Rust (`choose_ssh_key`);
  - the passphrase stored, and optional;
  - `test_connection` returning `connected` or `unknownHostKey` with a token, and `trust_ssh_host_key(token)`;
  - a global host key dialog;
  - the integration test in the driver crate, the database reached on Docker's bridge network.
- What was built:
  - `crates/storage`: migration 3 (`0003_ssh.sql`), its snapshot `schema/v0003.sql`, and `SshFields`;
  - `crates/ssh`: `SshConfig::check()` and `private_key_is_encrypted`;
  - the app crate:
    - SSH settings and the five secret slots in `connections.rs`;
    - `run_test_input`, the test through the tunnel;
    - `tunnel.rs` (`Tunnels`, `HostKeyPrompt`, `TunnelReport`, `trust_ssh_host_key`);
    - `choose_ssh_key` in `files.rs`;
    - the two commands' permissions (23 commands now);
  - the UI:
    - the "SSH tunnel" section, with a `SecretField` shared by the three typed secrets;
    - `HostKeyDialog` and `host-key-store.ts`;
    - a pending token for each of the two key files;
    - English messages for every SSH error code;
  - `crates/test-support`: `TestServer::network_endpoint`, `TestServer::connection_config_through` (the R3 proof through a tunnel), `TestSshServer::start_forwarding_to`, and `NOILA_SSH_PERMIT_OPEN` in the image's entrypoint.
- Evidence:
  - **through the tunnel:** `crates/driver-mysql/tests/int_ssh_tunnel.rs`, 2 tests (MySQL 8.4 and MariaDB 11.8), passed in 10.55 s:
    - a password login, with verify-identity TLS that checks the database server's own name, and fails for the tunnel's address `127.0.0.1`;
    - an encrypted Ed25519 key login;
    - a target that the SSH server does not forward to, reported by `forward_error()` as `ForwardingFailed`;
    - the R3 proof refusing the bridge address and the SSH server's port;
  - **secrets never in the database:** `ssh_secrets_never_appear_in_the_app_database` creates connections with an SSH password and with a key and passphrase, clones one, and tests it. Then it reads the database file: none of the three secrets, nor any 12-byte piece of them, is in it;
  - **the rules:** unit tests for:
    - the secret a login needs;
    - secrets refused for an unused slot;
    - secrets removed when the login changes or the tunnel is turned off, and on delete;
    - an expired key token;
    - each SSH setting check;
    - what a test through a tunnel gets;
    - the JSON the webview receives;
  - **host keys:** `tunnel/tests.rs`:
    - trusting writes only the app's file, and a token is used once;
    - only a presented key can be trusted;
    - a changed key is not written even with a token;
    - the oldest prompt is dropped first;
    - the outcome's JSON;
  - **storage:** a half-set tunnel is refused by the table, through raw SQL. The first version, written with `=`, accepted a secret without a tunnel, because a `CHECK` passes `NULL`; it now uses `IS`;
  - **UI:** 13 new component tests in `ConnectionDialog.test.tsx`: saving each login; the missing fields; the key token and the passphrase; an unencrypted key clearing a saved passphrase; saved SSH passwords; the tunnel turned off; unused keys discarded; the host key prompt trusted, declined, failing, and with other key types; the changed-key warning.
- Mutation checks, each reverted, each failing its tests:
  - Rust (8):
    1. unused SSH secrets kept;
    2. a secret for an unused slot accepted;
    3. a password login without its password;
    4. delete keeping SSH secrets;
    5. a clone sharing SSH secret IDs;
    6. `trust` taking any waiting key;
    7. the SSH crate's host check skipped;
    8. the test ignoring a typed passphrase;
  - UI (5):
    9. an unused key not discarded;
    10. no second test after trusting;
    11. a saved passphrase kept with an unencrypted key;
    12. trusting without asking Rust;
    13. an SSH password sent with a key login. This one passed at first, so the key test now types a password before switching to the key;
  - harness (2), against the containers: forwarding to the database not allowed; the R3 proof skipped.
- `pnpm check`: all ten steps pass; exit code 0. cargo test:
  - `noila` 84 passed and 1 ignored;
  - `noila-core` 11;
  - `noila-driver-mysql` 13 passed and 6 ignored;
  - `noila-secrets` 29 passed and 5 ignored;
  - `noila-ssh` 20 passed and 9 ignored;
  - `noila-storage` 43;
  - `noila-test-support` 10 passed and 7 ignored;
  - Vitest: 24 files, 262 tests.
- `pnpm check:int`: PASS docker, PASS integration tests, PASS leftover containers. `int_connect` 4 passed in 17.3 s, `int_ssh_tunnel` 2 in 10.6 s, `int_os_store` 5 in 4.4 s, `int_tunnel` 9 in 18.2 s, `int_harness` 5 in 12.8 s, `int_ssh_server` 2 in 3.0 s.
- Release binary: `pnpm tauri build --no-bundle` built `target/release/noila.exe` (24.4 MB), which now contains `russh`. `node scripts/runtime-deps.mjs` first failed on a new import, `USERENV.dll`, which `std::env::home_dir` uses. That DLL is part of Windows, so `docs/runtime-deps.md` gains its row, and the gate passes. Linux and macOS are checked by the release dry runs in CI.
- Not verified:
  - the dialog, the key file dialog and the host key prompt in the running app: started from the agent's elevated shell, the app cannot be clicked, and a build started through File Explorer would move the maintainer's app database to schema 3 (KI-9, KI-27);
  - `run_test_input` against a server: its steps run in `int_ssh_tunnel`, and its parts are unit-tested;
  - CI on Linux was verified on the pull request (see "Merged").
- Known issues: KI-29 added; KI-27 and KI-28 updated. CHANGELOG: SSH tunnels under Added.
- Decisions: ADR-0023 is new. ADR-0018 gets a T2.6b update, and ADR-0022 the Linux CI result of T2.6a. `docs/ARCHITECTURE.md` gets the app crate's `tunnel.rs` and ADR-0023. `docs/runtime-deps.md` gets `userenv.dll`.
- Also recorded here: the merge of #27 (T2.6a), in the T2.6a entry.
- Merged:
  - pull request #28, head `a4b0807`. All 7 checks passed: the 4 required ones (`check (windows-latest)`, `check (ubuntu-22.04)`, `check:int (ubuntu-22.04)`, `changelog`), and the Windows, Linux and macOS release dry runs, in runs 49260510782, 49260510802 and 49260510732;
  - the first macOS dry run was cancelled after 15 minutes, because GitHub found no hosted runner for it ("The job was not acquired by Runner of type hosted even after multiple attempts"). While checking at the maintainer's first "Tekshir va birlashtir", the agent re-ran only that job, and the maintainer chose to wait for it ("Kutamiz"). Attempt 2 passed from 12:57 to 13:02 UTC, with `PASS runtime-deps`: 18 direct dependencies, all allowed for macOS, so `russh` added none;
  - squash-merged by the agent at the maintainer's second "Tekshir va birlashtir" on 2026-12-14 at 13:19 UTC, as `34587b1`. GitHub shows the merge as by Erkinbek, because `gh` uses the maintainer's token. The branch was deleted on GitHub and locally. Recorded in T2.7's change.
- Files:
  - root: `Cargo.lock`, `CHANGELOG.md`, `CLAUDE.md` (the `pnpm check:int` row: the tunnel test, and about 70 s instead of 35 s), `KNOWN_ISSUES.md`;
  - `apps/desktop/src-tauri/`: `Cargo.toml`, `build.rs`, `capabilities/main.json`, `src/connections.rs`, `src/connections/tests.rs`, `src/files.rs`, `src/ipc.rs`, `src/main.rs`, `src/tunnel.rs` (new), `src/tunnel/tests.rs` (new);
  - `apps/desktop/src/`: `App.tsx`, `test-setup.ts`, `i18n/en.ts`, `ipc/bindings.ts`, `connections/ConnectionDialog.tsx`, `connections/ConnectionDialog.test.tsx`, `connections/connection-actions.ts`, `connections/connection-store.ts`, `connections/test-data.ts`, `connections/HostKeyDialog.tsx` (new), `connections/host-key-store.ts` (new);
  - `crates/ssh/src/`: `config.rs`, `key.rs`, `lib.rs`, `tests.rs`;
  - `crates/storage/`: `migrations/0003_ssh.sql` (new), `schema/v0003.sql` (new), `src/connections.rs`, `src/connections/tests.rs`, `src/lib.rs`, `src/migrations.rs`, `src/tests.rs`;
  - `crates/driver-mysql/`: `Cargo.toml`, `tests/int_ssh_tunnel.rs` (new);
  - `crates/test-support/`: `docker/sshd/entrypoint.sh`, `src/server.rs`, `src/ssh.rs`;
  - docs: `docs/ARCHITECTURE.md`, `docs/adr/0018-test-harness.md`, `docs/adr/0022-ssh-tunnels.md`, `docs/adr/0023-ssh-in-the-app.md` (new), `docs/runtime-deps.md`, this file.

### T2.6a — SSH tunnels: the crate — 2026-12-14
- Branch `feat/T2.6a-ssh-tunnels`, started by the maintainer on 2026-12-14 ("T2.6 ni boshla"), from `main` at `a0433c9`.
- Maintainer decisions, in a question dialog on 2026-12-14 (ADR-0022):
  - "T2.6a + T2.6b (Recommended)": T2.6 is split, because all of it is more than a day (§13). T2.6a is the crate and its integration tests, which meet the acceptance criterion, in its own pull request. T2.6b puts SSH into the app: the dialog section, the private key in the credential store, the fingerprint prompt, and "Test connection" through the tunnel;
  - "Ikkalasi (Recommended)": host keys are checked against the app's own `known_hosts` file and, read-only, the user's `~/.ssh/known_hosts`; new keys are written only to the app's file.
- The agent's choices are in ADR-0022:
  - `russh` 0.66.1 with `ring` and default features off;
  - a `known_hosts` parser of its own, with markers, patterns and hashed names;
  - an unknown key ends the connection with the key in the error, instead of a prompt during the handshake;
  - `trust` refuses a changed or revoked key;
  - the known key types are offered first, and SHA-1 RSA host keys are not offered;
  - forwarding is tried per local connection;
  - keepalive every 15 s, 3 missed;
  - a test image built from `crates/test-support/docker/sshd`, proven by a random mark in the server's version line.
- What was built:
  - `crates/ssh` (`noila-ssh`): `Tunnel`, `SshConfig`, `AuthMethod`, `SshSecrets`, `KnownHosts`, `HostKey`, `KnownKey`, `HostKeyStatus` and `SshError` with 15 codes;
  - `crates/test-support`: `TestSshServer`, `TestKey`, `TestTarget` and `ensure_harness_ssh_endpoint`, and the image files `docker/sshd/Dockerfile` and `entrypoint.sh`.
- Acceptance criterion and evidence: `crates/ssh/tests/int_tunnel.rs`, 9 tests against the SSH container, all passing together in 17.4 s:
  - **password auth:** 8 MiB and three parallel 1 MiB streams echoed back unchanged; a wrong password refused;
  - **key auth:** Ed25519, encrypted Ed25519, RSA PEM, encrypted RSA PEM, encrypted RSA PKCS#8 and ECDSA P-256 keys log in; a missing or wrong passphrase and an unaccepted key are refused, each with its own code;
  - **unknown host:** the error carries the fingerprint that `ssh-keygen -l` shows in the container; nothing is written and nobody logs in before `trust`, and later connections are not asked again;
  - **changed host key:** after the server's host keys are replaced, the connection is blocked, naming the new fingerprint and the file and line of the old key; `trust` refuses the new key;
  - also: the user's hashed OpenSSH file read and never written, with a change and a `@revoked` key in it refused; refused forwarding reported; `close()` and drop end the port and the server's session; keepalives notice a paused server; an unresolvable name and a silent server fail in time.
- First run: 3 of the 9 failed, all from the tests' assumptions, not the crate:
  - `open_sessions` looked for the process name of older OpenSSH; OpenSSH 10 names it `sshd-session: noila [postauth]`;
  - an encrypted PKCS#8 key without a passphrase gave `SSH_KEY_INVALID`, because its decoder does not say it is encrypted. `key.rs` now recognizes encrypted PEM and PKCS#8 keys by their header, and the test key set gained an encrypted PKCS#1 key.
- Harness: `crates/test-support/tests/int_ssh_server.rs`, 2 tests:
  - the label on the container and the image, port 22 on `127.0.0.1` only, no volume;
  - the refusal of `localhost` and of another port;
  - the host keys and the seven test keys;
  - removal by `stop` and by drop.
- Unit tests: 20 in `crates/ssh/src/tests.rs`.
- Mutation checks, each reverted (ADR-0022 lists them): 9 of 10 failed their tests. The tenth, the handshake handler accepting every key, passed by design: the check before the login still refused the key.
- `pnpm check`: all ten steps pass; exit code 0. cargo test: `noila` 69 passed and 1 ignored, `noila-core` 11, `noila-driver-mysql` 13 passed and 4 ignored, `noila-secrets` 29 passed and 5 ignored, `noila-ssh` 20 passed and 9 ignored, `noila-storage` 41, `noila-test-support` 10 passed and 7 ignored; Vitest 24 files, 249 tests. `cargo deny` warns about duplicate versions, as before; the only new one is `nix` 0.31.4, next to 0.32.0.
- `pnpm check:int`: PASS docker, PASS integration tests, PASS leftover containers: `int_connect` 4 passed in 19.7 s, `int_os_store` 5 in 4.4 s, `int_tunnel` 9 in 21.5 s, `int_harness` 5 in 15.8 s, `int_ssh_server` 2 in 4.7 s. The image `noila-test-sshd` stays, like the pulled database images (ADR-0018).
- Release binary: unchanged, because the app does not depend on `noila-ssh` yet (`cargo tree -p noila -i russh` finds nothing); `node scripts/runtime-deps.mjs` is for T2.6b. `cargo deny` passes with the 60 new packages, and no existing version changed.
- Not verified: SSH servers other than OpenSSH 10.x, and a database server behind the tunnel, which came with T2.6b (ADR-0022, KI-28). CI on Linux was verified on the pull request (see "Merged").
- Known issues: KI-28 added. CHANGELOG: nothing user-visible yet, so the commit carries `Changelog: skip`; T2.6b adds the entry.
- Decisions: ADR-0022 is new. ADR-0001 gains the pinned versions, ADR-0002 and ADR-0018 update sections. `docs/ARCHITECTURE.md` gets the ssh row and ADR-0022. `CLAUDE.md`'s `pnpm check:int` row mentions the SSH container.
- Also recorded here: the merge of #26 (T2.5), in the T2.5 entry.
- Merged: pull request #27, head `3bba828`. All 7 checks passed: the 4 required ones, and the Windows, Linux and macOS release dry runs. Run 49229155519, `check:int (ubuntu-22.04)`, was the first Linux run of the SSH tests: `int_tunnel` 9 passed in 14.44 s, `int_ssh_server` 2 in 2.62 s. Squash-merged by the agent at the maintainer's "Ha, birlashtir" on 2026-12-14 at 09:24 UTC, as `f7ddb4f`. GitHub shows the merge as by Erkinbek, because `gh` uses the maintainer's token. The branch was deleted on GitHub and locally. Recorded in T2.6b's change.
- Files:
  - root: `Cargo.toml`, `Cargo.lock`, `CLAUDE.md`, `KNOWN_ISSUES.md`;
  - `crates/ssh/` (new): `Cargo.toml`, `src/lib.rs`, `src/config.rs`, `src/error.rs`, `src/key.rs`, `src/known_hosts.rs`, `src/tunnel.rs`, `src/tests.rs`, `tests/int_tunnel.rs`;
  - `crates/test-support/`: `Cargo.toml`, `docker/sshd/Dockerfile`, `docker/sshd/entrypoint.sh`, `src/ssh.rs`, `src/error.rs`, `src/lib.rs`, `src/server.rs`, `tests/int_ssh_server.rs`;
  - docs: `docs/ARCHITECTURE.md`, `docs/adr/0001-stack.md`, `docs/adr/0002-licenses.md`, `docs/adr/0018-test-harness.md`, `docs/adr/0022-ssh-tunnels.md`, this file.

### T2.5 — Connection manager UI — 2026-12-14
- Branch `feat/T2.5-connection-manager`, started by the maintainer on 2026-12-13 ("T2.5 ni boshla"), from `main` at `3301cf1`.
- Maintainer decisions, in a question dialog on 2026-12-13 (ADR-0021):
  - "T2.5 ga kirsin (Recommended)": the vault's prompts are in T2.5: a new master password the first time a secret is saved where there is no credential store, and an unlock prompt in later runs. Changing the master password comes later (KI-26);
  - "Hammasi (Recommended)": every TLS setting in the dialog, the CA file and the client certificate and key chosen in native dialogs that only Rust opens; Rust reads the client key into the credential store, and the webview never sees it; the database keeps only the CA and certificate paths.
- The agent's choices are in ADR-0021: typed tables with `CHECK` constraints; one level of groups; the order of secret and row writes; the store chosen once per run; the key kept in memory under a random token until it is saved; tauri-plugin-dialog without any `dialog:` permission; a 15-second connect timeout for the test; eight named colors; names of at most 100 code points.
- What was built:
  - `crates/storage`: migration 2 (`connection_groups`, `connections`), its snapshot `schema/v0002.sql`, `GroupRecord`, `ConnectionRecord`, `ConnectionFields` and the `Storage` methods for groups and connections, three new errors;
  - the app crate: 15 commands in `connections.rs`, `credentials.rs` and `files.rs`, each with its permission; `CommandError` gains `serverCode`; the dialog plugin; a test that the capability grants exactly the app's commands and `core:window:allow-set-theme`;
  - the UI: the connection list in the sidebar with its context menus, the connection, group, delete and master-password dialogs, translated error messages for every code (`ipc/failure.ts`), a shared `Modal` on the native `<dialog>`, the Radix context menu.
- Acceptance criterion and evidence:
  - **component tests:** `ConnectionList.test.tsx` (11), `ConnectionDialog.test.tsx` (16), `VaultDialog.test.tsx` (6), `connection-actions.test.ts` (2), `chars.test.ts` (2), with a mocked IPC layer (`src/test/ipc.ts`);
  - **passwords never appear in the storage database:** `passwords_and_client_keys_never_appear_in_the_app_database` creates, updates, clones and tests connections with two passwords and a client key, then reads the database file: none of the three, nor any 12-byte piece of them, is in it, and no journal is left. With the password written into the database name column (mutation 1 below), it failed.
- Mutation checks, each reverted, each failing its test: 1. the password in the database name column; 2. the guard keeping new secrets after a failed row write; 3. delete keeping the secrets; 4. a clone sharing the source's secret IDs; 5. clearing a password without removing its secret; 6. (UI) cancelling the dialog without discarding the chosen key; 7. `dialog:default` added to the capability.
- `pnpm check`: all ten steps pass; exit code 0. cargo test: `noila` 69 passed and 1 ignored, `noila-core` 11, `noila-driver-mysql` 13 passed and 4 ignored, `noila-secrets` 29 passed and 5 ignored, `noila-storage` 41, `noila-test-support` 10 passed and 5 ignored; Vitest 24 files, 249 tests.
- `pnpm check:int`: PASS docker, PASS integration tests, PASS leftover containers: `int_connect` 4 passed in 18.2 s, `int_os_store` 5 in 3.8 s, `int_harness` 5 in 12.2 s.
- Release binary: `pnpm tauri build --no-bundle`: exit 0, `noila.exe` 20,794,368 bytes (3,864,576 more than in T2.4: the first build with the driver, the secrets crate and the dialog plugin). `node scripts/runtime-deps.mjs`: PASS runtime-deps, 29 direct dependencies, all allowed. Started once from the agent's shell, the build created its tables: its own app database (in the redirected folder) has schema version 2 and no connections.
- Not verified, the running app (KI-27): the agent's shell runs elevated, so the window it starts cannot be controlled, and starting the build through File Explorer would move the maintainer's real app database to schema 2, which the installed v0.1.1 refuses (KI-9). A MySQL 8.4 container labeled `noila-test` was started for the check and removed. Not seen: the native file dialogs, the master-password prompt, "Test connection" against a server, the context menus under the CSP, the dialog's layout. Also not verified: Linux and macOS in the running app, screen readers.
- CI of pull request #26, first push (head `8245422`): the four required checks and the Windows and Linux release dry runs passed. The macOS dry run (run 49212608773) compiled the app, the first macOS build with the Keychain code and the dialog plugin, but the runtime-dependency gate refused `UniformTypeIdentifiers.framework`, which `rfd` links and which exists since macOS 11, while Tauri declared macOS 10.13. The maintainer chose "macOS 11+ (Recommended)" on 2026-12-14, over weak-linking the framework: `tauri.conf.json` sets `minimumSystemVersion` to `11.0`, and `docs/runtime-deps.md` allows the framework (ADR-0021). Checked locally: the gate's allowlist accepts the `otool -L` output of that run, 18 libraries for each architecture.
- Known issues: KI-24 to KI-27 added; KI-21 and KI-23 now apply to the app. CHANGELOG: four lines under `[Unreleased]`, Added, and one under Changed (macOS 11).
- Decisions: ADR-0021 is new. ADR-0001 gains the pinned versions, ADR-0002 an update section, ADR-0020 the Linux evidence. `docs/ARCHITECTURE.md` gets the new parts and ADR-0021.
- Also recorded here: the merge of #25 (T2.4) and its Linux evidence, in the T2.4 entry.
- Merged (recorded in T2.6a): all seven checks passed on the head `68e4282`: the four required checks and the Windows, Linux and macOS release dry runs. The maintainer squash-merged pull request #26 on GitHub on 2026-12-14 at 05:56 UTC as `a0433c9`; the agent then deleted the branch on GitHub and locally.
- Files:
  - root: `Cargo.lock`, `pnpm-lock.yaml`, `NOTICE`, `CHANGELOG.md`, `KNOWN_ISSUES.md`, `README.md`;
  - `crates/storage/`: `migrations/0002_connections.sql`, `schema/v0002.sql`, `src/connections.rs`, `src/connections/tests.rs`, `src/error.rs`, `src/lib.rs`, `src/migrations.rs`, `src/tests.rs`;
  - `apps/desktop/src-tauri/`: `Cargo.toml`, `build.rs`, `tauri.conf.json`, `capabilities/main.json`, `src/connections.rs`, `src/connections/tests.rs`, `src/credentials.rs`, `src/credentials/tests.rs`, `src/files.rs`, `src/error.rs`, `src/ipc.rs`, `src/main.rs`, `src/test_support.rs`;
  - `apps/desktop/`: `package.json`; in `src/`: `App.tsx`, `test-setup.ts`, `components/ConfirmDialog.tsx`, `components/Modal.tsx`, `components/ui/context-menu.tsx`, `connections/` (`ConnectionDialog.tsx`, `ConnectionList.tsx`, `DeleteDialog.tsx`, `GroupDialog.tsx`, `colors.ts`, `connection-actions.ts`, `connection-store.ts`, `form.ts`, `test-data.ts` and the tests), `i18n/en.ts`, `ipc/FailureMessage.tsx`, `ipc/bindings.ts`, `ipc/command-error.ts`, `ipc/failure.ts`, `lib/chars.ts`, `secrets/` (`VaultDialog.tsx`, `vault-actions.ts`, `vault-store.ts` and the test), `shell/Sidebar.tsx`, `test/ipc.ts`, and the tests `ipc/command-error.test.ts`, `lib/chars.test.ts`, `shell/AppShell.test.tsx`;
  - docs: `docs/ARCHITECTURE.md`, `docs/runtime-deps.md`, `docs/adr/0001-stack.md`, `docs/adr/0002-licenses.md`, `docs/adr/0020-secrets.md`, `docs/adr/0021-connection-manager.md`, this file.

### T2.4 — Secrets crate — 2026-12-13
- Branch `feat/T2.4-secrets`, started by the maintainer on 2026-12-13 ("T2.4 ni boshla"), from `main` at `0b9edfc`.
- Maintainer decisions, in a question dialog on 2026-12-13 (ADR-0020 options 1 and 2):
  - "Bo'laklarga bo'lish (Recommended)": a secret longer than one Windows credential (2,560 bytes) is split across several, on every platform, up to 64 KiB. The alternatives were refusing such secrets and keeping SSH keys as paths, or an encrypted file whose key is in the store;
  - "pnpm check:int'da (Recommended)": the tests against the real store run only in `pnpm check:int`, locally against Credential Manager and in CI against gnome-keyring; `pnpm check` uses the mock store;
  - ".prettierignore'ga qo'sh (Recommended)", asked when `pnpm check` failed only in Prettier, on files of another session's Git worktree in `.claude/worktrees/` (hidden from Git by `.git/info/exclude`, not from Prettier): `.prettierignore` now skips `.claude/worktrees/`. The alternative was removing that worktree.
- The agent's choices are in ADR-0020: one vault file, replaced whole and locked with a lock file; Argon2id with 64 MiB and 3 passes; no decrypted secrets kept between calls; one lock for every credential store call in the process (found while testing, see below); IDs of 16 random bytes.
- What was built:
  - `crates/secrets` (`noila-secrets`): `SecretStore` (`get`, `set`, `delete`), `SecretId`, `OsStore` (`open`, `open_for`, `with_store`), `Vault` (`create`, `open`), `Error`, `MAX_SECRET_LEN`; unit tests in `src/tests.rs`, the real-store tests in `tests/int_os_store.rs`;
  - `deny.toml`: RUSTSEC-2026-0370, -0371 and -0372 ignored until 2027-03-13, each only for the zbus crates that depend on it (ADR-0006, KI-22). A check with a wrong `allow` list made `cargo deny` fail, as it should;
  - CI: `check:int (ubuntu-22.04)` installs `gnome-keyring` and runs `pnpm check:int` under `dbus-run-session` with gnome-keyring unlocked.
- Acceptance criterion and evidence:
  - **round-trip tests:** unit tests against the mock store at 0, 1, 2,559, 2,560, 2,561, 3,243, 5,120, 5,121 and 65,536 bytes, every stored value at most 2,560 bytes; and `int_os_store` against Windows Credential Manager: 5 tests (every size, replace and delete, two handles, eight threads, and the 2,560-byte limit: 2,560 stored, 2,561 refused), passed three times in a row and again in `pnpm check:int`; afterwards `cmdkey /list` showed no credential named `dev.noiladb.noila…`;
  - **the vault rejects a wrong master password:** `the_vault_rejects_a_wrong_master_password` (four wrong passwords, none of them in the message); an empty one is refused too;
  - **no plaintext on disk:** `the_vault_file_holds_no_plaintext` reads the file and finds none of four secrets, their first 12 bytes, their IDs or the master password, in UTF-8 or UTF-16; only the vault and its empty lock file are in the folder. With the encryption removed in a mutation check, it failed: "hunter2-database-password" is in the file.
- Found while testing: Windows Credential Manager does not keep the order of calls made at the same time. Eight threads that each stored and deleted 30 credentials left 31 to 37 deleted ones back in the store; with one lock around the calls, none. Four separate processes, one thread each, still brought back 1 to 5 of 30 each, 20 to 50 ms after the delete. Fixed for the process (`OsStore`'s lock); other processes are KI-23. The probes left test credentials, which were removed with `cmdkey /delete`, matching only `dev.noiladb.noila.test-…` names.
- Mutation checks, each reverted: without the lock; without removing old parts; without removing the parts of a failed part write; of a failed header write; without the replaced-vault check; the vault unencrypted. All six failed their tests (ADR-0020).
- `pnpm check`: all ten steps pass; exit code 0. cargo test: `noila` 40 passed and 1 ignored, `noila-core` 11, `noila-driver-mysql` 13 passed and 4 ignored, `noila-secrets` 29 passed and 5 ignored, `noila-storage` 30, `noila-test-support` 10 passed and 5 ignored; Vitest 19 files, 212 tests. Prettier passes once `.claude/worktrees/` is ignored (above).
- `pnpm check:int`: PASS docker, PASS integration tests, PASS leftover containers: `int_connect` 4 passed in 17.2 s, `int_os_store` 5 in 4.3 s, `int_harness` 5 in 13.5 s.
- Release binary: the app does not use the crate yet. `cargo tree -p noila -i` finds neither `keyring-core` nor `argon2`. `Cargo.lock` gains 50 packages and changes no existing version. `pnpm tauri build --no-bundle`: exit 0, `noila.exe` 16,929,792 bytes (1,024 fewer than in T2.3; the app's own storage code changed in #24). `node scripts/runtime-deps.mjs`: PASS runtime-deps.
- Not verified: other Secret Service providers, macOS (the Keychain code is not compiled anywhere yet), calls from inside a Tokio runtime, and a vault on a network drive (ADR-0020).
- Known issues: KI-22 and KI-23 added. CHANGELOG: no user-visible change yet; the app uses the crate from T2.5 (`Changelog: skip`).
- Decisions: ADR-0020 is new. ADR-0001 gains the pinned versions. ADR-0002, ADR-0006, ADR-0013 and ADR-0018 get update sections. `docs/ARCHITECTURE.md` gets the secrets row, the threat row and ADR-0020. `CLAUDE.md`'s `pnpm check:int` row mentions the credential store.
- Also recorded here: the merges of #22 (T2.3) and #24, whose entries did not say they were merged.
- Merged (recorded in T2.5): all four checks passed on the head `b4b2ee9` in CI run 49082820380; the agent squash-merged pull request #25 on 2026-12-13 at 08:25 UTC as `3301cf1`, at the maintainer's "Davom et", and the branch was deleted. In that run, `check:int (ubuntu-22.04)` ran `int_os_store` against gnome-keyring under `dbus-run-session`: 5 tests passed in 4.43 s, including `without_a_secret_service_the_store_is_unavailable`, so the Secret Service on Linux is verified (ADR-0020).
- Files:
  - root: `Cargo.toml` (workspace member), `Cargo.lock`, `deny.toml`, `.prettierignore`, `KNOWN_ISSUES.md`, `CLAUDE.md`;
  - `crates/secrets/`: `Cargo.toml`, `src/lib.rs`, `src/error.rs`, `src/id.rs`, `src/os.rs`, `src/vault.rs`, `src/tests.rs`, `tests/int_os_store.rs`;
  - CI and scripts: `.github/workflows/ci.yml`, `scripts/check-int.mjs`, `scripts/lib/check-int.mjs`;
  - docs: `docs/ARCHITECTURE.md`, `docs/adr/0001-stack.md`, `docs/adr/0002-licenses.md`, `docs/adr/0006-self-contained-dependencies.md`, `docs/adr/0013-ci.md`, `docs/adr/0018-test-harness.md`, `docs/adr/0020-secrets.md`, this file.

### Fix — the app database's identity check reads one snapshot — 2026-12-13
- Branch `fix/storage-identity-snapshot`, pull request #24, a follow-up to T1.4, started from `main` at `e308e4a`. After #23 was merged, `main` (`da834a9`) was merged into the branch; the conflicts in this file, ADR-0011 and `KNOWN_ISSUES.md` were resolved by keeping both sides. Found while analysing the CI flake of the storage concurrency test (pull request #23, a separate change); the maintainer asked for it to be done ("Выполни эту задачу здесь").
- Problem (ADR-0011, "the identity check reads one snapshot"): `check_identity` read `application_id`, `user_version` and the number of schema objects in three statements. If another instance committed migration 1 between them, a new file could be refused as `NotNoilaDatabase`, and the app exits at start-up (KI-9). Only a new file, at first start, was affected.
- Fix: the three values come from one `SELECT` over `pragma_application_id`, `pragma_user_version` and `sqlite_schema`, so from one snapshot. The statement ends before `migrate` asks for the write lock. Files that are not SQLite are still refused as before.
- Test: `the_identity_check_accepts_a_file_that_another_instance_migrates_meanwhile`. SQLite's trace callback stops the check at the start of each of its statements in turn, the other connection commits there (waiting for the check's read lock if it holds one), and the file must be accepted every time. rusqlite's `trace` feature is enabled for tests only (`[dev-dependencies]`); `Cargo.lock` is unchanged.
- Evidence, on Windows 11:
  - before the fix, the new test failed 20 of 20 times: commit as `PRAGMA user_version` started, then `NotNoilaDatabase`;
  - after it, 20 of 20 passes alone, and the whole `noila-storage` suite (30 tests) 10 of 10;
  - the concurrency test still catches its mutation (schema version read before the transaction): 5 of 5 failures;
  - `pnpm check`: PASS for all ten steps (cargo test: `noila` 40 passed and 1 ignored, `noila-core` 11, `noila-driver-mysql` 13, `noila-storage` 30, `noila-test-support` 10); exit code 0;
  - `cargo tree -i rusqlite -e normal,features` for the app shows only `bundled` (and `modern_sqlite`, which it implies); `trace` appears only with the dev edges of `noila-storage`.
- `pnpm check:int`: NOT RUN. The change is in the app's own SQLite file, not the database drivers or a server.
- Not verified: the failure before the fix on Linux; CI runs the fixed test on Linux and Windows.
- Known issues: none added; fixed in the same change (recorded in "Last reviewed"). CHANGELOG: one line under `[Unreleased]`, Fixed.
- Decisions: ADR-0011 gets an update.
- Files: `crates/storage/Cargo.toml`, `crates/storage/src/lib.rs`, `crates/storage/src/tests.rs`, `CHANGELOG.md`, `KNOWN_ISSUES.md`, `docs/adr/0011-storage.md`, this file.
- Merged: all four checks passed on the head `585ab21` (`check (windows-latest)`, `check (ubuntu-22.04)`, `check:int (ubuntu-22.04)` and `changelog`); the maintainer squash-merged it on GitHub on 2026-12-13 at 06:49 UTC as `0b9edfc`, and the branch was deleted. Recorded in T2.4, by the maintainer's choice not to open a docs-only pull request for it.

### Fix — the storage concurrency test failed once on Linux CI — 2026-12-13
- Branch `fix/storage-concurrency-test`, pull request #23, a follow-up to T1.4, started from `main` at `d9d3b14`. `main` with T2.3 (`e308e4a`) was merged into the branch when the pull request showed conflicts in this file and `KNOWN_ISSUES.md`; both sides were kept. Found while T2.3 (pull request #22) was being merged: in run 49068376680, attempt 1, job 150935952454 (`check (ubuntu-22.04)`, head `1d8262c`, a docs-only commit), `tests::waits_for_another_instance_that_is_migrating_the_same_file` failed at `crates/storage/src/tests.rs:433:23`: `Storage::open` returned `SQLITE_BUSY` ("database is locked"). Attempt 2 passed.
- Cause (details in ADR-0011, "Update after T1.4"): the runner's disk had stalled, and the test's other connection, which commits migration 1 500 ms after the opening starts, took longer than `BUSY_TIMEOUT` (5 s) to commit. With the rollback journal and `synchronous = FULL`, that commit calls `fsync` four times. Evidence from the log of attempt 1: the 1.96 GB Rust cache took 6 min 51 s to restore (21 s in attempt 2) and the 29 storage tests took 48.05 s (0.55 s in attempt 2).
- Reproduced on Linux in an Ubuntu 22.04 container labeled `noila-test` (Rust 1.100.1), with an `LD_PRELOAD` shim that delays each `fsync`: the test passed with 0, 500 and 1000 ms per `fsync` and failed 3 of 3 with 1200 and 1500 ms, where `Storage::open` returned `DatabaseBusy` after 5.008 s while the commit was still running; the unchanged test failed at `tests.rs:433:23` with the CI message. Without the delay but under 16 busy loops on 4 CPUs it passed 100 of 100 times alone and the whole suite 30 of 30 times. SQLite's deadlock case and slow thread start were ruled out (ADR-0011). The container was removed afterwards.
- Change, in the test only (`crates/storage/src/tests.rs`): the other connection commits with `synchronous = OFF`, so its commit calls no `fsync`; the 500 ms count from when the opening thread runs (a `Barrier`). `Storage` and the app are unchanged.
- Evidence after the change:
  - in the container: no `fsync` call during the test; 10 of 10 passes each with 0, 1500 and 5000 ms per `fsync`; 50 of 50 alone and the whole suite 20 of 20 under the CPU load above;
  - mutation check of T1.4 repeated: with the schema version read before the transaction, the test fails 5 of 5 times on Linux and 5 of 5 on Windows ("table settings already exists");
  - `pnpm check` on Windows: PASS for all ten steps (cargo test: `noila` 40 passed and 1 ignored, `noila-core` 11, `noila-storage` 29, `noila-test-support` 10); exit code 0. Again after merging `main`, with `noila-driver-mysql` 13 passed as well.
- `pnpm check:int`: NOT RUN. The change is a unit test of the app's own SQLite file; it does not touch the database drivers or a server.
- Not changed: a second app instance that opens the file while the first one's migration holds the lock for more than 5 s still fails to open and exits without a message (KI-9). Seen only in CI on a stalled disk; a longer wait while opening would be a later decision.
- Known issues: none added; the flake is fixed in the same change (recorded in "Last reviewed"). CHANGELOG: no user-visible change (`Changelog: skip`).
- Merged: all four checks passed on the head `92a527f` (`check (windows-latest)`, `check (ubuntu-22.04)` and `check:int (ubuntu-22.04)` in run 49074358354, and `changelog`); the maintainer approved ("Merge #23"); squash-merged as `da834a9`, and the branch deleted. `main` then had the same tree as the pull request's head.
- Decisions: ADR-0011 gets an update.
- Files: `crates/storage/src/tests.rs`, `KNOWN_ISSUES.md`, `docs/adr/0011-storage.md`, this file.

### T2.3 — MySQL driver: connect — 2026-12-12
- Branch `feat/T2.3-mysql-connect`, started by the maintainer on 2026-12-12 ("T2.3 ni boshla").
- Maintainer decision: "Upstream commit (Recommended)". `mysql_async` is pinned to the upstream commit `f5fe460cc6cc29538077ca94261935ee077d069a`, with an `allow-git` entry in `deny.toml` and KI-21, until a release has the verify-CA fix (upstream PR #408) and the fix for the MariaDB column cache data race (upstream issue #406). The alternatives were a copy of 0.37.1 with the 53-line fix, or waiting for a release (ADR-0019 option 1).
- The agent's choices are in ADR-0019:
  - roots in every TLS mode, because `mysql_async` refuses an empty root store, which also keeps MariaDB's zero-config TLS out;
  - a second connection without TLS for preferred, when the server has no TLS;
  - `SET NAMES utf8mb4` on every connection, because a server's `init_connect` can undo the handshake's character set;
  - settings that do not fit together are refused before connecting;
  - `MySqlSession::details()` shows the TLS version, cipher and character sets;
  - an `in_command` flag closes a session whose command was interrupted;
  - `rcgen` makes the test certificates in the harness.
- What was built:
  - `crates/driver-mysql` (`noila-driver-mysql`): `MySqlDriver` (`DbDriver`), `MySqlSession` (`DbSession`, `details`, `connection_id`, `is_open`), `SessionDetails`, `MySqlDialect`, the TLS settings (`tls.rs`) and the error mapping (`error.rs`);
  - in `crates/test-support`: `TestServer::start_with` with `ServerTls`, `TestCertificates`, `random_password`, and fixed options for the harness's own client;
  - `deny.toml` and `NOTICE`: the `webpki-roots` exception, ban and license text (ADR-0004), and the git source.
- Acceptance criterion and evidence:
  - **integration tests for each TLS mode on every server version:** `pnpm check:int` passed (PASS docker, PASS integration tests, PASS leftover containers, 57 s including the build). `int_connect` has 4 tests, `mysql_8_0_…`, `mysql_8_4_…`, `mariadb_10_11_…` and `mariadb_11_8_connects_in_every_tls_mode`; they passed in 18 s. Each starts the server twice, once with test certificates and once without TLS, and checks:
    - disabled, preferred, required, verify-CA and verify-identity, each with the result it must give; ADR-0019 lists them under "What was verified";
    - the CA file: none, the wrong one and the right one;
    - the client certificate: with `REQUIRE X509`, in each TLS mode;
    - `utf8mb4`, also after `init_connect`;
    - `server_info`, a wrong password, an unknown database, an interrupted command, and the `DbDriver` trait object;
    - preferred falls back on a server without TLS, and the other modes are refused there.

    `int_harness` (T2.2) still passes: 5 tests. No container was left.
- Mutation checks, against MySQL 8.4 and MariaDB 11.8, each reverted (`cmp`):
  1. checking the name in verify-CA;
  2. accepting any certificate in the verifying modes;
  3. without `SET NAMES`;
  4. without the `in_command` flag;
  5. without the preferred fallback.

  All five failed the tests; ADR-0019 has the messages.
- `pnpm check`: all ten steps pass:
  - cargo test: `noila` 40 passed and 1 ignored, `noila-core` 11, `noila-driver-mysql` 13 passed and 4 integration tests ignored, `noila-storage` 29, `noila-test-support` 10 passed and 5 integration tests ignored;
  - cargo deny: advisories, bans, licenses and sources ok;
  - Vitest: 19 files, 212 tests.
- CI: run 48969788128 on pull request #22, on `ubuntu-22.04` with Docker Engine: `check:int (ubuntu-22.04)` passed in 2 minutes 16 seconds, with `int_connect` 4 passed in 42.5 s and `int_harness` 5 passed in 27.0 s; PASS docker, PASS integration tests, PASS leftover containers. `check` on Windows and Linux, `changelog` and the three release dry runs passed too.
- Release binary: the app does not depend on the driver yet.
  - `cargo tree -p noila -i` finds neither `mysql_async` nor `rcgen`.
  - `Cargo.lock` gains 43 packages and changes no existing version.
  - `pnpm tauri build --no-bundle`: exit 0, `noila.exe` 16,930,816 bytes, as in T2.2. `node scripts/runtime-deps.mjs`: PASS runtime-deps.
- Not verified: macOS and Linux distributions other than the CI runner's, a server certificate from a public CA through the operating system's roots, RSA and encrypted client keys, intermediate certificates, TLS 1.2 specifically, and SSH tunnels (ADR-0019).
- Known issues: KI-21 added. CHANGELOG: no user-visible change yet; the app uses the driver from T2.5 (`Changelog: skip`).
- Decisions: ADR-0019 is new. ADR-0001 gains the pinned versions. ADR-0002, ADR-0004, ADR-0006 and ADR-0018 get update sections. `docs/ARCHITECTURE.md` gets the driver and harness rows, the TLS threat row, and the list of ADR-0017 to ADR-0019, which T2.1 and T2.2 had not added.
- Merged: pull request #22. On its head `1d8262c`, a docs-only commit, `check (ubuntu-22.04)` failed once in run 49068376680 (the storage test fixed in #23) and passed when re-run; the other checks passed. The maintainer squash-merged it on GitHub on 2026-12-13 at 05:37 UTC as `e308e4a`, with the same tree as the head; the agent then deleted the branch on GitHub and locally. Recorded in T2.4.
- Files:
  - root: `Cargo.toml` (workspace member), `Cargo.lock`, `deny.toml`, `NOTICE`, `KNOWN_ISSUES.md`;
  - `crates/driver-mysql/`: `Cargo.toml`, `src/lib.rs`, `src/dialect.rs`, `src/driver.rs`, `src/error.rs`, `src/session.rs`, `src/tls.rs`, `src/tests.rs`, `tests/int_connect.rs`;
  - `crates/test-support/`: `Cargo.toml`, `src/lib.rs`, `src/error.rs`, `src/image.rs`, `src/server.rs`, `src/tls.rs`;
  - docs: `docs/ARCHITECTURE.md`, `docs/adr/0001-stack.md`, `docs/adr/0002-licenses.md`, `docs/adr/0004-mysql-driver.md`, `docs/adr/0006-self-contained-dependencies.md`, `docs/adr/0018-test-harness.md`, `docs/adr/0019-mysql-connect-and-tls.md`, this file.

### CI — `pnpm check:int` on Linux (KI-20) — 2026-12-12
- Branch `ci/check-int-job`, pull request #20, a follow-up to T2.2 that closes KI-20. Opened as a draft stacked on #19 (base `feat/T2.2-test-harness`), because `pnpm check:int` existed only there. When #19 was squash-merged as `c378d98`, GitHub closed #20 with its deleted base; it was reopened with the base `main`. `main` was then merged into the branch (no force-push): `c378d98` has the same tree as the T2.2 commit the branch started from, so the conflicts were resolved with the branch's side.
- What was built: the job `check-int`, named `check:int (ubuntu-22.04)`, in `.github/workflows/ci.yml`, for every pull request and every push to `main`:
  - the setup of the `check` job with the same pinned actions: checkout, Rust toolchain, `Swatinem/rust-cache` (its own key `v0-rust-check-int-Linux-x64-…`, saved from `main` only), Node.js, pnpm, `pnpm install --frozen-lockfile`;
  - no WebKitGTK and no cargo-deny: the `int_*` targets do not build the app. A cold local build of them compiled 184 crates, none of them Tauri, wry or GTK;
  - `cargo test --workspace --locked --test 'int_*' --no-run` as its own step, then `pnpm check:int`, then `docker image ls`;
  - the images are pulled from Docker Hub in every run, without a cache and without a login. A cache would not be faster (the pulls cost well under a minute, and `docker load` unpacks the same 2.27 GB) and would add a pinned action and up to 0.7 GB of cache (ADR-0013, update after T2.2).
- Evidence:
  - run 48965865930 on #20, runner image `ubuntu-22.04` 20261207.385.1, no Rust cache: `check:int (ubuntu-22.04)` passed in 2 minutes 14 seconds. Start to build step 24 s; building the test targets 56 s; `pnpm check:int` 50 s, pulls included: PASS docker ("The Docker daemon runs the Linux engine"), PASS integration tests (5 passed, finished in 50.01 s), PASS leftover containers ("None");
  - run 48966267722, after the documentation commit: `check:int (ubuntu-22.04)` passed in 2 minutes 10 seconds, and `check (windows-latest)`, `check (ubuntu-22.04)` and `changelog` passed too;
  - images pulled: `mysql:8.4.13` 802 MB, `mysql:8.0.46` 799 MB, `mariadb:11.8.10` 337 MB, `mariadb:10.11.20` 328 MB (unpacked);
  - `pnpm check` locally: PASS for all ten steps; exit code 0. `pnpm check:int` locally: NOT RUN, the change is CI only and the job ran it in CI.
- Merged: the maintainer approved merging ("Yes, merge"); squash-merged as `dcb2ed1` and the branch deleted. Run 48967508741 on `main` passed: `check:int (ubuntu-22.04)` in 1 minute 46 seconds, and it saved the job's Rust cache.
- Required check: the maintainer answered "Ha, #20 dan keyin" (relayed by the session that started this work, then the merge was approved here). After the run on `main` passed, `check:int (ubuntu-22.04)` was added to the ruleset `main` through `gh` at 11:18 UTC, accepted from the GitHub Actions app only, without the "up to date" requirement. Read back through `rules/branches/main`: four required checks; the ruleset's other rules are unchanged (compared with a copy taken before). Recorded in ADR-0013, ADR-0018, `CLAUDE.md` ("GitHub remote" and "Branch rules") and `CONTRIBUTING.md` by the pull request that follows #20.
- Not verified: a run with the Rust cache from `main`; a pull request from a fork; a Docker Hub rate limit (Docker documents 100 pulls per 6 hours per IP address without a login, and hosted runners share addresses). If rate limits fail the job, a known issue and a Docker Hub login or a registry mirror follow.
- Known issues: KI-20 closed (removed). CHANGELOG: no user-visible change (`Changelog: skip`).
- Decisions: ADR-0013 and ADR-0018 get an update each; `CONTRIBUTING.md` step 7 names the job.
- Files: `.github/workflows/ci.yml`, `CONTRIBUTING.md`, `KNOWN_ISSUES.md`, `docs/adr/0013-ci.md`, `docs/adr/0018-test-harness.md`, this file.

### T2.2 — Test harness — 2026-12-12
- Branch `feat/T2.2-test-harness`, started by the maintainer on 2026-12-12 ("T2.2 ni boshla"). Pull request #19, squash-merged by the agent on 2026-12-12 as `c378d98` at the maintainer's request ("Davom et"), after all six checks passed. Deleting its branch closed #20; the agent pushed the branch again at the same commit, reopened #20 with the base `main`, and deleted the branch again (entry "CI" above).
- Maintainer decisions in this session:
  1. "Istisno qo'sh (Recommended)": `testcontainers` 0.28.0 stays, and `deny.toml` ignores RUSTSEC-2026-0440 (`astral-tokio-tar` unmaintained) for `testcontainers` only, until 2027-03-12 (KI-19);
  2. "Ha, yukla (Recommended)": the official images `mysql:8.0.46`, `mysql:8.4.13`, `mariadb:10.11.20` and `mariadb:11.8.10` were pulled from Docker Hub (about 680 MB compressed).
- The agent's choices are in ADR-0018:
  - the harness runs SQL with the server's own client inside the container, because the driver comes in T2.3;
  - the seed is loaded with `source` once a TCP login works inside the container;
  - the data directory is a tmpfs, so no unlabeled Docker volume is created;
  - only port 3306 is published, on `127.0.0.1` only;
  - images are pinned to exact tags;
  - the Docker tests are `#[ignore]`d tests in `int_*` targets.
- What was built:
  - `crates/test-support` (`noila-test-support`), a development dependency only:
    - `ServerImage` (the matrix) and `TestServer` (`start`, `connection_config`, `secrets`, `query`, `generate_rows`, `stop`);
    - `ensure_harness_endpoint` with `Refusal` (R3), and `HarnessError`;
  - the seed `sql/noila_fixture.sql` and `sql/noila_fixture_mariadb.sql`;
  - `pnpm check:int` (`scripts/check-int.mjs` and `scripts/lib/check-int.mjs`).
- Acceptance criteria and evidence:
  - **the suite starts each server, seeds it and tears it down:** `pnpm check:int` passed: PASS docker, PASS integration tests, PASS leftover containers; 5 passed in about 13 s, the whole command 15 s. The tests are `mysql_8_0_…`, `mysql_8_4_…`, `mariadb_10_11_…` and `mariadb_11_8_starts_with_the_fixture_and_is_removed`, and `a_dropped_server_is_removed_too`. For each server they check:
    - the container: the label `noila-test=harness`, the name, only 3306 on `127.0.0.1`, and one tmpfs as the only mount;
    - the version;
    - the fixture: the tables, the limits of `all_types`, the texts byte by byte, the zero dates with a strict global SQL mode, `no_primary_key`, and the MariaDB types per version;
    - 1,000,000 generated rows;
    - that the container is gone after `stop` or drop.

    No container was left and no Docker volume was created (the volume list was compared before and after).
  - **R3 is enforced in code:** `ensure_harness_endpoint` refuses a host other than `127.0.0.1`, a port that no running test server of this process publishes (also after `stop`), and a port whose connection does not show up in that container's process list. `connection_config` runs it every time. Unit tests: `hosts_other_than_the_ipv4_loopback_address_are_refused`, `a_port_that_no_test_server_of_this_process_publishes_is_refused`, `the_public_check_refuses_before_it_opens_a_connection`. The integration tests also refuse a port that another program listens on, `localhost`, and a stopped server's port.
- Mutation checks. Each change was made for a moment and then reverted, which `cmp` confirmed:
  - without the loopback check, 2 unit tests failed;
  - with a wrong connection id in the proof, the 4 server tests failed with "the port does not reach the test container created for it";
  - publishing on `0.0.0.0` made the 4 server tests fail on "only 3306, only on 127.0.0.1".

  For the advisory entry, limiting it to `bollard` instead of `testcontainers`, or giving it a past expiry date, made `cargo deny check advisories` fail again.
- `pnpm check`: all ten steps pass:
  - cargo test: `noila` 40 passed and 1 ignored, `noila-core` 11, `noila-storage` 29, `noila-test-support` 10 passed, and the 5 integration tests ignored;
  - cargo deny: advisories, bans, licenses and sources ok;
  - Vitest: 19 files, 212 tests, 7 of them for `check-int`.
- Release binary:
  - `cargo tree -p noila -i` finds no path to `noila-test-support`, `testcontainers` or `astral-tokio-tar`.
  - One version the app uses changed: `hyper` 1.13.0 to 1.13.1, because `tonic` (through `bollard`) needs it.
  - `pnpm tauri build --no-bundle`: exit 0, `noila.exe` 16,930,816 bytes. `node scripts/runtime-deps.mjs`: PASS runtime-deps.
- Not verified:
  - Linux and macOS hosts, CI (KI-20);
  - Docker without Docker Desktop, rootless Docker, Podman, and a remote Docker daemon;
  - start-up on a slower machine (the limit is 180 s).
- Known issues: KI-19 and KI-20 added. CHANGELOG: no user-visible change (`Changelog: skip`).
- Decisions: ADR-0018 is new. ADR-0001 gains the pinned versions and image tags, and ADR-0002 an update. `docs/ARCHITECTURE.md` gets the test-support and R3 rows. `CLAUDE.md` and `CONTRIBUTING.md` now describe `pnpm check:int`.
- Files:
  - root: `Cargo.toml` (workspace member), `Cargo.lock`, `deny.toml`, `package.json`, `CLAUDE.md`, `CONTRIBUTING.md`, `KNOWN_ISSUES.md`;
  - `crates/test-support/`: `Cargo.toml`, `src/lib.rs`, `src/error.rs`, `src/generator.rs`, `src/guard.rs`, `src/handshake.rs`, `src/image.rs`, `src/server.rs`, `src/tests.rs`, `sql/noila_fixture.sql`, `sql/noila_fixture_mariadb.sql`, `tests/int_harness.rs`;
  - scripts: `scripts/check-int.mjs`, `scripts/lib/check-int.mjs`, `scripts/lib/check-int.test.mjs`;
  - docs: `docs/ARCHITECTURE.md`, `docs/adr/0001-stack.md`, `docs/adr/0002-licenses.md`, `docs/adr/0018-test-harness.md`, this file.

### T2.1 — Core crate — 2026-12-12
- Branch `feat/T2.1-core-crate`, started by the maintainer on 2026-12-12 ("T2.1 ni boshla"). It was finished on top of the serde fix below, which `pnpm check` needed. Pull request #18, squash-merged by the maintainer on 2026-12-12 as `029c608` after all six checks passed (`changelog`, `check` on Windows and Linux, and the three release dry runs).
- No maintainer decisions were needed. The agent's choices are in ADR-0017:
  - `async-trait`, because an `async fn` in a trait is not dyn compatible on Rust 1.100.1 (error E0038, measured);
  - the whole §7.1 session contract now, with `DbError::NotSupportedYet` for an operation whose task has not come; no command reaches one;
  - `SqlDialect` grows with its users and has only `quote_identifier` for now;
  - secrets in a separate `SecretBundle` of `Secret` values (redacted in `Debug`, wiped on drop), and the dial address apart from the server host in `ConnectionConfig`;
  - no serde or specta in the core;
  - the core's own date and time structs, for zero dates and TIME values beyond 24 hours.
- What was built, in `crates/core` (`noila-core`), with `#![deny(missing_docs)]`:
  - `ConnectionConfig`, `Endpoint`, `TlsConfig`, `TlsMode`, `Secret`, `SecretBundle`;
  - `DbError`, with 13 kinds and stable codes, plus `ServerError` and `SqlPosition`;
  - `DbValue`, with `Date`, `Time` and `DateTime`;
  - `ServerFlavor`, `ServerVersion` (with `parse_prefix`) and `ServerInfo` (with `is_at_least`);
  - the metadata types, and the execution types `ExecOptions`, `ResultColumn`, `StatementStatus`, `ExecSummary` and `TxMode`;
  - the traits `DbDriver`, `DbSession`, `ResultSink`, `CancelQuery` and `SqlDialect`, and `CancelHandle`.

  The app does not use the crate yet.
- Acceptance criteria and evidence:
  - **compiles with documentation:** `RUSTDOCFLAGS="-D warnings" cargo doc -p noila-core --no-deps` passes. `#![deny(missing_docs)]` makes every public item need documentation: a public function without it, added for a moment, failed the build with "missing documentation for a function";
  - **ADR records the trait design:** ADR-0017.
- Tests in `crates/core/src/tests.rs`, 11 passed:
  - versions: `server_version_reads_the_leading_numbers`, `server_version_needs_a_major_and_a_minor_number`, `server_versions_compare_number_by_number`, `feature_detection_checks_the_flavor_and_the_version`;
  - errors: `error_codes_are_distinct_and_in_screaming_snake_case`, `only_a_lost_connection_or_a_closed_session_ends_the_session`, `server_errors_keep_the_servers_code_message_and_position`;
  - other types: `secrets_are_redacted_in_debug_output`, `execution_defaults_to_1000_rows_in_chunks_of_1000`, `the_zero_date_is_recognized`;
  - `the_traits_work_as_trait_objects_across_tasks`, which drives a test double through `Arc<dyn DbDriver>`, `Box<dyn DbSession>` and `&mut dyn ResultSink`. It covers a refused password, 4 of 5 rows in chunks of 3 cut by the row limit, cancelling through a cloned handle, and `DB_NOT_SUPPORTED_YET`.
- Mutation check: three changes made for a moment each failed one test:
  - feature detection that ignored the flavor;
  - a timeout that ended the session;
  - a major number alone accepted as a version.
- `pnpm check`, final run: all ten steps pass:
  - cargo test: `noila` 40 passed and 1 ignored, `noila-core` 11 passed, `noila-storage` 29 passed;
  - cargo deny: advisories, bans, licenses and sources ok;
  - vitest: 18 files, 205 tests;
  - js licenses: 274 npm packages.
- Release binary: `cargo tree -p noila -i noila-core` finds no path from the app to the core. `pnpm tauri build --no-bundle` and `node scripts/runtime-deps.mjs` gave PASS runtime-deps.
- Not verified or not run:
  - `pnpm check:int`: NOT RUN. It does not exist until T2.2, and nothing here talks to a server;
  - no driver implements the traits yet (T2.3 onward);
  - the cost of the boxed futures was not measured.
- Known issues: none added. CHANGELOG: no user-visible change (`Changelog: skip`).
- Decisions: ADR-0017. `docs/ARCHITECTURE.md` now states the two dependency rules as decided. Exact versions are in ADR-0001: `async-trait` 0.1.92 and `zeroize` 1.9.2. `CLAUDE.md`: the `release:prepare` line no longer says "six places", because each workspace crate adds one in `Cargo.lock`.
- Files:
  - root: `Cargo.toml` (workspace member), `Cargo.lock`, `CLAUDE.md`;
  - `crates/core/`: `Cargo.toml`, `src/lib.rs`, `src/config.rs`, `src/driver.rs`, `src/error.rs`, `src/exec.rs`, `src/meta.rs`, `src/server.rs`, `src/value.rs`, `src/tests.rs`;
  - docs: `docs/ARCHITECTURE.md`, `docs/adr/0001-stack.md`, `docs/adr/0017-core-crate-and-driver-traits.md`, this file.

### Fix — serde 1.0.230, after crates.io yanked 1.0.229 — 2026-12-12
- Branch `fix/serde-1.0.230`, pull request #17, squash-merged as `3c15440` after every CI check passed, including the three release dry runs. Found while checking T2.1: `cargo deny` failed with `error[yanked]` for `serde`, `serde_core` and `serde_derive` 1.0.229, which crates.io has yanked; 1.0.230 was published on 2026-12-08. The app and `noila-storage` pinned `=1.0.229`, so CI would have failed for every pull request.
- Change: `serde = "=1.0.230"` in `apps/desktop/src-tauri/Cargo.toml` and `crates/storage/Cargo.toml`; `cargo update -p serde --precise 1.0.230` changed exactly `serde`, `serde_core` and `serde_derive` in `Cargo.lock`. ADR-0001's pinned version is updated; ADR-0011 keeps the version of T1.4.
- Evidence: `pnpm check` passes all ten steps (cargo deny: advisories, bans, licenses and sources ok; cargo test: `noila` 40 passed and 1 ignored, `noila-storage` 29 passed). `pnpm tauri build --no-bundle` and `node scripts/runtime-deps.mjs`: PASS runtime-deps.
- `pnpm check:int`: NOT RUN, it does not exist until T2.2. CHANGELOG: no user-visible change (`Changelog: skip`). T2.1 was then moved onto `main` by cherry-pick; the trees were compared, nothing was force-pushed.

### Checkpoint C, part 2 — v0.1.0 and v0.1.1 published, in-app update tested, checkpoint passed — 2026-12-12
- Branch `docs/checkpoint-c-results`. The results are also in the "Results" table of `docs/manual-tests/v0.1.md`.
- Step 5.1 (agent): pull requests #14, `feat: open the release notes from the help menu` (`a85b042`), and #15, `chore(release): v0.1.1` (`b35c80c`), squash-merged on 2026-12-08 after their CI passed. The release commits of #15 were prepared on the branch of #14 and moved onto `main` by cherry-pick after #14 was merged; the trees were compared, nothing was force-pushed.
- Step 5.2: the agent created the annotated tag `v0.1.1` ("Noila 0.1.1") on `b35c80c` and pushed it on 2026-12-08, at the maintainer's request ("Tagni qo'y va push qil"). [Run 48039628864](https://github.com/NoilaDB/noila/actions/runs/48039628864):
  - attempt 1: `draft release` passed; the three `bundle` jobs waited for the `release` environment and were cancelled on 2026-12-09 at 00:05 UTC with no approval recorded (the API does not say what cancelled them). The maintainer had reported approving it ("Ikkalasi tayyor");
  - attempt 2: the agent re-ran the cancelled jobs on 2026-12-12; the maintainer approved; `bundle` on Windows, Linux and macOS and `checksums` passed. The agent did not approve the environment.
- The agent's check of the draft "Noila 0.1.1", with a throwaway script (first run on the v0.1.0 draft, where it gave the same results as the earlier check by hand): the 11 files, with the sizes the API gives; every checksum in `SHA256SUMS.txt`; the four updater signatures with the app's public key, and a file with one bit changed refused; `latest.json` with version 0.1.1, 11 platform entries whose URLs are assets of this release and whose signatures equal the `.sig` files; the text equal to the 0.1.1 section of `CHANGELOG.md` (22 lines), with an https link. `pub_date` is 2026-12-12, the day of attempt 2.
- Step 4.1: the maintainer published v0.1.0 on 2026-12-12 (07:29 UTC), but as a pre-release: GitHub had no latest release, and `https://github.com/noiladb/noila/releases/latest/download/latest.json` returned 404. At the maintainer's request ("Ha, o'zing qil") the agent ran `gh release edit v0.1.0 --prerelease=false --latest`; the address then returned a file identical to the checked `latest.json` of v0.1.0, whose notes equal the published release text.
- Steps 4.2 and 5.3: not run. The maintainer chose to go on ("keyinchalik tekshiramiz", we check it later); the agent said that both can only be run before v0.1.1 is published, and the maintainer confirmed publishing ("Ha, publish qil"). Noila is not installed in the agent's Windows account, so the agent could not run them. At the server: while v0.1.1 was a draft, the updater address served the `latest.json` of v0.1.0.
- Step 5.4: the agent published v0.1.1 as the latest release on 2026-12-12 (09:30 UTC), at the maintainer's request, after checking that its files were the ones checked. Then the updater address and `releases/latest/download/` served files identical to the checked `latest.json`, `SHA256SUMS.txt` and Windows installer, and the Windows URL in `latest.json` (a REST API asset URL, ADR-0014) downloaded the checked installer without signing in.
- Steps 6.1 to 6.6: passed, as reported by the maintainer on 2026-12-12 ("Hammasi o'tdi", all passed), without notes per step.
- Known issues: KI-18 retitled "In-app updates are tested only on Windows" (Linux and macOS, and the draft check in the app, stay open); KI-2 says that v0.1.1 was tested through the in-app update. `README.md`: the update from v0.1.0 to v0.1.1 was tested on Windows 11.
- Step 7.1: passed, as reported by the maintainer on 2026-12-12 ("7.1 ham o'tdi", 7.1 passed too), without notes.
- Checkpoint C passed on 2026-12-12, and with it Phase 1.
- `pnpm check:int`: NOT RUN, no database work. CHANGELOG: no user-visible change (`Changelog: skip`).
- Not verified: steps 4.2 and 5.3 (not run); Linux and macOS (KI-15).

### Checkpoint C, part 1 — v0.1.0 tagged, built and tested — 2026-12-08
- Started by the maintainer on 2026-12-07 ("Relizni chiqar"). Script: `docs/manual-tests/v0.1.md`; the results are also in its "Results" table.
- Step 1.1 (agent): pull request #13, `chore(release): v0.1.0`, squash-merged as `146b392` on 2026-12-07.
- Steps 2.1 and 2.2: the agent created the annotated tag `v0.1.0` on `146b392` and pushed it on 2026-12-07, at the maintainer's request ("O'zing push qil"), after checking that the local `main` was equal to `origin/main` and that no tag existed. The script gives these steps to the maintainer.
- Step 2.3: the maintainer approved the `release` environment on 2026-12-08 (about 03:34 UTC). [Run 47879470659](https://github.com/NoilaDB/noila/actions/runs/47879470659): `draft release`, `bundle` on Windows, Linux and macOS, and `checksums` passed; `PASS runtime-deps` in each bundle job; `PASS release assets` in `checksums`.
- The agent's check of the draft "Noila 0.1.0" ("Draftni tekshir"), on downloads in a scratch folder; nothing was run:
  - its text is identical to the 0.1.0 section of `CHANGELOG.md` (34 lines), compared with `releaseNotes` from `scripts/lib/release-info.mjs`;
  - the 11 files of step 2.3; `sha256sum --check SHA256SUMS.txt`: OK for all 10 listed files, none missing or extra;
  - each `.sig` file and each signature in `latest.json` verified against the public key in `tauri.conf.json` (key ID 534ADD5776746771) with a throwaway script: Ed25519 over the file's BLAKE2b-512 hash, and the global signature over the trusted comment. The script rejected a file with one bit changed. The trusted comment of the macOS signature names `Noila.app.tar.gz`, the bundler's file name before tauri-action renames the upload; the signature itself verifies;
  - `latest.json`: version 0.1.0; 11 platform entries, including the six required ones; each URL is a REST API URL of an asset of this release (ADR-0014); the notes are equal to the 0.1.0 section.
- Steps 3.1 to 3.8: passed, as reported by the maintainer on 2026-12-08 ("Sinovlar o'tdi", the tests passed), without notes per step. The optional steps were not reported.
- Known issues: KI-8 closed (removed) by steps 3.4 and 3.5, the native-feel rules in the release build; the dev-build "Inspect" menu, an optional step, was not reported. KI-2 and KI-18 updated with what was tested.
- Version 0.1.1: nothing failed, so it gets a small user-visible change. The maintainer chose "Release notes" in the help menu on 2026-12-08, from two options the agent offered (the other was "Report a problem").
- Not verified yet: publishing (steps 4.1 and 4.2), v0.1.1 and the in-app update (steps 5 and 6), uninstalling (7.1).

### T1.10 — Phase close — 2026-12-07
- Branch `docs/T1.10-phase-close`, pull request #12, squash-merged.
- The maintainer started the task ("T1.10 ni boshla"). No questions were needed; the agent's decisions are in ADR-0016.
- What was built:
  - `pnpm release:prepare <version> [--date YYYY-MM-DD]` (`scripts/release-prepare.mjs`, pure functions in `scripts/lib/release-prepare.mjs`, 17 tests): on a clean tree, sets the new version in `Cargo.toml`, the workspace packages of `Cargo.lock`, `tauri.conf.json` and both `package.json` files; moves `[Unreleased]` under `## [<version>] - <date>` (UTC); appends each open `KNOWN_ISSUES.md` entry (number, title, detail) as "Known issues"; updates the link references; checks the result with the release workflow's functions and `cargo metadata --locked --offline`. It refuses an older or equal version, an invalid one, a dirty tree and an empty `[Unreleased]`, and does not commit;
  - `docs/manual-tests/v0.1.md`: the Checkpoint C script in seven parts (prepare, tag and build, install and try from the draft, publish, v0.1.1, update in the app, uninstall), each step with its expected result, plus optional steps, what it does not cover, a results table, and the review of the Phase 1 acceptance criteria;
  - `README.md`: the status line, and an "Install" section with the Windows SmartScreen steps, the checksum check, Linux and macOS (experimental, with the Gatekeeper steps), updates and how to turn the check off, and uninstalling;
  - `CODE_SIGNING_POLICY.md`: ready for a SignPath Foundation application; says that nothing is signed yet, and lists the missing points (conditions read on signpath.org/terms by a research agent).
- Acceptance criterion and evidence:
  - **the script reviewed for completeness against the phase's acceptance criteria:** the table "Coverage of the Phase 1 acceptance criteria" at the end of `docs/manual-tests/v0.1.md` maps each criterion of T1.1 to T1.10 and Checkpoint C to its evidence and to the steps that check it again. Gaps it closes: the T1.3 visual check in the release build (KI-8) and the T1.9 end-to-end proof (KI-18).
- Also checked:
  - `release:prepare 0.1.0` in a throwaway worktree of `main` (a local commit, deleted afterwards): exactly six files changed, 16 open entries copied, 34 lines of notes; `node scripts/release-info.mjs --tag v0.1.0` passed on the result; the refusals worked. The first trial found and fixed a bug (the full `cargo metadata` output overflowed Node's 1 MiB buffer);
  - the run of `CI` on `main` for the T1.9 merge commit acbd8ca (run 47858848583): success.
- `pnpm check` locally: PASS for all ten steps. `pnpm check:int`: NOT RUN, no database work.
- Not verified: a real release and each step of the script (Checkpoint C); the README's Linux and macOS steps (KI-15).
- CHANGELOG: the install instructions and the code signing policy; the first line no longer says that the app runs only from source. Known issues: KI-1, KI-8, KI-14 and KI-18 updated.
- Files: `scripts/release-prepare.mjs`, `scripts/lib/release-prepare.mjs` and its test (new), `package.json`, `docs/manual-tests/v0.1.md` (new), `README.md`, `CODE_SIGNING_POLICY.md` (new), `CHANGELOG.md`, `KNOWN_ISSUES.md`, `CLAUDE.md`, `CONTRIBUTING.md`, `docs/adr/0016-phase-close.md` (new), ADR-0003, `docs/ARCHITECTURE.md`, this file.

### T1.9 — Updater UI — 2026-12-07
- Branch `feat/T1.9-updater-ui`, pull request #11, squash-merged.
- The maintainer started the task ("T1.9 ni boshla"). No questions were needed; the agent's decisions are in ADR-0015.
- What was built:
  - Rust, in `apps/desktop/src-tauri/src`:
    - `updater.rs`: the commands `check_for_update`, `install_update`, `get_update_settings` and `set_update_check_automatically`; the version rule `is_update` (newer by precedence, no downgrades, pre-releases only to pre-releases); connect and read timeouts; the error codes `UPDATE_CHECK_FAILED`, `UPDATE_DOWNLOAD_FAILED`, `UPDATE_INSTALL_FAILED`, `UPDATE_NONE_PENDING` and `UPDATE_SIGNATURE_INVALID`, each logged with a redacted detail; the setting `updater.check_automatically` in the app database;
    - `links.rs`: `open_external_link`, https URLs only, without credentials; `launch.rs`: the shared `explorer.exe` and `open` launchers; `tls.rs`: the `ring` provider, installed first in `main`; `test_support.rs`: a per-thread logger for tests that check log lines;
    - `tauri.conf.json`: `requireSignedVersion: true` and the `passive` Windows install mode; the updater plugin added in `main.rs`; the five new commands in `ipc.rs`, `build.rs` and `capabilities/main.json`, with no `updater:` permission;
    - `deny.toml` bans `aws-lc-rs` and `aws-lc-sys` (ADR-0006);
  - UI, in `apps/desktop/src`:
    - `markdown/Markdown.tsx`: Markdown from `marked` 18.4.0's lexer rendered to React elements, with no raw HTML, no images and https links as buttons;
    - `updater/`: the store, the actions, the automatic checks (10 seconds after start-up, then every 24 hours), the update dialog (a native `<dialog>`) and the "Update available" button in the status bar;
    - the help menu gained "Check for updates…" and "Check for updates automatically";
  - release: the draft job passes the `CHANGELOG.md` section to tauri-action as `releaseBody`, and `scripts/release-assets.mjs --notes` fails if `notes` in `latest.json` is empty or different.
- Acceptance criteria and evidence (`pnpm check`, all ten steps PASS):
  - **unit tests for version comparison:** `updater::tests` for a newer, equal and older version, build metadata and pre-releases;
  - **the failed-signature path:** against a local HTTP server, with a throwaway key pair made for the tests (the private keys were deleted; only the public key and signatures are in the tests), a tampered package, a package signed by another key, one signed for another version and one signed without a version are each refused with `UPDATE_SIGNATURE_INVALID`, logged once at error level, and refused again by the plugin's `install`; a correctly signed package verifies;
  - **end-to-end proof:** Checkpoint C, as MASTER.md §13 says.
- Also checked:
  - a release build started through File Explorer made its automatic check 10.7 seconds after start-up: its log has `update check failed (UPDATE_CHECK_FAILED): Could not fetch a valid release JSON from the remote`, so the webview's permissions, the settings command and TLS with `ring` work, and GitHub answered with an error status because no release exists;
  - the run of `CI` on `main` for the T1.8 merge commit 6a0159f (run 47815057894): `check (windows-latest)` and `check (ubuntu-22.04)` passed;
  - the first dry run on the pull request (run 47837054666) failed the runtime-dependency gate on Windows: the updater's HTTPS client adds `ws2_32.dll`, `crypt32.dll` and `bcrypt.dll`, all part of Windows. The agent had not run `node scripts/runtime-deps.mjs` on the release binary before pushing. They were added to `docs/runtime-deps.md`, with the Security and SystemConfiguration frameworks for macOS, read in the crates' link attributes; the gate then passed locally. The macOS dry run of that run never got a runner and was cancelled after 15 minutes. The second run (47844797376) passed on Windows and Linux; on macOS it confirmed the two frameworks and found a third, OSAKit, which the updater plugin uses to replace the app with administrator rights through AppleScript; it was added too.
- Not verified: the help-menu items, the dialog and the status-bar button in the running app (the screen locked before they were clicked; component tests cover them); opening a link from the release notes in the running app; installing an update on any platform; the release notes in a real `latest.json`; .deb and .rpm self-update (KI-15, KI-18).
- `pnpm check:int`: NOT RUN, no database work.
- CHANGELOG: in-app updates and the release notes. Known issues: KI-15 updated; KI-18 added.
- Files: `apps/desktop/src-tauri/` (`Cargo.toml`, `build.rs`, `tauri.conf.json`, `capabilities/main.json`, `src/main.rs`, `ipc.rs`, `logging.rs`, and the new `launch.rs`, `links.rs`, `tls.rs`, `test_support.rs`, `updater.rs`), `apps/desktop/` (`package.json`, `src/ipc/bindings.ts`, `src/i18n/en.ts`, `src/shell/HelpMenu.tsx` and its test, `src/shell/StatusBar.tsx`, `src/components/ui/dropdown-menu.tsx`, `src/test-setup.ts`, `src/test/stubs.ts`, and the new `src/markdown/` and `src/updater/`), `.github/workflows/release.yml`, `.github/actions/bundle/action.yml`, `scripts/release-assets.mjs`, `scripts/lib/release-info.mjs` and its test, `deny.toml`, `Cargo.lock`, `pnpm-lock.yaml`, `CHANGELOG.md`, `KNOWN_ISSUES.md`, `docs/runtime-deps.md`, `docs/adr/0015-updater-ui.md` (new), ADR-0003, ADR-0006, ADR-0012, ADR-0014, `docs/ARCHITECTURE.md`, this file.

### T1.8 — Release pipeline — 2026-12-07
- Branch `ci/T1.8-release-pipeline`, pull request #10, squash-merged.
- The maintainer started the task ("T1.8 ni boshla"). Answers in a question dialog on 2026-12-05, recorded in ADR-0014:
  1. "Faqat .deb va .rpm (Recommended)": releases ship the .deb and .rpm packages and no AppImage, which would carry 171 libraries from 113 Debian packages, many under the LGPL. MASTER.md §9.1 still names the AppImage; the maintainer updates it (KI-16);
  2. "NOTICE ga yozuv (Recommended)": `NOTICE` names the WebView2 bootstrapper and the statically linked Visual C++ runtime, with Microsoft's terms;
  3. "Sen o'chir (Recommended)": the agent deletes the test release, tag and branch after recording the evidence.
- Decided by the agent (ADR-0014): Tauri's GStreamer plugin `libgsttauriasset.so`, which the Tauri 2.13 bundler adds to every .deb and .rpm, stays and is recorded (KI-17); Noila does not enable the asset protocol, so it is never loaded.
- What was built:
  - `.github/workflows/release.yml`: for a `v*` tag, `draft release` (version and tag check, notes from CHANGELOG.md, draft created through the REST API), `bundle` on `windows-latest`, `ubuntu-22.04` and `macos-latest` in the environment `release` (tauri-action 1.0.0 pinned by SHA, then the gate), and `checksums` (`latest.json` check, `SHA256SUMS.txt`); for pull requests that touch the build, `dry run` on the same three platforms without signing;
  - `.github/actions/bundle/action.yml`, the shared build steps, with a Linux package report;
  - `scripts/release-info.mjs`, `scripts/release-assets.mjs`, `scripts/runtime-deps.mjs` and their libraries, with tests; `docs/runtime-deps.md`, the allowlist (26 Windows DLLs, 14 Linux and 14 macOS libraries);
  - `tauri.conf.json`: bundle targets `nsis`, `deb`, `rpm`, `app`, `dmg`; per-user NSIS installer with the embedded WebView2 bootstrapper; updater artifacts with the public key and endpoint from `CLAUDE.md`.
- Acceptance criteria and evidence:
  - **a test pre-release tag produces a draft with all artifacts:** `v0.0.1-test.2` on commit ed0ce9f, run 47797530419 (2026-12-07): all jobs passed; the draft had the NSIS installer, the .deb, the .rpm and the macOS updater archive, each with a `.sig`, the universal .dmg, `latest.json` and `SHA256SUMS.txt`. Checked locally: `sha256sum --check` passes, all four signatures verify against the public key (key ID `534ADD5776746771`), and `latest.json` resolves to the right asset for each of its 11 platforms. The maintainer asked the agent to push the test tags ("o'zing qilib yubora olsang qil", "Sen push qil") and approved the environment for each run;
  - **the gate output is attached to the pull request:** a comment on pull request #10 with the gate output of each platform of run 47797530419 (all PASS).
  - The first test tag `v0.0.1-test.1` (run 47519218943) found three problems, all fixed before the second: a race in the draft lookup, signing secrets that did not match the key (set again by the maintainer on 2026-12-07), and a `latest.json` check that expected download URLs instead of tauri-action's API asset URLs. Details in ADR-0014.
  - Both test releases, tags and branches were deleted on 2026-12-07, and the releases list and the remote refs were read back empty.
- Also changed: `serde_json` 1.0.154 to 1.0.157 for RUSTSEC-2026-0649 and RUSTSEC-2026-0650, which `cargo deny` began to report during the task.
- `pnpm check` locally: PASS for all ten steps. `pnpm check:int`: NOT RUN, no database work. Dry runs on the pull request: green on all three platforms.
- Not verified: installing or starting the Linux and macOS packages (KI-15); in-app updates (T1.9, Checkpoint C); code signing (KI-14).
- CHANGELOG: the installers. Known issues: KI-2 updated; KI-14, KI-15, KI-16 and KI-17 added.
- Files: `.github/workflows/release.yml`, `.github/actions/bundle/action.yml`, `scripts/` (release, assets and gate scripts and tests, `changelog-gate.mjs`), `apps/desktop/src-tauri/tauri.conf.json` and `Cargo.toml`, `crates/storage/Cargo.toml`, `Cargo.lock`, `NOTICE`, `CHANGELOG.md`, `KNOWN_ISSUES.md`, `CLAUDE.md`, `CONTRIBUTING.md`, `docs/runtime-deps.md`, `docs/adr/0014-release-pipeline.md` (new), ADR-0001, ADR-0002, ADR-0003, `docs/ARCHITECTURE.md`, this file.

### T1.7 — CI — 2026-12-05
- Branch `ci/T1.7-ci`, pull request #8, squash-merged; the first pull request checked by CI.
- The maintainer started the task ("Ha, boshla"). Answers in a question dialog, recorded in ADR-0013:
  1. "Ha, qo'sh (Recommended)": once CI is green, its three checks are required by the ruleset `main`, accepted only from GitHub Actions, with no "up to date" requirement;
  2. "Ha, label yarat (Recommended)": the label `skip-changelog` is created, and the gate accepts the label or the trailer;
  3. "Swatinem/rust-cache (Recommended)": Rust builds are cached with this third-party action, pinned by SHA.
- What was built:
  - `.github/workflows/ci.yml`: the job `check` runs `pnpm check` on `windows-latest` and `ubuntu-22.04`, for pull requests and pushes to `main`, with `contents: read`;
  - `.github/workflows/changelog.yml` with `scripts/check-changelog.mjs` and `scripts/lib/changelog-gate.mjs` (13 tests): the job `changelog` passes when the `[Unreleased]` section changed since the merge base, a commit has the trailer `Changelog: skip`, or the pull request has the label `skip-changelog`;
  - actions pinned by commit SHA: `actions/checkout` 7.0.1, `actions/setup-node` 7.2.0, `Swatinem/rust-cache` 2.9.3 (ADR-0001 rows);
  - the label `skip-changelog`, created through `gh` (read back from the API);
  - on Linux only `libwebkit2gtk-4.1-dev` is installed: no OpenSSL, D-Bus or xdo development packages are needed.
- Acceptance criteria and evidence:
  - **the changelog gate fails on a test pull request without an entry:**
    - pull request #9 (base `ci/T1.7-ci`, closed without merging, branch deleted) changed the "Open log folder" menu text, with no entry and no trailer;
    - run 47489362401 failed: "Checked 1 commits from eda8b8b to 2a375d6. FAIL changelog: no entry under [Unreleased] in CHANGELOG.md…", exit code 1;
    - with the label `skip-changelog` added, run 47489496409 passed: "the pull request has the label skip-changelog";
    - its `CI` run was cancelled when the pull request was closed (not needed for the test);
  - **a green run on `main`:** run 47490538219 of `CI`, the push of the squash-merge commit c8ba522: `check (windows-latest)` passed in 8 minutes 43 seconds and `check (ubuntu-22.04)` in 6 minutes 9 seconds (read once after the merge, recorded in T1.8). Before the merge, both platforms were green on the pull request (below);
  - the three checks are required by the ruleset `main` since 2026-12-05 06:37 UTC, added through `gh` after both platforms were green and read back from `rules/branches/main`: `check (windows-latest)`, `check (ubuntu-22.04)`, `changelog`, each accepted from the GitHub Actions app only, without the "up to date" requirement.
- Also checked:
  - the gate script on real history: pull request #6 fails, #7 (trailer) passes, the T1.5 fix commit (an entry) passes, #6 with the label passes;
  - on pull request #8:
    - `changelog` passed on the trailer, with Node.js 26.14.0 resolved from `package.json`;
    - `check (ubuntu-22.04)` passed all ten steps in 5 minutes 3 seconds with an empty cache: `noila` 20 passed and 1 ignored, `noila-storage` 29 passed, `cargo deny` ok, Vitest 12 files, 272 npm packages, 116 text files. It was the first Linux build, including the non-Windows code of "Open log folder" (KI-11 updated);
    - `check (windows-latest)` passed all ten steps in 7 minutes 42 seconds with an empty cache (cargo-deny's build: 2 minutes 51 seconds): `noila` 21 passed and 1 ignored (the extra test is Windows-only), `noila-storage` 29 passed, `cargo deny` ok, Vitest 12 files, 273 npm packages, 116 text files;
    - run 47489099200 (`CI`) and 47489099123 (`Changelog`), on commit eda8b8b.
- `pnpm check` locally: PASS for all ten steps (Vitest 117 tests); exit code 0. `pnpm check:int`: NOT RUN, no database work.
- Not verified: macOS (no CI job, MASTER.md §13 names Windows and Linux); starting the app on Linux; a pull request from a fork.
- CHANGELOG: no user-visible change (`Changelog: skip`). Known issues: KI-2 and KI-11 updated.
- Files:
  - root: `.github/workflows/ci.yml`, `.github/workflows/changelog.yml`, `scripts/check-changelog.mjs`, `scripts/lib/changelog-gate.mjs`, `scripts/lib/changelog-gate.test.mjs`, `CLAUDE.md`, `CONTRIBUTING.md`, `KNOWN_ISSUES.md`;
  - docs: `docs/adr/0013-ci.md` (new), `docs/adr/0001-stack.md`, `docs/ARCHITECTURE.md` (index rows for ADR-0012, which was missing, and ADR-0013), this file.

### Checkpoint B, part 2 — branch rules, release environment, signing key — 2026-12-05
- Branch `docs/checkpoint-b`, squash-merged through a pull request, the first under the new ruleset. Documentation only. CI not run: CI arrives in T1.7.
- The maintainer started it after the IPC bindings task ("Ha, boshla"). Answers in a question dialog:
  1. "Bypass'siz ruleset (Recommended)": the branch rules apply to everyone, administrators included;
  2. "Agent gh orqali (Recommended)": the agent applies the branch rules and the environment through the GitHub API with the maintainer's `gh` login;
  3. "Tasdiq + faqat v* tag (Recommended)": only `v*` tags reach the signing secrets, and the maintainer approves each release run;
  4. "Ha, yoqilgan": two-factor authentication is on for the maintainer's GitHub account.
- Done by the agent, each read back from the API afterwards:
  - ruleset `main` (id 28806058, active) on the default branch:
    - pull request required, 0 approvals, squash only;
    - linear history required;
    - no force-push, no deletion;
    - no bypass actors.

    GitHub added `require_extra_approval_for_unattributed_changes: true` by itself. It was left on, because the commits are attributed to `Erkinbek` (checked on pull request #6's commit), and this pull request tests it.
  - environment `release`:
    - required reviewer `Erkinbek`, self-review allowed;
    - custom deployment policy with the single tag pattern `v*`;
    - `can_admins_bypass: false`. GitHub's default was `true`, which would let an administrator run from another ref; turned off to match answer 3.
- Done by the maintainer, in their own terminal:
  - `pnpm tauri signer generate`, with the key files outside the repository;
  - an offline backup of the private key and its password;
  - the secrets `TAURI_SIGNING_PRIVATE_KEY` (06:17 UTC) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (06:18 UTC) in the `release` environment;
  - the public key file shared in the chat.

  The agent listed the secret names only; there are no repository-level secrets. The public key decodes as a minisign public key with key ID `534ADD5776746771`. The agent did not see the private key or the password.
- Recorded:
  - `CLAUDE.md` "Constants": the public key, the branch rules and the release environment;
  - ADR-0003 "Update at Checkpoint B";
  - notes for T1.7 and T1.8 under "Other notes".
- The ruleset in practice:
  - this pull request (#7) was `MERGEABLE` with merge state `CLEAN` and no review, so the 0-approval rule and the unattributed-changes setting let the maintainer's own pull request through;
  - GitHub reported `viewerCanMergeAsAdmin: false`, consistent with no bypass;
  - a direct push to `main` was NOT tested: the agent's own permission check refused the command, and the agent did not try another way. The rules read back from `GET /repos/NoilaDB/noila/rules/branches/main` list deletion, non-fast-forward, linear history and the pull-request rule.
- `pnpm check`: PASS for all ten steps (rustfmt, clippy, cargo test, cargo deny, prettier, eslint, typecheck, vitest, js licenses, r1 names); exit code 0. `pnpm check:int`: NOT RUN, no database work.
- Not verified: a release run that uses the environment, its tag rule, its approval and its secrets (T1.8).
- CHANGELOG: no user-visible change (`Changelog: skip`). Known issues: none changed.
- Files: `CLAUDE.md`, `docs/adr/0003-updater-and-release.md`, this file.

### T1.6 — IPC bindings generated by tauri-specta — 2026-12-05
- Branch `feat/T1.6-ipc-bindings`, squash-merged through a pull request. CI not run: CI arrives in T1.7.
- The maintainer started the task: "Ha, boshla" (yes, start), after T1.6d. The task and its order were decided in T1.6d ("T1.6 dan keyin alohida"). No new decisions were needed.
- What was done (ADR-0007, "Update in T1.6, IPC bindings"):
  - the crates.io index on 2026-12-05 had no release without `paste` (tauri-specta 2.0.0-rc.29, specta 2.0.0-rc.28 and specta-typescript 0.0.15 are the latest), so the three were added, pinned exactly, with Tauri's `specta` feature;
  - `deny.toml`: an ignore entry for RUSTSEC-2024-0436 with a reason, `expiry = "2027-03-05"` and `allow = ["specta", "tauri-specta"]`; KI-13 added;
  - `apps/desktop/src-tauri/src/ipc.rs`: the one command list, the handler (builder leaked once), the export step and the drift test;
  - `pnpm ipc:bindings` writes `apps/desktop/src/ipc/bindings.ts`, which is committed and excluded from Prettier;
  - the UI calls `commands.openLogFolder()` from the bindings. `commands.ts` became `command-error.ts`, with only `isCommandError`, which now narrows to the generated `CommandError_Serialize`. KI-10 closed.
- Acceptance (ADR-0007 point 3) and evidence:
  - **a Rust test fails when the committed bindings differ from a fresh export:** `ipc::tests::committed_bindings_match_a_fresh_export` failed before the file existed ("bindings.ts is out of date: run `pnpm ipc:bindings`") and passes with it;
  - mutation check: with `detail` renamed through serde in `error.rs`, the drift test failed. After `pnpm ipc:bindings`, `tsc` failed with `HelpMenu.tsx(49,39): error TS2339: Property 'detail' does not exist on type 'CommandError_Serialize'`. Both files were restored from copies, and the test and `tsc` passed again;
  - the `paste` entry: with a past expiry date, and with `tauri-specta` left out of `allow` (changed copies of `deny.toml` in the agent's scratch folder), `cargo deny check advisories` failed again with exit code 1. Without the entry it fails on RUSTSEC-2024-0436;
  - Prettier reports `bindings.ts` unformatted when the ignore file is bypassed (exit code 1), which is why it is excluded. ESLint and `tsc` pass on it.
- Tests changed: `HelpMenu.test.tsx` now expects the generated wrapper's exact call, `invoke("open_log_folder", undefined, undefined)`. The `isCommandError` tests moved with the file, unchanged.
- `pnpm check`: PASS for all ten steps (rustfmt, clippy, cargo test with `noila` 21 passed and 1 ignored and `noila-storage` 29 passed, cargo deny with advisories, bans, licenses and sources ok, prettier, eslint, typecheck, vitest with 11 files and 104 tests, js licenses, r1 names); exit code 0.
- `pnpm check:int`: NOT RUN, no database work (it does not exist until T2.2).
- Checked in the running app on Windows 11:
  - `pnpm tauri build`: `target/release/noila.exe` is 13,147,648 bytes, 295,424 more than the build from `main` before this task;
  - started through File Explorer (`explorer.exe`); the agent chose "Open log folder" in the help menu;
  - the real log file got `opening the log folder C:\Users\<user>\AppData\Local\dev.noiladb.noila\logs` with no error line, 69 seconds after "Noila 0.0.0 starting". The agent read it through `\\localhost\C$\…`, because its own shell reads the redirected copy under its host app's package folder;
  - File Explorer's window list showed that folder open;
  - the agent closed the folder window and the app afterwards.
- Not verified: Linux and macOS; the ACL refusal and channels again (the spike measured them with the same versions).
- CHANGELOG: no user-visible change. Known issues: KI-10 closed (removed), KI-13 added.
- Files:
  - root: `Cargo.lock`, `package.json`, `deny.toml`, `.prettierignore`, `CLAUDE.md`, `CONTRIBUTING.md`, `KNOWN_ISSUES.md`;
  - `apps/desktop/src-tauri/`: `Cargo.toml`, `src/ipc.rs` (new), `src/main.rs`, `src/error.rs`, `src/logging.rs`;
  - `apps/desktop/src/`: `ipc/bindings.ts` (new, generated), `ipc/command-error.ts` and `ipc/command-error.test.ts` (renamed from `commands.ts` and `commands.test.ts`), `shell/HelpMenu.tsx`, `shell/HelpMenu.test.tsx`;
  - docs: `docs/ARCHITECTURE.md`, `docs/adr/0001-stack.md`, `docs/adr/0007-ipc-type-generation.md`, `docs/adr/0012-logging.md`, this file.

### T1.6d — IPC type generation spike: specta and tauri-specta vs ts-rs — 2026-12-05
- Spike branch `spike/T1.6d-ipc-types` (commit `e0858c8`), pushed and not merged. Both generators are in the app crate behind the features `ipc-specta` and `ipc-ts-rs`, with a spike module, a panel shown only in the running app, the README and the raw results in `spikes/t1-6d-ipc-types/`. ADR branch `docs/T1.6d-adr-0007`, squash-merged through a pull request. CI not run: CI arrives in T1.7.
- Maintainer decisions in this session (question dialog, 2026-12-05):
  1. "tauri-specta (Recommended)": tauri-specta 2.0.0-rc.29 with specta 2.0.0-rc.28, pinned exactly. This approves the pre-release and an ignore entry with an expiry date for the `paste` advisory until a release without it;
  2. "T1.6 dan keyin alohida (Recommended)": the generator is wired in by a separate task right after T1.6, which closes KI-10.
- What was measured (details and numbers in ADR-0007):
  - on the same Rust types: the generated TypeScript against the `serde_json` output with `tsc` (strict, `exactOptionalPropertyTypes`), Prettier and ESLint, in default and configured forms, and specta's per-field overrides;
  - a drift check before and after renaming a command argument;
  - three release builds, and the tauri-specta build in the running app (channel events, a command error, an ACL refusal, 64-bit values);
  - dependency trees for three targets, `cargo deny`, clippy with every feature combination;
  - release status from crates.io and GitHub.
- Main findings:
  - only tauri-specta generates the command wrappers. A renamed argument failed its drift check, and the regenerated binding sent the new key. With ts-rs nothing failed, and the handwritten wrapper kept sending the old key;
  - with default settings, ts-rs types disagree with serde in 5 places (`bigint` for 64-bit integers, a required `detail` that serde omits). Configured, neither generator had a type error. specta refuses `i64` and `u64` until told how to export them;
  - tauri-specta types a `Channel` argument with the deserialize phase. Its 2024-edition `invoke_handler(&self)` needs a builder that lives for the whole run;
  - `paste` (RUSTSEC-2024-0436, unmaintained) comes in through specta's `function` feature and fails `cargo deny`. tauri-specta's unreleased main branch removes it together with `#[specta::specta]`;
  - `noila.exe` grows by 512 bytes with ts-rs and by 328,704 bytes with tauri-specta;
  - neither generator's output is Prettier-formatted;
  - in the webview, an ACL refusal is a plain string, and 64-bit values lose precision.
- The spike's release binary was replaced by a build from `main` (`target/release/noila.exe`, 12,852,224 bytes) after the ADR branch was created.
- `pnpm check`:
  - on the spike branch: nine steps pass, and `cargo deny` fails on the `paste` advisory (a finding);
  - on the ADR branch: PASS for all ten steps (rustfmt, clippy, cargo test, cargo deny, prettier, eslint, typecheck, vitest, js licenses, r1 names); exit code 0.
- `pnpm check:int`: NOT RUN, no database work (it does not exist until T2.2).
- Not verified: listed in ADR-0007 (Linux and macOS, events, mocks and semantic types, a dev-dependency-only setup, the next tauri-specta release, string representations for 64-bit values, compile time).
- CHANGELOG: no user-visible change. Known issues: KI-10 now names the chosen generator and the task that closes it.
- Files: `docs/adr/0007-ipc-type-generation.md` (new), `docs/adr/0001-stack.md`, `docs/adr/0002-licenses.md`, `docs/ARCHITECTURE.md`, `KNOWN_ISSUES.md`, this file.

### T1.6c — Self-contained dependencies spike: TLS, credentials, SQLite — 2026-12-05
- Spike branch `spike/T1.6c-self-contained` (commits `0d4f7bd`, `5324c13`, `969221c`), pushed and not merged: `spikes/t1-6c-self-contained/` with the program, its own `Cargo.lock` and `deny.toml`, the README and the raw results. ADR branch `docs/T1.6c-adr-0006`, squash-merged through a pull request. CI not run: CI arrives in T1.7.
- Maintainer decisions in this session (question dialog, 2026-12-05):
  1. "OS roots + CA file (Recommended)": MySQL gets the operating system's roots plus the connection's CA file, and the bundled list stays off (ADR-0004 point 3 kept);
  2. "Ignore until zbus 6 (Recommended)": T2.4 uses the zbus Secret Service store, with advisory ignore entries if no zbus 6 release exists by then;
  3. "No, mark not measured (Recommended)": no Linux container test now; T1.7 and T2.4 cover Linux at run time.
- What was measured (details and numbers in ADR-0006):
  - on Windows 11: rustls-native-certs (52 roots, then 53), a root that Windows fetched on demand during platform verification, six `mysql_async` root-source cases against a `noila-test` MySQL 8.4.10 container with a test CA, reqwest with the platform verifier and the updater endpoint, Credential Manager round trip and limits, the bundled SQLite, and the DLL imports of the spike and of `noila.exe`;
  - for the four targets: dependency trees, crates with a `links` key, and `cargo deny` with a `webpki-roots` wrappers ban.
- Main findings:
  - no OpenSSL, native-tls, libdbus, libmysqlclient or aws-lc on any target; `ring` is the only provider, and `webpki-roots` comes only through `mysql_async`;
  - Windows keeps only part of its roots locally (82 of Mozilla's 112 were missing); the platform verifier fetches a missing root, rustls-native-certs cannot;
  - reqwest with `rustls-no-provider` panics without an installed provider; rustls 0.23.48 marks `ring::default_provider()` deprecated (no post-quantum key exchange);
  - a Windows credential holds at most 2,560 bytes (1,280 UTF-16 code units for a password);
  - the Linux Secret Service store pulls zbus 5, whose zvariant, zbus_names and zvariant_derive are unmaintained (RUSTSEC-2026-0370 to -0372);
  - `noila.exe` already contains SQLite 3.54.1 and imports neither `sqlite3.dll` nor `VCRUNTIME140.dll`; SQL cannot call `load_extension()`.
- The MySQL container (label `noila-test`) and its password file were removed afterwards; only test values were written to Credential Manager, and the entry was deleted. Paths, the user name and the name of a machine-local root certificate are replaced with placeholders in the committed results.
- `pnpm check` on the ADR branch: PASS for all ten steps (rustfmt, clippy, cargo test, cargo deny, prettier, eslint, typecheck, vitest, js licenses, r1 names); exit code 0. The spike crate is its own workspace: rustfmt and clippy clean there; its `cargo deny` fails by design (the wrappers ban test and the zbus advisories, both in its results). `pnpm check:int`: NOT RUN, it does not exist yet (T2.2); the MySQL case ran by hand against a `noila-test` container.
- Not verified: listed in ADR-0006 (Linux and macOS at run time, MariaDB, client certificates, an unparsable OS root, the updater plugin's own request, proxies, revocation, networks that block the root download, binary size).
- CHANGELOG: no user-visible change. Known issues: none changed; the zbus advisories become an entry if T2.4 adds ignore entries.
- Files: `docs/adr/0006-self-contained-dependencies.md` (new), `docs/adr/0001-stack.md`, `docs/adr/0002-licenses.md`, `docs/ARCHITECTURE.md`, this file.

### T1.6b — Data grid spike: Glide Data Grid vs TanStack Table + Virtual — 2026-12-04
- Spike branch `spike/T1.6b-data-grid` (commit `9e9c200`), pushed and not merged: the spike page in `apps/desktop/src/spike/` (the branch's `main.tsx` renders it instead of the app shell) and `spikes/t1-6b-data-grid/` with the README and the raw results. ADR branch `docs/T1.6b-adr-0005`, squash-merged through a pull request. CI not run: CI arrives in T1.7.
- Maintainer decision in this session: "Glide 6.0.4-alpha24 (Recommended)": Glide Data Grid, pinned at the pre-release 6.0.4-alpha24, used only through a wrapper, with the `scrollTo` workaround in our code, reviewed in T3.2 if no stable release comes (ADR-0005, ADR-0002 update).
- What was measured (details and numbers in ADR-0005), with 1,000,000 computed rows and 12 columns on React 19.3.1, in the release build in WebView2 with the app's CSP:
  - three runs of three rounds: mount time, JS heap, frame times while scrolling, random jumps, reachable rows, API scroll to a row, ARIA attributes, CSP violations;
  - process memory per grid;
  - keyboard and copy in Glide;
  - React warnings in the development build;
  - the peer check, the JS license check, production packages and chunk sizes.
- Main findings:
  - all grids scrolled at 115 to 120 fps on the 120 Hz display, with no long tasks and no CSP violations;
  - the browser caps element height at 33,554,432 px:
    - Glide still reaches row 999,999, but its `scrollTo` lands short;
    - TanStack Virtual cannot reach rows past 986,894 at 34 px per row;
  - TanStack Table's row model costs about 330 MB of heap for 1,000,000 rows. Virtual alone costs about 20 MB, and Glide about 2 MB;
  - Glide 6.0.3 does not declare React 19, and it fails the license check through `caniuse-lite` (CC-BY-4.0), a build-time dependency of Linaria. 6.0.4-alpha24 passes both, but it is a pre-release after almost two years without a stable release;
  - Glide has keyboard navigation, selection, copy and an ARIA table built in. TanStack has none of these, and Noila would write them.
- The Browser pane was tried first, but it was hidden, which slowed animation frames to 1 per second; those numbers were discarded and every result comes from WebView2.
- `pnpm check` on the spike branch (with 6.0.4-alpha24) and on the ADR branch: PASS for all ten steps (rustfmt, clippy, cargo test, cargo deny, prettier, eslint, typecheck, vitest, js licenses, r1 names); exit code 0. With 6.0.3 the js licenses step failed, which is a finding recorded in the spike results. `pnpm check:int`: NOT RUN, no database work.
- Not verified: listed in ADR-0005 (a mid-range laptop, other display scales, wheel and touchpad numbers, Linux and macOS, asynchronous windows from Rust, editing, resize and reorder, custom renderers, screen readers).
- CHANGELOG: no user-visible change. Known issues: none changed; the grid's gaps become entries if they are still open when T3.2 adds the grid.
- Files: `docs/adr/0005-data-grid.md` (new), `docs/adr/0001-stack.md`, `docs/adr/0002-licenses.md`, `docs/ARCHITECTURE.md`, this file.

### T1.6a — MySQL driver spike: `mysql_async` vs `sqlx` — 2026-12-04
- Spike branch `spike/T1.6a-mysql-driver` (commit `8e1b84e`), pushed and not merged: `spikes/t1-6a-mysql-driver/` with the program, its own `Cargo.lock` and `deny.toml`, and the output of two runs in `results/`. ADR branch `docs/T1.6a-adr-0004`, squash-merged through a pull request. CI not run: CI arrives in T1.7.
- Maintainer decisions in this session:
  1. spike order "a → b → c → d (Recommended)";
  2. "Ha, mariadb:11 ni yukla (Recommended)": the official `mariadb:11` image (11.8.10) was pulled from Docker Hub; the local `mysql:8` image (8.4.10) was used for MySQL;
  3. the driver: "mysql_async + istisno (Recommended)": `mysql_async` stays, with a `CDLA-Permissive-2.0` exception for `webpki-roots` only (ADR-0004, ADR-0002 update).
- What was measured (details and numbers in ADR-0004): values of every fixture type, column metadata, empty result sets, the binary protocol, several statements and a procedure call, an error in the middle of a batch, per-statement status, session changes, streaming 1,000,000 rows, `KILL QUERY`, dropping a running query's future, TLS without and with CA verification, `caching_sha2_password` without TLS, and `cargo deny` and `cargo tree` for each driver alone.
- Main findings:
  - both drivers stream 1,000,000 rows in about half a second without memory growth, and both cancel with `KILL QUERY` within a few milliseconds;
  - `mysql_async` gives the full column metadata but pulls in `webpki-roots`, fails verify-CA without a host-name check, hides a mid-batch error unless `drop_result()` is called, and returns shifted results after a dropped query future;
  - `sqlx` passes the policy but gives no columns for empty results, cannot tell text in a binary collation from bytes, has no warning count, forces IGNORE_SPACE, changes `time_zone` and `sql_mode` by default, and needs the `rsa` crate (three advisories) for MySQL 8 authentication without TLS.
- Test containers: `noila-test-spike-mysql8` and `noila-test-spike-mariadb11`, labeled `noila-test`, bound to 127.0.0.1 with a random root password kept outside the repository. Both were removed with their volumes after the spike; the password file was deleted. The `mariadb:11` image stays.
- `pnpm check` on the spike branch and on the ADR branch: PASS for all ten steps (rustfmt, clippy, cargo test, cargo deny, prettier, eslint, typecheck, vitest, js licenses, r1 names); exit code 0. `pnpm check:int`: NOT RUN, it does not exist until T2.2; the spike ran its own checks against the containers.
- Not verified: listed in ADR-0004 (MySQL 8.0 and MariaDB 10.11, the trust-store path with `mysql_async`, verify-identity and client certificates, Linux and macOS, binary size, speed as a benchmark).
- CHANGELOG: no user-visible change. Known issues: none changed; the driver's limitations become entries if they are still open when the driver ships.
- Files: `docs/adr/0004-mysql-driver.md` (new), `docs/adr/0001-stack.md`, `docs/adr/0002-licenses.md`, `docs/ARCHITECTURE.md`, this file.

### Checkpoint B, part 1 — GitHub repository — 2026-12-04
- Branch `docs/github-repository`, the first change merged through a pull request on GitHub (squash). Documentation only. CI not run: CI arrives in T1.7.
- The maintainer asked to put the work on GitHub now and push as it goes ("githubdagi organizatsiyani qachon ochamiz? Borini sekin sekin push qilib joylab ketaveraylik"), so the repository part of Checkpoint B moved before T1.6. The maintainer created the organization (GitHub shows `NoilaDB`, Free plan; the `gh` account `Erkinbek` is an admin) and answered "Public" for the repository's visibility.
- Told the maintainer before the push: all 15 commits carry the maintainer's personal email address as author and committer, which a public repository shows; history is not rewritten (CLAUDE.md), so it stays in those commits.
- Before the push, all history was scanned for secret-like strings (GitHub, AI provider, AWS, Slack and Google key formats, private key blocks, quoted passwords) and sensitive file names: the only matches are the made-up test values in `apps/desktop/src-tauri/src/redact.rs`.
- The agent ran `gh repo create NoilaDB/noila --public` with the README's one-line description, added `origin` and pushed `main`. GitHub's `main` is `7ea3863`, the same commit as the local `main`.
- On the maintainer's choice in a question dialog ("Vulnerability reporting" and "Secret scanning"; Dependabot alerts not chosen), the agent turned on private vulnerability reporting, secret scanning and push protection through the GitHub API, and read the settings back as enabled. `SECURITY.md` now points at a working reporting channel.
- Not done, still Checkpoint B: branch protection, the updater signing key, GitHub Secrets.
- GitHub's secret scanning reported no alerts on the pushed history.
- `pnpm check`: PASS for all ten steps (rustfmt, clippy, cargo test, cargo deny, prettier, eslint, typecheck, vitest, js licenses, r1 names); exit code 0. CHANGELOG: no user-visible change. Known issues: none changed.
- Files: `CLAUDE.md` (Constants), this file.

### T1.5 check — "Open log folder" confirmed on Windows — 2026-12-04
- Branch `docs/T1.5-open-log-folder-check`, merged into `main` locally with `git merge --squash` as one commit, `docs: record that Open log folder works on Windows`. Documentation only. CI not run: there is no remote until Checkpoint B.
- Reported by the maintainer after the T1.5 fix: "Still nothing". Cause: the app they ran was `target/release/noila.exe` built at 18:21, before the fix was committed at 18:36, so it still had the first version (`open` crate).
- Rebuilt the release binary with `pnpm tauri build` (18:44) and started it through File Explorer, as a double-click does (parent process `explorer.exe`). The agent chose "Open log folder" in the help menu; a File Explorer window on `C:/Users/…/AppData/Local/dev.noiladb.noila/logs` then appeared on the second monitor (window list; it was not yet listed two seconds after the click). The maintainer reported: "Log papka ochildi" (the log folder opened).
- Found on the way: the agent's earlier runs wrote their log and app database under the package folder of the agent's host app (`%LOCALAPPDATA%/Packages/<host app>/LocalCache/…`), because Windows redirects app-data writes of programs started from a packaged app. Corrections to earlier entries: the T1.5 fix entry says the maintainer's try "left no line in `noila.log`"; the log the agent read was the redirected one, so this showed nothing about the maintainer's try. The "location unavailable" answer from File Explorer to the sandboxed runs most likely had the same cause. Recorded in ADR-0012 and under "Other notes".
- `pnpm check`: PASS for rustfmt, clippy, cargo test, cargo deny, prettier, eslint, typecheck, vitest (11 files, 104 tests), js licenses (273 npm packages) and r1 names (105 text files); exit code 0.
- Not verified: Linux and macOS (KI-11, narrowed to them).
- Known issues: KI-11 narrowed to Linux and macOS.
- Files: `CHANGELOG.md` (the help menu line), `KNOWN_ISSUES.md`, `docs/adr/0012-logging.md`, this file.

### T1.5 fix — "Open log folder" on Windows — 2026-12-04
- Branch `fix/T1.5-open-log-folder`, merged into `main` locally with `git merge --squash` as one commit, `fix: open the log folder with explorer.exe on Windows`. CI not run: there is no remote until Checkpoint B.
- Reported by the maintainer: "Status bar'dagi belgi orqali open log folderga bosganimda hech narsa ochilmayapti" (clicking "Open log folder" in the status bar opens nothing). Their try left no line in `noila.log` (the last lines were the agent's runs), so how that app was started is not known.
- Cause, as far as found: on Windows, `open::that_detached` (the `open` crate with `shellexecute-on-windows`) calls `SHOpenFolderAndSelectItems` with the folder as its own item. It returned success but opened no window, also from a test program started outside the agent's sandbox. `explorer.exe` with the same folder, started outside the sandbox, opened it, also for a folder named `open test, 1` (space and comma).
- Fix: on Windows the command starts `%SystemRoot%/explorer.exe` with the folder in double quotes (`raw_arg`), without a trailing separator, and collects the process on a separate thread. Linux and macOS keep `open::that_detached`; `open` is now a dependency on those platforms only, without `shellexecute-on-windows`. ADR-0012 amended.
- Tests: `explorer_gets_the_folder_as_one_quoted_argument` (a path with a space and a comma) and, on Windows, `explorer_argument_has_no_trailing_separator`.
- Checked in the running app: `pnpm tauri dev` started outside the agent's sandbox (with the session's administrator rights); the help menu's "Open log folder" logged "opening the log folder …" and File Explorer opened `C:/Users/…/AppData/Local/dev.noiladb.noila/logs` with `noila.log` on the second monitor (screenshot; window list). The agent closed the window and the app afterwards.
- `pnpm check`: PASS for rustfmt, clippy, cargo test (`noila` 20 passed, `noila-storage` 29 passed), cargo deny (advisories, bans, licenses and sources ok), prettier, eslint, typecheck, vitest (11 files, 104 tests), js licenses (273 npm packages) and r1 names (105 text files); exit code 0.
- Not verified: a normally started app (KI-11 stays open for the maintainer's check); Linux and macOS; the non-Windows code path is not compiled on this machine (no Linux target installed), so CI (T1.7) is the first build of it.
- Known issues: KI-11 updated.
- Files: `Cargo.lock`, `apps/desktop/src-tauri/Cargo.toml`, `apps/desktop/src-tauri/src/logging.rs`, `CHANGELOG.md` (the experimental note), `KNOWN_ISSUES.md`, `docs/adr/0001-stack.md`, `docs/adr/0012-logging.md`, this file.

### T1.5 — Logging — 2026-12-04
- Branch `feat/T1.5-logging`, merged into `main` locally with `git merge --squash` as one commit, `feat: add the log file with redaction and the Open log folder action`. CI not run: there is no remote until Checkpoint B.
- Maintainer decisions in this session (question dialog), recorded in ADR-0012:
  1. Logging design: "tracing + log plugin (Recommended)".
  2. Place of "Open log folder": "Status bar menu (Recommended)".
- Agent decisions, also in ADR-0012: 5 MB per file with `KeepSome(4)` (five files in all), UTC time stamps, info level in release and debug level in debug builds, the app starts without a log file if it cannot be opened, the plugin's webview `log` command is not registered, the `open` crate instead of `tauri-plugin-opener` (whose zbus 5 crates are reported unmaintained by `cargo deny`), app commands declared in the app manifest so they need a permission, and the `CommandError` shape with SCREAMING_SNAKE_CASE codes.
- What was built:
  - `apps/desktop/src-tauri/src/logging.rs`: the log plugin's logger, the line formatter and the `open_log_folder` command;
  - `src/redact.rs`: seven redaction rules;
  - `src/error.rs`: `CommandError` and `chain`;
  - `main.rs`: the logger is installed first in `setup`; start-up logs the version and the app database path, and logs the reason if start-up fails (KI-9);
  - `build.rs` and `capabilities/main.json`: the `allow-open-log-folder` permission for the main window;
  - UI: `HelpMenu` in the status bar, `DropdownMenuItem` in the copied shadcn/ui menu, `src/ipc/commands.ts` (handwritten, KI-10), three strings.
- Acceptance criterion and evidence: **a test proves a secret passed through the logger is redacted.** `logging::tests::a_secret_logged_through_tracing_is_redacted_in_the_log_file` builds the logger with the app's own builder (Tauri mock runtime, a log file in a temporary folder), installs it as the global logger and logs, with the `tracing` macros, a password field, a URL password, an AI provider key and a SQL password. The file contains none of the four secrets, and each line is `<UTC time> <level> <target>: <message>` with `[REDACTED]` in place of the secret.
- Mutation check: with the formatter writing the line without redaction, the acceptance test and the rotation test both failed ("a secret reached the log file"); with the real formatter both pass.
- Further tests: rotation with a 200-byte limit keeps exactly five files, all redacted, newest lines in `noila.log`; 10 redaction unit tests (key-value pairs, quoted and wrapped values, authorization headers, URLs, SQL, private keys, JSON Web Tokens, provider keys, text that must stay unchanged, accepted over-redaction); the `CommandError` JSON shape and `chain`; Vitest: the help menu calls `open_log_folder` and shows the failure message until reopened, and `isCommandError`.
- `pnpm check`, final run: PASS for rustfmt, clippy, cargo test (`noila` 18 passed, `noila-storage` 29 passed), cargo deny (advisories, bans, licenses and sources ok), prettier, eslint, typecheck, vitest (11 files, 104 tests), js licenses (273 npm packages, 52 in production) and r1 names (105 text files); exit code 0.
- Checked in the running app on the maintainer's Windows 11 machine:
  - `pnpm tauri dev` created `%LOCALAPPDATA%/dev.noiladb.noila/logs/noila.log` with "Noila 0.0.0 starting" and "opened the app database …"; debug lines from tao followed;
  - the help menu opened with "Open log folder" (screenshot); choosing it logged "opening the log folder C:/Users/…/dev.noiladb.noila/logs" and showed no error;
  - `pnpm tauri build`: `target/release/noila.exe`, 12,944,896 bytes (11,053,568 in T1.4). It started, wrote the two start-up lines and no debug lines, and closed normally.
- Not verified or not run:
  - That File Explorer shows the folder (KI-11). No folder window appeared. The app ran from the agent's shell (a sandbox with administrator rights); File Explorer, which opened on the second monitor, answered a request from that shell with "location unavailable", although the folder exists (checked outside the sandbox) and its permissions are normal. A first version of the command ran on an async worker thread; it is now synchronous (main thread), which did not change the result here. Left for the maintainer's check above.
  - `pnpm check:int`: NOT RUN. It does not exist until T2.2. T1.5 touches no database server.
  - Rotation at the real 5 MB size; Linux and macOS, including their log paths; what the user sees when the app database cannot be opened (KI-9: logged, no message).
- Known issues: KI-9 updated (the reason is logged); KI-10 (handwritten IPC TypeScript), KI-11 ("Open log folder" not seen working) and KI-12 (redaction recognizes only usual shapes) added.
- Decisions: ADR-0012. Exact versions: ADR-0001, "Pinned versions".
- Files:
  - root: `Cargo.lock`, `.gitignore` (Tauri's generated permission files);
  - `apps/desktop/src-tauri/`: `Cargo.toml`, `build.rs`, `capabilities/main.json`, `src/main.rs`, `src/error.rs`, `src/logging.rs`, `src/redact.rs`;
  - `apps/desktop/src/`: `components/ui/dropdown-menu.tsx`, `i18n/en.ts`, `ipc/commands.ts`, `ipc/commands.test.ts`, `shell/HelpMenu.tsx`, `shell/HelpMenu.test.tsx`, `shell/StatusBar.tsx`;
  - docs: `CHANGELOG.md`, `KNOWN_ISSUES.md`, `docs/ARCHITECTURE.md`, `docs/adr/0001-stack.md`, `docs/adr/0012-logging.md`, this file.
- Changelog: two lines under `[Unreleased]`, Added; the help menu line is marked experimental.

### T1.4 — Storage crate — 2026-12-04
- Branch `feat/T1.4-storage`, merged into `main` locally with `git merge --squash` as one commit, `feat(storage): add the app database with migrations and settings`. CI not run: there is no remote until Checkpoint B.
- No maintainer decisions were needed. The agent's choices are recorded in ADR-0011: our own migration runner on `user_version`, per-version schema snapshots, `noila.sqlite3` in Tauri's app data directory, `application_id` "NOIL", the rollback journal instead of WAL, JSON values in a `STRICT` settings table, and refusal of setting keys that name a secret.
- What was built:
  - `crates/storage` (`noila-storage`): `Storage::open` and `open_in_dir`, the migration runner, migration 1 (the `settings` table), `setting`, `set_setting` and `remove_setting`, typed errors with `thiserror`;
  - the app opens the database in its `setup` hook and keeps it as managed state.
- Acceptance criterion and evidence: **migration tests from an empty file and from each prior version.** In `crates/storage/src/tests.rs`:
  - `creates_and_migrates_a_missing_file` and `migrates_an_empty_file` (a 0-byte file): the result is at `SCHEMA_VERSION` and matches the latest snapshot;
  - `migrates_from_each_prior_version_and_keeps_the_data`: for each version from 0 to `SCHEMA_VERSION - 1`, the file a build at that version wrote, with sample rows (including Cyrillic, Uzbek Latin and an emoji), is migrated; the schema matches the latest snapshot and every sample row is read back. Today that is version 0 only, because migration 1 is the first;
  - `schema_after_each_version_matches_its_snapshot`: pins the schema after every version, so an edited migration fails;
  - `runner_upgrades_a_longer_chain_from_each_prior_version`: a test-only chain of three migrations, upgraded from versions 0, 1 and 2, with data kept;
  - `a_failed_migration_leaves_the_previous_version`, `opens_the_current_version_without_changes`, and the checks that the migration list counts up from 1, has a snapshot per version and contains no transaction statements.
- Further tests: refusal without changing the file of a newer schema, another program's SQLite file, another `application_id` and a text file; the file header carries "NOIL" and the schema version; a second instance that opens the file while another is migrating it waits and succeeds; settings round trip, replace, remove, persist after reopening, wrong-type reads, key format and secret-key refusal, and the table's JSON check.
- Mutation check of the concurrency test: with the schema version read before the transaction instead of inside it, the test failed in 5 of 5 runs; with the real code it passed 10 of 10. A first version of this test, two threads opening at once, caught the same mutation in only 1 of 15 runs, so it was replaced.
- `pnpm check`, final run: PASS for rustfmt, clippy, cargo test (`noila` 4 passed, `noila-storage` 29 passed), cargo deny (advisories, bans, licenses and sources ok), prettier, eslint, typecheck, vitest (9 files, 100 tests), js licenses (273 npm packages, 52 in production) and r1 names (96 text files); exit code 0.
- Checked in the running app on the maintainer's Windows 11 machine:
  - `pnpm tauri dev` started, showed the usual window (screenshot), and created `%APPDATA%/dev.noiladb.noila/noila.sqlite3` (12,288 bytes). Its header, read with Node: "SQLite format 3", `user_version` 1, `application_id` "NOIL";
  - `pnpm tauri build`: `target/release/noila.exe`, 11,053,568 bytes (9,295,872 in T1.3; the difference is the bundled SQLite). It started, showed the window and closed normally. The database file kept the same SHA-256 (`7EDB87B5…57A3`) and modification time, so opening an up-to-date file writes nothing.
- Not verified or not run:
  - `pnpm check:int`: NOT RUN. It does not exist until T2.2. T1.4 touches only the app's own SQLite file, not a database server.
  - What the user sees when the database cannot be opened in the running app (KI-9). The refusal paths are unit-tested only.
  - Linux and macOS, including their app data paths.
- Known issues: KI-9 added (the app exits without a message if its database cannot be opened).
- Decisions: ADR-0011. Exact versions: ADR-0001, "Pinned versions".
- Files:
  - root: `Cargo.toml` (workspace member), `Cargo.lock`;
  - `crates/storage/`: `Cargo.toml`, `migrations/0001_settings.sql`, `schema/v0001.sql`, `src/lib.rs`, `src/error.rs`, `src/migrations.rs`, `src/settings.rs`, `src/tests.rs`;
  - `apps/desktop/src-tauri/`: `Cargo.toml`, `src/main.rs`;
  - docs: `CHANGELOG.md`, `KNOWN_ISSUES.md`, `docs/ARCHITECTURE.md`, `docs/adr/0001-stack.md`, `docs/adr/0011-storage.md`, this file.
- Changelog: one line under `[Unreleased]`, Added.

### T1.3 — UI shell — 2026-12-04
- Branch `feat/T1.3-ui-shell`, merged into `main` locally with `git merge --squash` as one commit, `feat: add the UI shell with themes and window state`. CI not run: there is no remote until Checkpoint B.
- Maintainer decisions in this session (question dialog), recorded in ADR-0010:
  1. shadcn/ui components are copied by hand, with a `NOTICE` entry ("Ha, NOTICE bilan").
  2. UI preferences are stored in the webview's `localStorage` ("localStorage").
  3. Resizable panels use `react-resizable-panels` ("react-resizable-panels").
  4. The Linux system theme is settled once the app is tested on Linux ("Linux sinalganda"); KI-5 stays open.
  5. A development-only exception for `graceful-fs` 4.2.12 (BlueOak-1.0.0), found by the JS license check inside `@tailwindcss/vite` ("Dev-only exception").
- What was built:
  - layout (§4.1): sidebar, tabbed workspace (empty tab strip), AI panel that can be hidden, status bar with "Not connected", the app version, the theme menu and the AI panel button. Each area has an empty state;
  - light, dark and system themes; the native title bar follows; system mode follows changes of the system setting;
  - UI preferences (theme, AI panel open, panel widths per layout) persisted in `localStorage` under `noila.ui`, version 1, with a shape check on load;
  - i18n scaffold: `i18next` and `react-i18next`, English strings in `src/i18n/en.ts`, typed keys;
  - native feel: `browserAcceleratorKeys: false` and `zoomHotkeysEnabled: false` in `tauri.conf.json`, handlers in `src/native-feel.ts`, no text selection on chrome;
  - window state: `tauri-plugin-window-state` 2.5.1;
  - one Tauri permission for the webview, `core:window:allow-set-theme` (`capabilities/main.json`).
- Acceptance criteria and evidence:
  - **Component tests for theme and layout persistence.** In `apps/desktop/src`:
    - `theme/theme.test.tsx`: the stored dark theme is applied on start; system mode follows the system scheme and its changes; an explicit choice ignores the system and removes the listener; choosing "Dark" in the theme menu updates the store, `localStorage` and `<html>`;
    - `shell/AppShell.test.tsx`: the four areas and their empty states; labeled resize handles; hiding and showing the AI panel from the status bar and from its close button, stored in `localStorage`; a closed AI panel and the stored panel widths are restored on start, separately for the layouts with and without the AI panel;
    - `shell/AppShell.saving.test.tsx`: a resized layout is stored, the requested layout preferred, under the right layout key. jsdom has no layout, so the panel group is a stand-in here; a real drag was checked in the running app (below);
    - `state/ui-store.test.ts`: writing, restoring, and rejecting stored values of the wrong shape;
    - `native-feel.test.ts`: every blocked key, the keys left alone (clipboard, undo, select all, text navigation), the context menu, Ctrl + wheel, mouse back and forward buttons, drops, and removing the handlers;
    - `App.test.tsx`: the shell renders with the theme applied.
  - **Native-feel items listed for human visual check:** the list at the end of this entry.
- `pnpm check`, final run: PASS for rustfmt, clippy, cargo test (4 passed; new: the window turns off browser shortcuts and zoom keys), cargo deny (advisories, bans, licenses and sources ok), prettier, eslint, typecheck, vitest (9 files, 100 tests passed: 62 for the UI, 38 for the scripts), js licenses (273 npm packages, 52 in production, 5 development-only exceptions used) and r1 names (88 text files); exit code 0.
- Checked in the running app on the maintainer's Windows 11 machine, with screenshots and mouse and keyboard input by the agent:
  - `pnpm tauri dev`: the styled layout in the light theme; "Dark" from the theme menu turns content and title bar dark; "System" turns them light again (Windows is set to light);
  - dragging the sidebar handle widens the sidebar; hiding the AI panel shows the layout without it, and showing it again brings back the dragged width;
  - right-click on the workspace shows no menu; with the theme menu open, F5, Ctrl+R and Ctrl+Shift+R leave it open (no reload); Ctrl+= twice and Ctrl + wheel up do not zoom;
  - after closing the window and starting `pnpm tauri dev` again: the window is at its moved position, dark theme, the dragged sidebar width and the open AI panel are restored. `.window-state.json` held the saved size and position;
  - `pnpm tauri build` (release, no installer): `target/release/noila.exe`, 9,295,872 bytes, starts and renders the styled layout under the CSP. Frontend bundle: 483 KB JavaScript, 21 KB CSS.
  - Running the app created its normal data on this machine: `%APPDATA%/dev.noiladb.noila/.window-state.json` and the WebView2 profile in `%LOCALAPPDATA%/dev.noiladb.noila/EBWebView`. The agent left the dev build's theme on "System".
- Not verified or not run:
  - `pnpm check:int`: NOT RUN. It does not exist until T2.2, and T1.3 touches no database.
  - The theme menu and the native-feel rules in the release build: the agent's request to control the release window timed out without an answer.
  - Alt + Left and Right, mouse back and forward buttons, touchpad pinch zoom, dropping a file, and Shift + right-click "Inspect" in dev builds, in the running app (unit tests only; KI-8).
  - Whether the dev server runs under the CSP: Vite's injected styles render in dev, so the policy is likely not applied there. Only the release build shows the CSP-protected app.
  - Linux and macOS; the §11.5 budgets (measured in T3.7).
- Visual check for the maintainer (native-feel items, T1.3 acceptance criterion). Run `pnpm tauri dev`, and for the last item also `pnpm tauri build` and `target/release/noila.exe`:
  1. Right-click on the sidebar, workspace and status bar: no browser menu appears.
  2. F5, Ctrl+R, Ctrl+Shift+R: the page does not reload. (Open the theme menu first: it stays open.)
  3. Alt + Left, Alt + Right, and the mouse's back and forward buttons: nothing happens.
  4. Ctrl+=, Ctrl+-, Ctrl+0, Ctrl + mouse wheel and touchpad pinch: the content does not zoom.
  5. Ctrl+P, Ctrl+F, Ctrl+U, F12: no print dialog, find bar, source view or developer tools.
  6. Drag a file from File Explorer onto the window: the app stays as it is.
  7. Drag across labels and buttons: no text gets selected. The version in the status bar can be selected.
  8. Theme menu (status bar, sun, moon or monitor icon): Light, Dark and System work, and the title bar follows. In System, change Windows between light and dark (Settings, Personalization, Colors): the app follows.
  9. Drag both panel handles, hide or show the AI panel, move, resize and maximize the window, then close and reopen the app: everything comes back as it was.
  10. Dev build only: Shift + right-click opens a menu with "Inspect".
  11. Release build: items 1, 2, 4 and 8 behave the same.
- Known issues: KI-1 and KI-5 updated; KI-8 added (native-feel rules not all checked in the running app).
- Decisions: ADR-0010. Exact versions: ADR-0001, "Pinned versions". ADR-0002 has an "Update in T1.3" section (shadcn/ui license read).
- Files:
  - root: `Cargo.lock`, `pnpm-lock.yaml`, `NOTICE`, `scripts/js-license-policy.json`;
  - `apps/desktop/`: `package.json`, `tsconfig.node.json`, `vite.config.ts`;
  - `apps/desktop/src/`: `main.tsx`, `App.tsx`, `App.test.tsx`, `index.css`, `vite-env.d.ts`, `native-feel.ts`, `native-feel.test.ts`, `test-setup.ts`, `test/stubs.ts`, `lib/utils.ts`, `components/ui/` (`button.tsx`, `dropdown-menu.tsx`, `resizable.tsx`), `i18n/` (`index.ts`, `en.ts`, `i18next.d.ts`), `state/` (`ui-store.ts`, `ui-store.test.ts`), `theme/` (`theme.ts`, `theme.test.tsx`), `shell/` (`AppShell.tsx`, `AppShell.test.tsx`, `AppShell.saving.test.tsx`, `Sidebar.tsx`, `Workspace.tsx`, `AiPanel.tsx`, `StatusBar.tsx`, `ThemeMenu.tsx`, `EmptyState.tsx`);
  - `apps/desktop/src-tauri/`: `Cargo.toml`, `tauri.conf.json`, `src/main.rs`, `capabilities/main.json`;
  - docs: `CHANGELOG.md`, `CONTRIBUTING.md`, `KNOWN_ISSUES.md`, `docs/ARCHITECTURE.md`, `docs/adr/0001-stack.md`, `docs/adr/0002-licenses.md`, `docs/adr/0010-ui-shell.md`, this file.
- Changelog: four lines under `[Unreleased]`, Added.

### T1.2 — Tooling — 2026-12-04
- Branch `feat/T1.2-tooling`, merged into `main` locally with `git merge --squash` as one commit, `build: add lint, format, test and license checks`. CI not run: there is no remote until Checkpoint B.
- Maintainer decisions in this session (question dialog), recorded in ADR-0009:
  1. TypeScript 6.0.3 for the whole workspace, because `typescript-eslint` 8.74.0 supports only TypeScript below 6.1.0 ("TS 6.0.3 ga o'tish").
  2. The agent installs cargo-deny with `cargo install` ("cargo install").
  3. Our own JS license checker on `pnpm licenses list` ("O'z skriptimiz").
  4. The R1 name check becomes part of `pnpm check`, with the names stored as digests only ("Ha, qo'sh").
  5. Tauri's `dbus` feature is turned off, so the `libdbus-sys` ban stays strict ("dbus feature'ni o'chir").
  6. An exception for `target-lexicon` (`Apache-2.0 WITH LLVM-exception`, Linux build time only) ("Faqat shu crate'ga ruxsat").
  7. Development-only exceptions for `minimatch`, `@isaacs/nonrecursive-glob-match`, `lru-cache` (BlueOak-1.0.0) and `caniuse-lite` (CC-BY-4.0) ("Dev-only exception").
- Setup, run in this session: `cargo install cargo-deny --locked --version 0.22.3` (approved); `cargo deny --version`: cargo-deny 0.22.3.
- First run of `cargo deny check`, before the decisions above: advisories ok, sources ok, bans FAILED (`libdbus-sys` through `tao` and Tauri's default `dbus` feature), licenses FAILED (`target-lexicon`). After the decisions, all four pass. Turning `dbus` off removed `dbus` and `libdbus-sys` from `Cargo.lock`.
- Acceptance criteria and evidence:
  - **Everything is wired into `pnpm check`.** Final run: PASS for rustfmt, clippy, cargo test (3 passed), cargo deny (advisories, bans, licenses and sources ok), prettier, eslint, typecheck, vitest (4 files, 39 tests passed), js licenses (215 npm packages, 4 in production, the 4 development-only exceptions used) and r1 names (61 text files); exit code 0.
  - **A deliberately added disallowed license fails the check.** Temporary probes:
    - a workspace crate `license-probe` with `GPL-3.0-only`;
    - a local crate named `openssl-sys`, both as dependencies of the app;
    - a local npm package `license-probe` with `GPL-3.0-only` as a production dependency of `@noila/desktop`.

    `pnpm check` then failed with exit code 1:
    - `cargo deny`: `error[rejected]` for `license-probe` (GPL-3.0-only) and `error[banned]` for `openssl-sys`;
    - js licenses: `license-probe@file:probe/license-probe: license "GPL-3.0-only" is not allowed`;
    - all other steps passed.

    The probes were removed with `git checkout` of the committed files, plus `pnpm install` and `pnpm prune`; `git status` was clean afterwards.
- Further checks:
  - ESLint fails (exit 1, 5 errors) on probe files containing:
    - an `any`;
    - an `eslint-disable` comment without a description, which was also unused;
    - a floating promise;
    - an unused variable in a `.mjs` script.
  - The R1 check fails on a probe file containing one of the names, in different case, and reports the file and line. Both probe files were removed.
  - Stricter advisories: with `unmaintained = "all"`, `cargo deny check advisories` reports nothing, so `deny.toml` now uses `"all"` (ADR-0009).
  - `scripts/check-js-licenses.mjs` run directly with `node`, without pnpm, prints a one-line FAIL message telling the user to run it through `pnpm check`, and exits with 1.
- Not verified or not run:
  - `pnpm check:int`: NOT RUN. It does not exist until T2.2, and T1.2 touches no database.
  - The checks on Linux and macOS (T1.7 for Linux).
  - The licenses of npm packages installed only on other operating systems (KI-6).
- Known issues: KI-3 is closed by this task (all §11.3 steps are in `pnpm check`). Added: KI-5 (Linux color scheme), KI-6 (macOS-only npm packages), KI-7 (TypeScript held at 6.0.x).
- Decisions: ADR-0009. Exact versions: ADR-0001, "Pinned versions". ADR-0002 points to ADR-0009.
- Files:
  - root: `package.json`, `pnpm-lock.yaml`, `Cargo.toml`, `Cargo.lock`, `deny.toml`, `clippy.toml`, `rustfmt.toml`, `tsconfig.base.json`, `eslint.config.mjs`, `.prettierrc.json`, `.prettierignore`, `vitest.config.mjs`;
  - `scripts/`: `check.mjs`, `check-js-licenses.mjs`, `check-names.mjs`, `js-license-policy.json`, and in `lib/`: `pnpm.mjs`, `spdx.mjs`, `license-policy.mjs`, `restricted-names.mjs`, plus a test file for each of the last three;
  - `apps/desktop/`: `package.json`, `tsconfig.json`, `tsconfig.node.json`, `vite.config.ts`, `src/test-setup.ts`, `src/App.test.tsx`, `src-tauri/Cargo.toml`, `src-tauri/src/main.rs`;
  - docs: `CLAUDE.md`, `CONTRIBUTING.md`, `KNOWN_ISSUES.md`, `docs/ARCHITECTURE.md`, `docs/adr/0001-stack.md`, `docs/adr/0002-licenses.md`, `docs/adr/0009-tooling.md`, this file.
- Changelog: no user-visible change (`Changelog: skip`).

### T1.1 — Workspace skeleton — 2026-12-04
- Branch `feat/T1.1-workspace-skeleton`, merged into `main` locally with `git merge --squash` as one commit, `feat(desktop): add workspace skeleton with Tauri window`. CI not run: there is no remote until Checkpoint B.
- Setup, run in this session:
  - `node --version`: v26.14.0 (installed by the maintainer).
  - `npm install --global pnpm@12`, approved at Checkpoint A; `pnpm --version`: 12.26.0. npm skipped pnpm's own install scripts (its new allow-scripts rule); pnpm works without them.
  - `rustup toolchain install 1.100.1 --profile minimal --component rustfmt,clippy`, approved by the maintainer in this session (question dialog: "1.100.1 o'rnat").
- Acceptance criteria and evidence:
  - **`pnpm tauri dev` opens the window.** Run in the background: Vite became ready on port 1420, Cargo ran `target/debug/noila.exe`, and the process `noila` reported the main window title "Noila". A capture of the window showed the title bar with the new icon and the page heading "Noila". The dev processes were stopped afterwards, and port 1420 was free again.
  - **`pnpm check` passes.** Final run: PASS rustfmt, PASS clippy (`-D warnings`), PASS cargo test (3 passed: `identifier_is_the_permanent_app_identifier`, `product_name_is_noila`, `single_main_window_is_titled_noila`), PASS typecheck; exit code 0. The first run failed on a borrow error in a test: clippy and cargo test reported FAIL and the script exited with 1, which also showed that failures are reported.
  - **Commands recorded in `CLAUDE.md`** under "Commands", with the toolchain versions.
- Further checks:
  - The type check fails on a deliberate type error (a temporary probe file, `TS2322`, exit 1); the probe file was removed.
  - `pnpm tauri build`: Vite built 219.13 kB of JavaScript, and Cargo built `target/release/noila.exe` (9,004,544 bytes) in 59.8 s; no installer, by design (ADR-0008). The release binary opened the window titled "Noila" and rendered the page under the strict CSP.
  - Licenses of the direct dependencies that the ADR-0002 survey did not list, from the crates.io API and `npm view`: `tauri-build` 2.8.0 Apache-2.0 OR MIT; `@vitejs/plugin-react` 6.3.1 MIT; `@types/react` 19.3.3 MIT; `@types/react-dom` 19.3.0 MIT. Transitive licenses are checked from T1.2 (KI-3).
  - R1 name check over all tracked files, run last before the commit: the names occur only in `README.md` and `docs/MASTER.md`. Secret scan over the staged files: no matches.
- Not verified or not run:
  - `pnpm check:int`: NOT RUN. It does not exist until T2.2, and T1.1 touches no database.
  - That the webview enforces the CSP: two probes through the WebView2 DevTools port failed because the port did not open (KI-4).
  - Linux and macOS builds (KI-2).
- Decisions: ADR-0008 (workspace skeleton conventions). Exact versions: ADR-0001, "Pinned versions".
- Files:
  - root: `package.json`, `pnpm-workspace.yaml`, `pnpm-lock.yaml`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `scripts/check.mjs`;
  - `apps/desktop/`: `package.json`, `index.html`, `tsconfig.json`, `tsconfig.node.json`, `vite.config.ts`, `src/main.tsx`, `src/App.tsx`, `icon/app-icon.svg`;
  - `apps/desktop/src-tauri/`: `Cargo.toml`, `build.rs`, `tauri.conf.json`, `src/main.rs`, `icons/` (6 files);
  - docs: `CLAUDE.md`, `CONTRIBUTING.md`, `CHANGELOG.md`, `KNOWN_ISSUES.md` (KI-1 and KI-2 updated, KI-3 and KI-4 added), `docs/ARCHITECTURE.md`, `docs/adr/0001-stack.md`, `docs/adr/0008-workspace-skeleton.md`, this file.

### Checkpoint A — Phase 0 review — 2026-12-04
- Result as reported by the maintainer (answers given in this session through the question dialog):
  1. Approved starting application code (Phase 1).
  2. Accepted ADR-0001, ADR-0002 and ADR-0003, with the answers below.
  3. Node.js: v26 "Lithium". The maintainer installs it before T1.1.
  4. pnpm: the agent installs it with `npm install --global pnpm@12` at the start of T1.1.
  5. `elkjs`: the decision is deferred to T10.2.
  6. Root certificates come from the OS trust store. Ask if a needed crate cannot avoid `webpki-roots`. CDLA-Permissive-2.0 stays outside the allowlist.
  7. The WebView2 bootstrapper and the static Microsoft C runtime are accepted as platform components required by the spec. Their terms are reviewed in T1.8.
  8. WebKitGTK in the AppImage: no decision yet (T1.8).
  9. Contributor Covenant 2.1 is kept.
  10. No contributor license agreement.
  11. `CODE_SIGNING_POLICY.md` is written in T1.10.
  12. A one-time rewrite of the unpushed local history is authorized, only to remove the R1 slip.
- Actions taken after the answers:
  - ADR-0001 to ADR-0003 are set to "accepted", with the decisions recorded in them. The ADR index in `docs/ARCHITECTURE.md` is updated.
  - History cleanup:
    - Command: `git filter-branch --tree-filter` over `44575fa..main`. It ran a script that replaces that single line in `docs/PROGRESS.md` and changes nothing else.
    - The backup ref `refs/original/refs/heads/main` was deleted, so the old history cannot be pushed by mistake.
    - Commit mapping (old → new): 6ffe173 → e224052, a0f440f → 4cb73c3, 7ee556c → e614900, 5aca46b → 21d38dd. The first three commits are unchanged.
- Evidence (run on 2026-12-04 in this session):
  - The HEAD tree is identical before and after the rewrite (`89740b9`).
  - Author, email, date, subject and full message are unchanged for all 7 commits.
  - Per-commit `git diff` between old and new commits: only e224052 and 4cb73c3 differ, by one line each (the R1 line). The other five are identical.
  - `git grep` for the two R1 names over every commit on `main`, excluding `README.md` and `docs/MASTER.md` → no matches. Count in all commit messages → 0.
  - `git for-each-ref refs/original` → empty.
- Not tested: nothing. This step changed no executable code. The git reflog still holds the old commits locally; the reflog is never pushed.
- Commits: the commit that adds this entry.

### T0.4 — Architecture docs — 2026-12-04
- Result:
  - `docs/ARCHITECTURE.md`: overview and trust boundaries, components and dependency rules, data flows (connect, query streaming, grid edits, AI tool calls, update check), the IPC contract, storage, secrets, logs and network, a threat model summary, platform notes and an ADR index.
  - `docs/adr/0000-template.md`: §14.3, verbatim.
  - ADR-0001 (stack), ADR-0002 (licenses) and ADR-0003 (updater and release), each with status "proposed", to be accepted at Checkpoint A.
- Findings that need the maintainer, all listed under Checkpoint A above:
  - `elkjs`, named in §5, is `EPL-2.0 OR GPL-3.0-or-later`, outside R2.
  - `webpki-roots`, a common rustls root store, is `CDLA-Permissive-2.0`, outside R2.
  - The WebView2 bootstrapper, the static C runtime and WebKitGTK are outside the R2 list.
  - The Node.js line: v24 has been in maintenance since 2026-10-20.
  - Input for spike T1.6d: the Tauri 2 line of `specta` and `tauri-specta` is still at release candidates.
- Evidence (all run on 2026-12-04 in this session):
  - Declared licenses and latest versions:
    - 36 Rust crates from the crates.io API, through a Node script with a generic User-Agent, at one request per second;
    - 25 npm packages through `npm view <pkg> version license`;
    - all results are tabled in ADR-0002.
  - Node.js schedule: `nodejs/Release` `schedule.json` → v24 maintenance from 2026-10-20 and end of life 2028-04-30; v26 LTS from 2026-10-28, maintenance from 2027-10-20, end of life 2029-04-30.
  - crates.io → `specta` max stable 1.0.5 and newest 2.0.0-rc.28; `tauri-specta` max stable 1.0.2 and newest 2.0.0-rc.29.
  - Scripted consistency check (`python -I check_t04.py`, kept in the session scratchpad, not committed): 34 checks, all pass. They cover:
    - the ADR template against §14.3;
    - all 11 §6 code paths named in ARCHITECTURE.md;
    - all 23 §5 rows copied verbatim into ADR-0001. The first run failed on 5 paraphrased rows; they were fixed to the exact spec text;
    - the R2 allowlist against `deny.toml` and ADR-0002, and the bans against `deny.toml`;
    - the updater endpoint and secret names against `CLAUDE.md` and §9. The first run failed because ADR-0003 lacked `embedBootstrapper`; this was fixed;
    - the spike-to-ADR mapping (T1.6a to T1.6d → ADR-0004 to ADR-0007);
    - eight spec defaults quoted in ARCHITECTURE.md;
    - none of the R1-restricted trademark names in the new docs.
  - Markdown relative-link check over the four new documents → all links resolve.
  - Independent review: a separate agent was given only MASTER.md and the five documents, without the author's conclusions. It confirmed:
    - the template matches §14.3;
    - all 23 §5 rows are present;
    - the R2 list and `deny.toml` match;
    - the ADR index and the endpoint are consistent;
    - all threat-model task IDs are correct;
    - there are no R1, §8.8 or R6 violations.

    It reported 11 findings, all accepted and fixed:
    - **Contradictions:**
      - `release:prepare` belongs to T1.10, not T1.8;
      - the project license comes from §1, not R2;
      - a pre-release dependency needs the maintainer's approval (§0), not just a justification;
      - "chunks of 1,000 rows" lost §7.3's "default" and "configurable".
    - **Omissions:**
      - R8's "Only the user changes the mode, in the UI";
      - §9.2's "old installers stay available";
      - `CODE_SIGNING_POLICY.md` was described as existing; it is now marked proposed for T1.10.
    - **Overreach:**
      - the AppImage check was assigned to spike T1.6c, whose scope does not cover it; it moved to T1.8;
      - the dependency rules were stated as decided; they are now split into spec rules and proposals for T2.1 and T5.1;
      - the trust table claimed the update manifest is signed; only the artifacts are, so the manifest is now treated as untrusted.
    - **Internal inconsistency:** the license survey lacked `tauri-driver` and `tauri-action`. They were looked up and added (both allowed), and the claim in ADR-0001 was narrowed.
    - **Lower priority:** "no CLA" is not decided by the spec; it is now Checkpoint A question 10.
  - The scripted check was re-run after the fixes → all checks pass.
  - The repository-wide R1 name check then found that the T0.3 evidence line in this file, committed in the original commit 6ffe173, spelled out the two restricted names, and so did a line of this entry. Both were rewritten. Postmortem: `docs/postmortems/2026-12-04-r1-names-in-progress-log.md`. The history was cleaned at Checkpoint A; see that entry.
- Not tested / needs human visual check:
  - Nothing executable exists.
  - The license data is registry metadata, not license files. Transitive dependencies are not surveyed until T1.2.
  - The rendering of the documents on GitHub was not looked at.
- Commits: 4cb73c3 (architecture document and ADRs), e614900 (this entry, the Checkpoint A list and the R1 fix) and 21d38dd (the commit list). These are the hashes after the Checkpoint A history cleanup; before it they were a0f440f, 7ee556c and 5aca46b.

### T0.3 — Repository — 2026-12-04
- Result:
  - Git repository initialized on `main`. Phase 0 commits go directly to `main` (MASTER.md §10.1).
  - The specification was moved from the root to `docs/MASTER.md`, byte-for-byte unchanged.
  - `CLAUDE.md` (§14.1) and this file (§14.2) were already present from T0.1 and T0.2.
  - Every root file from §6 was created with real content:
    - `README.md`: status "pre-alpha", the exact R1 trademark notice, an AI disclosure section and the roadmap;
    - `LICENSE`, `NOTICE`, `CHANGELOG.md`, `KNOWN_ISSUES.md`, `AI_USAGE.md`, `CONTRIBUTING.md`;
    - `CODE_OF_CONDUCT.md`, `SECURITY.md` (GitHub private vulnerability reporting), `AGENTS.md`;
    - `deny.toml`, `.gitignore`, `.gitattributes`, `.editorconfig`.
- Maintainer decisions taken in this task:
  - The code of conduct contact is erkin.pardayev@gmail.com.
  - Commits use the maintainer's global git identity (name and email), which becomes public once pushed. The GitHub noreply address was offered and declined.
- Small decisions taken by the agent. They are recorded here because the ADR template only arrives in T0.4; they will be written into ADRs in T0.4.
  - **Code of conduct: Contributor Covenant 2.1, not 3.0.** 2.1 is the most widely used version. Version 3.0's own text states the CC BY-SA 4.0 license. The license of the 2.1 text could not be confirmed from a primary source in this session (its text, its repository's README and its FAQ do not state one), so `NOTICE` gives only the source and the kept attribution. Source: the official repository (EthicalSource/contributor_covenant, `content/version/2/1/code_of_conduct.md`), with the website front matter removed and the contact filled in.
  - **`LICENSE`** is GitHub's Apache-2.0 license text, verbatim (`gh api licenses/apache-2.0`, 11,358 bytes). The bracketed fields in its appendix are part of the official text: they show how to apply the license to a file. They are not project placeholders. The project copyright line is in `NOTICE`.
  - **`deny.toml`**:
    - It is written against the cargo-deny 0.22 configuration reference. The latest release is 0.22.3 (2026-12-03), according to its changelog.
    - `unmaintained = "workspace"` (cargo-deny's default), so a check does not fail on unmaintained crates deep inside third-party dependency trees; to be revisited in T1.2.
    - Banned crates: `openssl`, `openssl-sys`, `openssl-src`, `native-tls` (§5, R5); `mysqlclient-sys` (R2); `libdbus-sys` (§5 pure-Rust keyring backend; spike T1.6c confirms it).
- Evidence (all run on 2026-12-04 in this session):
  - `sha256sum` before and after the move → 764a3ab0…fac72 both times, so the content is identical.
  - File check of the 15 root files in §6 plus `docs/MASTER.md` and `docs/PROGRESS.md` → all present and non-empty.
  - Placeholder scan (`grep` for TODO, TBD, FIXME, XXX, `[INSERT`, "placeholder", "(filled in", `<…>`), excluding MASTER.md. Matches:
    - `CLAUDE.md` "T<id>": spec text;
    - `CLAUDE.md` "Commands: (filled in T1.1)": the spec requires the commands to be filled in T1.1, when they exist;
    - a `<owner>` in this file, since rewritten.
  - Values awaiting Checkpoint B: the `github.com/noiladb/noila` URLs in `CLAUDE.md`, `CHANGELOG.md` and `SECURITY.md`. The organization and repository do not exist yet.
  - R1 trademark-name check (a case-insensitive `grep -rl` for the two names R1 restricts) → only `README.md` and `docs/MASTER.md`. Correction made in T0.4: when this line was first written, it spelled out the names and so put them in a third file (original commit 6ffe173). After the history cleanup authorized at Checkpoint A, that commit is e224052 and no longer contains them. See `docs/postmortems/2026-12-04-r1-names-in-progress-log.md`.
  - The trademark sentence extracted from MASTER.md R1 (270 characters) is found exactly once in `README.md` (`grep -cF` → 1).
  - `diff` of the MASTER.md §14.1 block against `CLAUDE.md` → only the 18 Constants lines added.
  - `AGENTS.md` is one line. `.gitattributes` contains `* text=auto eol=lf`.
  - `python -I` with `tomllib` → `deny.toml` parses, and every section and key is in the cargo-deny 0.22 documentation.
  - Markdown relative-link check over the root Markdown files → all links resolve.
  - `git ls-files --eol` → every file is LF in the index and in the working tree.
  - Secret scan: `git grep` over HEAD for token, key and private-key patterns → no matches (exit 1). A first attempt failed because of wrong option order and proved nothing; it was re-run correctly.
  - `git log --format=%(trailers)` → each commit has `Task:`, `Changelog: skip` and `Co-Authored-By:` trailers.
  - `pnpm check`: not applicable in Phase 0, because the workspace is created in T1.1.
- Not tested / needs human visual check:
  - `deny.toml` has not been run through cargo-deny. The tool is not installed, and there is no Cargo workspace until T1.1. T1.2 runs it and proves it fails on a disallowed license.
  - The rendering of the Markdown files on GitHub has not been looked at.
  - Links to `github.com/noiladb/noila` return 404 until Checkpoint B.
  - CI not run: there is no remote and no CI yet.
- Commits: 00da022 (specification), 1591370 (T0.1 and T0.2 records), 44575fa (repository files), and e224052, which adds this entry. Its original hash was 6ffe173, before the Checkpoint A history cleanup.

### T0.2 — Constants — 2026-12-04
- Result: the maintainer answered every "ask" value in MASTER.md §1 and the two extra questions. All answers are recorded in `CLAUDE.md` under Constants:
  - GITHUB_OWNER: `noiladb`, a new GitHub organization that the maintainer creates at Checkpoint B.
  - REPO_NAME: `noila`.
  - APP_IDENTIFIER: `dev.noiladb.noila`.
  - Copyright holder: Erkin Pardayev.
  - Security contact: GitHub private vulnerability reporting only, with no email.
  - GitHub remote: none yet.
  - Docker: available (Docker Desktop).
  - Derived values recorded alongside: repository URL `https://github.com/noiladb/noila` and updater endpoint `https://github.com/noiladb/noila/releases/latest/download/latest.json`.
- Decision context (given to the maintainer before answering):
  - The owner appears in the updater URL of every installed copy, so it must be final before v0.1.0.
  - Whether pushes go directly to `main` or through pull requests depends on branch protection (Checkpoint B), not on organization versus personal account. From Phase 1, all changes reach `main` through pull requests.
  - Community sources (no official GitHub documentation) suggest that stars on an organization-owned repository probably do not count toward the personal "Starstruck" achievement. This is unverified.
- Evidence:
  - `gh api users/noiladb` → HTTP 404, so the name is free.
  - `gh api repos/…/noila` for the signed-in personal account and for its one organization → HTTP 404 for both, so no remote exists yet.
  - The maintainer's answers were given in this session through the question dialog. REPO_NAME, APP_IDENTIFIER and "no remote yet" were accepted as recommended ("as advised").
  - `diff` between the MASTER.md §14.1 template block and `CLAUDE.md` → the only difference is the Constants section. Exit 1 here means "files differ", as expected.
  - `dev.noiladb.noila` does not end in `.app`, as §1 requires.
- Not tested / needs human visual check: nothing executable. The constants take effect from T0.3 onward.
- Commits: none. The git repository is created in T0.3; `CLAUDE.md` and this file go into its first commit.

### T0.1 — Environment check — 2026-12-04
- Result: every required tool is present except pnpm. The machine is Windows 11 Pro 10.0.26300, 64-bit.

  | Tool | Spec requirement | Found | Status |
  |---|---|---|---|
  | git | required | 2.51.2.windows.1 | OK |
  | rustc | stable | 1.100.0 (0ef1bc386 2026-11-09), toolchain `stable-x86_64-pc-windows-msvc` (active, default), host `x86_64-pc-windows-msvc`, LLVM 23.1.5 | OK; 1.100.1 available |
  | cargo | stable | 1.100.0 (3acc79c0c 2026-11-05) | OK |
  | rustup | — | 1.29.3 | OK, up to date |
  | MSVC C++ build tools | required on Windows | Visual Studio Build Tools 2026 (18.4.11620.152) and Visual Studio Community 2026 (18.10.12210.168), both with component `VC.Tools.x86.x64`; MSVC toolset 14.51.36231. Build Tools 2022 is also installed. | OK |
  | Windows SDK | required by Tauri on Windows | 10.0.26100 (registry and the `Windows11SDK.26100` VS component) | OK |
  | WebView2 Runtime | required by Tauri on Windows | 158.0.4370.45 | OK |
  | Node | LTS | v24.14.1, `process.release.lts` = "Krypton" | OK (LTS line); newer patch v24.23.0; newest LTS line v26.14.0 "Lithium" |
  | pnpm | required | not found (checked in Git Bash and PowerShell) | **MISSING** |
  | corepack | — | 0.34.6 (bundled with Node 24) | available |
  | npm | — | 11.11.0; its global install directory is on the user PATH | available |
  | Docker | required for development and CI | client 29.9.3, server 29.9.3 (linux/amd64), context `desktop-linux`, daemon reachable | OK |
  | gh | required | 2.93.0 (2026-05-27), authenticated (account not recorded here) | OK |

  Other observations, relevant to T0.3:
  - Global git `core.autocrlf=true`. The repository's `.gitattributes` (`* text=auto eol=lf`, created in T0.3) will govern line endings of repository files.
  - Global git `init.defaultBranch` is not set, so T0.3 will use `git init -b main`.
  - Global git `user.name` and `user.email` are set (values not recorded here).

  Missing tools, with install commands (nothing installed; awaiting the maintainer's choice):
  - pnpm, needed from T1.1. Pick one:
    - `npm install --global pnpm@12`: user-level install into npm's global directory, which is already on PATH; no admin rights needed. The current `latest` dist-tag is 12.26.0.
    - `corepack enable pnpm`: run in an elevated PowerShell, because it writes shims next to Node in Program Files. Corepack is bundled with Node 24, but not with Node 25 and later.
    - `winget install --exact --id pnpm.pnpm`: standalone pnpm, independent of Node.
    - Whichever method is used, T1.1 pins the exact pnpm version for the repository through the `packageManager` field in `package.json`.

  Tools needed in later tasks (not required by T0.1; to be asked about at that task): `cargo-deny` (T1.2), a JS license checker as a dev dependency (T1.2), `tauri-driver` and Microsoft Edge WebDriver for the WebDriver smoke tests.
- Evidence (all run on 2026-12-04 in this session):
  - `git --version`, `rustc --version`, `rustc -vV`, `cargo --version`, `rustup --version`, `rustup show`, `rustup toolchain list` → versions above.
  - `rustup check` → "update available: 1.100.0 → 1.100.1"; rustup up to date (the command exits 1 when an update is available).
  - `node --version`, `node -p process.release.lts` → v24.14.1, "Krypton". `https://nodejs.org/dist/index.json` → newest LTS releases v26.14.0 (Lithium) and v24.23.0 (Krypton), both dated 2026-11-30.
  - `pnpm --version` → "command not found" (Git Bash); `Get-Command pnpm` → not found (PowerShell). `npm view pnpm dist-tags.latest` → 12.26.0.
  - `corepack --version` → 0.34.6; `npm --version` → 11.11.0; `npm config get prefix` plus a PATH check → the global directory is on PATH.
  - `docker --version`; `docker version --format …` → client 29.9.3, server 29.9.3 linux/amd64; `docker context show` → desktop-linux.
  - `gh --version` → 2.93.0; `gh auth status` → exit 0 (authenticated).
  - `vswhere -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64` → VS Community 2026 and VS Build Tools 2026; MSVC toolset directory 14.51.36231. `vswhere -requires Microsoft.VisualStudio.Component.Windows11SDK.26100` → both installs.
  - Registry `HKLM\…\Microsoft SDKs\Windows\v10.0` ProductVersion → 10.0.26100. Registry `EdgeUpdate\Clients\{F3017226-…}` pv → WebView2 158.0.4370.45.
  - `git config --get core.autocrlf` → true; `git config --global --get init.defaultBranch` → (unset).
- Not tested / needs human visual check: no compiler was actually exercised (no build has been run, because there is no code before Checkpoint A). The working MSVC linker and Windows SDK are inferred from the vswhere and registry results; the first `pnpm tauri dev` in T1.1 proves them. Docker was checked only for daemon reachability; no container was started.
- Commits: none. The git repository does not exist yet: it is created in T0.3, and this file goes into the first commit there. Phase 0 commits directly to `main` (MASTER.md §10.1).
