# ADR-0011: App database and migrations
- Status: accepted
- Date: 2026-12-04

## Context

T1.4 creates `crates/storage` (MASTER.md §6): the app's SQLite database in the OS app-data directory, a migration runner and a settings table (§7.7). §5 fixes `rusqlite` with the `bundled` feature. §7.7 asks for forward-only migrations, tested from every earlier schema version, and R6 keeps secrets out of this database.

The choices below are small and reversible, so the agent made them (CLAUDE.md). None needed a maintainer decision.

## Options considered

**Migration runner**
- **Our own runner on SQLite's `user_version`** (chosen). About 50 lines in `crates/storage/src/migrations.rs`, no dependency. Migration `n` takes the schema from version `n - 1` to `n`. Each migration runs in its own `BEGIN IMMEDIATE` transaction, together with the update of `user_version`, so a failed migration leaves the file at the previous version. The version is read inside that transaction, so a second app instance that opens a new file at the same moment waits for the lock and then sees the new version instead of applying the migration twice.
- **`rusqlite_migration`** or **`refinery`**: rejected. Each adds a dependency for little code, and the refusal of newer and foreign files below would still be ours.

**How "every earlier schema version" is tested**
- **Per-version schema snapshots plus a rebuilt file for each version** (chosen):
  - `crates/storage/schema/vNNNN.sql` holds the schema after each version. A test migrates a new file to each version and compares it with the snapshot, so a later edit of a committed migration fails the tests.
  - For each earlier version `v`, a test builds the file that a build at `v` wrote (migrations 1 to `v`, each followed by sample rows for that version), opens it with the current code, and checks the schema against the latest snapshot and the sample rows against their values.
  - Version 0 is a new, empty file. With one migration so far, "each earlier version" is version 0 only, so the runner is also tested on a three-step, test-only migration chain from each of its versions.
- **Committed database files of each version**: rejected for now. Binary fixtures are hard to review, and until the first release no build has written a real file. Fixtures from released versions can be added at the first release that changes the schema.

**File and location**
- **`noila.sqlite3` in Tauri's app data directory** (chosen): `%APPDATA%/dev.noiladb.noila/` on Windows, `~/.local/share/dev.noiladb.noila/` on Linux, `~/Library/Application Support/dev.noiladb.noila/` on macOS. §7.7 says "OS app-data directory". The window-state file lives in the same folder on Windows.
- **The local, non-roaming directory** (`%LOCALAPPDATA%` on Windows): not chosen. The data (settings, connections without secrets, history) belongs to the user's profile. If roaming profiles turn out to be a problem for the history size, a later ADR can move the file.

**Marking the file**
- **SQLite `application_id` = `0x4E4F494C`, "NOIL" in ASCII** (chosen), written by the first migration. On open, a file is accepted only if it carries this ID, or if it is new (no ID, version 0, no schema objects). Any other file is refused with `NotNoilaDatabase` before anything is written, so pointing Noila at another program's SQLite file cannot damage it.
- A database with a schema version newer than this build knows is refused with `NewerSchema`, also without writing. Migrations are forward-only; downgrades are not supported.

**SQLite settings**
- **Rollback journal (SQLite's default), not WAL** (chosen). WAL does not work on network file systems, and Windows profile folders can be redirected to a network share. There is one connection, so WAL's concurrency gains do not apply. `foreign_keys` is on; a busy timeout of 5 seconds covers a second app instance.
- **One connection behind a `Mutex`.** A poisoned lock is taken over: rusqlite rolls back an unfinished transaction when it is dropped, so a panic elsewhere cannot leave the connection inside one.

**Settings table**
- One row per key; the value is JSON text (`CHECK (json_valid(value))`), in a `STRICT` table. The Rust API reads and writes any `serde` type.
- **Keys** are lowercase words joined by `_` and grouped with `.`, at most 128 characters, for example `updater.check_automatically`.
- **Keys that name a secret are refused** (`password`, `passphrase`, `secret`, `token`, `credential`, `api_key`, `private_key` and similar words). This guards against mistakes; it does not prove that no secret can be stored. Secrets go to the credential store (§7.8, R6).

**Wiring into the app**
- The Tauri `setup` hook opens the database with `Storage::open_in_dir(app_data_dir)` and keeps it as managed state. If opening fails, setup returns the error and the app does not start. There is no logging (T1.5) or error dialog yet, so the user sees no message (KI-9).
- No IPC command uses the database yet. The first settings that move here come with their features (for example the updater toggle in T1.9).

**Dependencies**
- `rusqlite` 0.43.0 with only `bundled` (default features off), `thiserror` 2.0.21 (§11.1 typed errors), `serde` 1.0.229 and `serde_json` 1.0.154 (already in the tree through Tauri); `tempfile` 3.27.0 for tests only. All pass `cargo deny`.
- `libsqlite3-sys` (MIT) compiles the SQLite C source into the binary, so users need no SQLite library (R5). SQLite itself is in the public domain, which places no conditions on use. The release binary grew from 9.3 MB to 11.1 MB. Spike T1.6c (ADR-0006) reviews the bundled SQLite as one of the self-contained dependencies.

## Decision

As chosen above. Exact versions are in ADR-0001, "Pinned versions".

## Consequences

- Each schema change adds a migration file, an entry in `MIGRATIONS`, a schema snapshot, and sample rows in the tests' `seed` function. Committed migrations and snapshots are never edited.
- Opening the app database on a newer schema fails. Running an older build after a newer one is not supported.
- An app that cannot open its database exits without a message until logging or an error dialog exists (KI-9).
- UI preferences stay in the webview's `localStorage` (ADR-0010). Moving them here would need an IPC command and is not part of T1.4.

## What was verified, and what was not

Verified on 2026-12-04 on the maintainer's Windows 11 machine (details in the T1.4 entry of `docs/PROGRESS.md`):
- `pnpm check` passes, with 29 tests in `noila-storage`. They cover a missing file, an empty file, each earlier version (with data kept), the schema snapshot after each version, a longer test-only chain, a failed migration, refusal of newer, foreign and non-SQLite files without changing them, a second instance that opens the file while another one is migrating it, and the settings API.
- The concurrency test fails on a version of the runner that reads the schema version outside the transaction (5 of 5 runs), and passes on the real runner (10 of 10 runs).
- `pnpm tauri dev` created `%APPDATA%/dev.noiladb.noila/noila.sqlite3`: SQLite header, `user_version` 1, `application_id` "NOIL". The release build then opened the same file without changing it (same SHA-256 and modification time).

Not verified:
- Linux and macOS, including the app data paths named above;
- what the user sees when the database cannot be opened in the running app (KI-9);
- a database on a network share.

## Update after T1.4 (2026-12-13): the concurrency test failed once on Linux CI

`waits_for_another_instance_that_is_migrating_the_same_file` failed once, in `check (ubuntu-22.04)` of run 49068376680, attempt 1 (job 150935952454, pull request #22, head `1d8262c`, a docs-only commit): `Storage::open` returned `SQLITE_BUSY` ("database is locked") at `tests.rs:433:23`. Attempt 2 of the same run passed, and no other failure of it appears in the 60 runs before.

**Cause: the runner's disk had stalled, and the other connection's commit outlasted the 5-second wait.**
- In the test, the other connection holds the write lock with migration 1 uncommitted and commits 500 ms after this instance starts to open the file. With the rollback journal and SQLite's default `synchronous = FULL`, a commit calls `fsync` four times: the journal, its directory, the journal again, and the database. `Storage::open` waits for the lock for at most `BUSY_TIMEOUT` (5 s). If the four flushes take more than about 4.5 s, it gives up with `SQLITE_BUSY`. That is what the busy timeout is for; nothing in `Storage` misbehaved.
- The runner of attempt 1 was very slow at disk I/O: restoring the 1.96 GB Rust cache took 6 min 51 s (21 s in attempt 2); the 29 `noila-storage` tests took 48.05 s (0.55 s in attempt 2), single tests up to 9 s; in the app's tests, the one that opens a database finished 5.1 s after all the others. With libtest's four test threads, the failing test, the last of the 29, started when the 25th finished, so it ran about 6.1 s before it failed: the opening instance gives up after 5 s, and the test ends when the commit does, here about 5.6 s after it began.
- Reproduced on Linux, in an Ubuntu 22.04 container labeled `noila-test`, with Rust 1.100.1 and a test-only shim (`LD_PRELOAD`) that delays every `fsync`. With 0, 500 and 1000 ms per `fsync` the test passed (3 of 3 each; the commit ended after 0.52, 2.56 and 4.55 s). With 1200 and 1500 ms it failed 3 of 3 each: `Storage::open` returned `DatabaseBusy` after 5.008 s, while the commit was still running, and the unchanged test failed at `tests.rs:433:23` with the message seen in CI.

**Ruled out**
- SQLite's deadlock case, where a connection that holds a read lock and asks for the write lock gets `SQLITE_BUSY` at once, without the busy handler. `check_identity` runs single statements that end before `migrate` starts, and `BEGIN IMMEDIATE` starts outside any transaction, where SQLite calls the busy handler and retries. The reproduction shows the full 5 s of waiting.
- Slow thread start on a loaded runner. A late opener finds the file already migrated and passes. Under 16 busy loops on 4 CPUs (no `fsync` delay), the test passed 100 of 100 times alone and the whole suite 30 of 30 times.
- The rollback journal on Linux as such: the locking between the two connections works as on Windows; Linux showed the problem only through the cost of `fsync` on a stalled disk.

**Change: the test only.** The other connection now commits with `synchronous = OFF`, so its commit calls no `fsync` and the time it holds the lock no longer depends on the disk. The opening instance is unchanged: it opens the file exactly as the app does, with the same lock wait. The 500 ms now count from when the opening thread runs (a `Barrier`), so a late start cannot let the test pass without the wait. In the container the changed test made no `fsync` call; it passed 10 of 10 times with 0, 1500 and 5000 ms per `fsync`, 50 of 50 times alone and the whole suite 20 of 20 times under the same CPU load. The mutation check of T1.4 still catches the bug the test is for: with the schema version read before the transaction, the test failed 5 of 5 times on Linux and 5 of 5 times on Windows ("table settings already exists").

**Not changed: the app.** A second instance that opens the file while the first instance's migration holds the lock for more than 5 s still fails to open with "database is locked", and exits without a message (KI-9); the first instance is not affected. This has been seen only in CI, on a stalled disk. If it shows up on users' machines, a longer wait while opening is a later decision.

## Update after T1.4 (2026-12-13): the identity check reads one snapshot

`check_identity` read the `application_id`, the `user_version` and the number of schema objects in three separate statements, each in its own snapshot. Two app instances that open a new file at the same moment could then refuse a Noila database. Instance A commits migration 1, which writes all three values in one transaction. If that commit lands between B's first read and its later ones, B sees no application ID yet, but already version 1 and a table, and fails with `NotNoilaDatabase`. Only a new file is affected: once the file carries the application ID, the check accepts it after the first read. This was found while analysing the CI flake of the concurrency test (update above, pull request #23), not reported by a user.

**Fix:** the three values come from one statement, `SELECT (SELECT application_id FROM pragma_application_id), (SELECT user_version FROM pragma_user_version), (SELECT count(*) FROM sqlite_schema)`.
- SQLite runs a statement in one read transaction, so the three values are either all from the new file or all from the migrated one.
- The statement ends before `migrate` starts. No read lock is held when `BEGIN IMMEDIATE` asks for the write lock, so SQLite's deadlock case (a reader that asks for the write lock gets `SQLITE_BUSY` without the busy handler) cannot arise.
- A file that is not SQLite still fails with `NotADatabase` when the statement is prepared, and is refused with `NotNoilaDatabase` as before.
- A single read transaction around the three old statements was the alternative. It was not chosen, because it would add a transaction that must end before `migrate`, on every path.

**Test:** `the_identity_check_accepts_a_file_that_another_instance_migrates_meanwhile` is deterministic.
- How it works:
  - Another connection holds migration 1 uncommitted.
  - SQLite's trace callback stops the check as its statement number `n` starts, for `n` = 1, 2, … until the check ends first.
  - The other connection then commits. If the check holds a read lock at that moment, the commit waits for it, as a second app instance would.
  - Each case must accept the file.
- Results:
  - Before the fix it failed 20 of 20 times: commit as `PRAGMA user_version` started, then `NotNoilaDatabase`.
  - After the fix it passed 20 of 20 times. Its cases are: commit before the statement, so it reads the migrated file; commit as each of the two pragma lookups inside the statement starts, so the commit waits and the statement reads the new file; and commit after the check.
- The callback needs rusqlite's `trace` feature. It is enabled in `[dev-dependencies]` only, so the app's build keeps `bundled` alone and `Cargo.lock` does not change. This is a small, test-only choice made by the agent.

**Verified on 2026-12-13 on Windows 11:**
- the whole `noila-storage` suite passed 10 of 10 times (30 tests);
- the concurrency test still catches its mutation: with the schema version read before the migration's transaction, it failed 5 of 5 times.

**Not verified:** the failure before the fix on Linux. CI runs the fixed test on Linux and Windows.
