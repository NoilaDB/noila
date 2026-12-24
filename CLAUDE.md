# Noila — agent rules (short form)

Full specification: docs/MASTER.md (source of truth). Current state: docs/PROGRESS.md.

## Every session
1. Read docs/PROGRESS.md, find the current task, read it in docs/MASTER.md §13 and the sections it cites.
2. Run git status and git log --oneline -5. Unknown uncommitted work: stop and ask.
3. One task at a time: Plan, Implement, Verify, Document, Commit.
4. At the end: update docs/PROGRESS.md and report evidence.

## Never
- Use names, logos, assets, text or layouts of proprietary database tools; reverse-engineer anything.
- Add GPL/AGPL/LGPL code, OpenSSL or native-tls, libmysqlclient, or anything a user must install separately.
- Connect to any database except test containers you started (label noila-test).
- Say something works without running it; hide failures; skip or weaken tests to get green.
- Put secrets in code, logs, commits, fixtures or the webview.
- Go beyond the current task; skip a human checkpoint; edit docs/MASTER.md.
- Force-push, rewrite history, use --no-verify, or run destructive commands outside this repository.

## Always
- pnpm check passes before every commit; pnpm check:int for database work, or report NOT RUN and why.
- Update CHANGELOG.md [Unreleased] and KNOWN_ISSUES.md in the same change.
- Conventional Commits with "Task: T<id>"; keep the AI attribution trailer; never add Signed-off-by.
- Irreversible or ambiguous decision: ask. Small reversible decision: decide, write an ADR, continue.
- Stuck after two attempts: stop, write it up in docs/PROGRESS.md, ask.

## Constants
Recorded in T0.2 (2026-12-04) from the maintainer's answers. Fixed values are copied from docs/MASTER.md §1.

| Key | Value |
|---|---|
| Product name | Noila |
| Long name | Noila DB |
| License | Apache-2.0 |
| GITHUB_OWNER | `noiladb`, a GitHub organization (Free plan), created by the maintainer on 2026-12-04. GitHub shows it as `NoilaDB`; GitHub names ignore case, so the lowercase URLs here work. |
| REPO_NAME | `noila` |
| Repository URL | `https://github.com/noiladb/noila`, public, created 2026-12-04 |
| Updater endpoint | `https://github.com/noiladb/noila/releases/latest/download/latest.json` |
| Updater public key | `dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDUzNEFERDU3NzY3NDY3NzEKUldSeFozUjJWOTFLVXdSWVJHNTAxc0IwRlZEQ2ZQWENnV1RXNTZGUjZQcWkxZGw3QTdzcFhUYWEK` (minisign key ID `534ADD5776746771`). Created by the maintainer with `pnpm tauri signer generate` at Checkpoint B (2026-12-05). It goes into `tauri.conf.json` with the updater (T1.8). The private key and its password are only in the maintainer's offline backup and in the `release` environment's secrets; agents never see them (R6). |
| APP_IDENTIFIER | `dev.noiladb.noila`. NEVER changes after the first public release. |
| Copyright holder | Erkin Pardayev |
| Security contact | GitHub private vulnerability reporting on the repository only (enabled 2026-12-04); no email address is published. |
| GitHub remote | `origin`, `https://github.com/NoilaDB/noila.git`, since 2026-12-04: the repository part of Checkpoint B, done before T1.6 at the maintainer's request. Each task: branch, push, pull request, wait for CI, squash-merge, delete the branch (MASTER.md §10.1). CI since T1.7 (ADR-0013): `check (windows-latest)`, `check (ubuntu-22.04)` and `changelog` are required checks of the ruleset `main`, and `check:int (ubuntu-22.04)` since 2026-12-12. |
| Branch rules | Ruleset `main` on the default branch, since 2026-12-05 (Checkpoint B): pull request required with 0 approvals (one maintainer, who cannot approve their own pull request), squash only, linear history, no force-push, no deletion, no bypass for anyone. Required checks since T1.7: `check (windows-latest)`, `check (ubuntu-22.04)`, `changelog`; since 2026-12-12 also `check:int (ubuntu-22.04)` (ADR-0013, maintainer's decision). |
| Release environment | GitHub environment `release`, since 2026-12-05 (Checkpoint B): holds the secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`; only `v*` tags may deploy, the maintainer approves each run, admins cannot bypass. The release job (T1.8) uses it. |
| Docker | Available for the test harness: Docker Desktop with the Linux engine on the maintainer's Windows 11 machine. Only resources labeled `noila-test` may be touched (R3). |
| Platforms | Windows 11 first, then Linux, then macOS |
| UI languages | English first; Uzbek (Latin) and Russian in v1.0 |

## Commands
Recorded in T1.1, extended in T1.2, T1.6, T1.10, T2.2, T2.8, T2.9, T2.10, T3.1a, T3.1b, T3.2, T3.3, T3.4, T3.5, T3.6, T3.7 and T3.8. Run from the repository root. Toolchain: Rust 1.100.1 (`rust-toolchain.toml`), Node ^26.14.0, pnpm 12.26.0, cargo-deny 0.22.3 (`cargo install cargo-deny --locked --version 0.22.3`).

| Command | What it does |
|---|---|
| `pnpm install` | Installs the npm dependencies of the workspace |
| `pnpm check` | rustfmt check, clippy with `-D warnings`, `cargo test`, `cargo deny`, Prettier check, ESLint, type check, Vitest, JS license check, R1 name check (ADR-0009) |
| `pnpm format` | Formats the code with Prettier (Markdown is excluded) |
| `pnpm lint` | ESLint only |
| `pnpm test` | Vitest only (UI and script tests) |
| `pnpm ipc:bindings` | Writes `apps/desktop/src/ipc/bindings.ts` from the command list in `src-tauri/src/ipc.rs` (tauri-specta, ADR-0007). Added in T1.6; `cargo test` fails while the file is out of date. |
| `pnpm check:int` | Integration tests against `noila-test` containers: starts MySQL 8.0 and 8.4 and MariaDB 10.11 and 11.8, runs every `int_*` test target's ignored tests, and fails if a container is left behind. Since T2.4 it also tests the OS credential store, writing and removing entries under `dev.noiladb.noila.test-<random>` (ADR-0020). Since T2.6a it also builds and starts an OpenSSH server container for the SSH tunnel tests (image `noila-test-sshd`, from `crates/test-support/docker/sshd`, ADR-0022), and since T2.6b it tests the driver through that tunnel (ADR-0023). Since T2.7 it also tests the metadata operations on every server (`int_metadata`, ADR-0024). Since T2.8 it first builds a test build of the app into `target/webdriver` (the "smoke app" step), and runs the WebDriver smoke test `int_smoke` against it (ADR-0025). Since T2.9 `int_connect` also kills a session's connection and checks clean closes on every server, and the smoke test kills the app's connection, reconnects it and quits the app (ADR-0026). Since T3.1a `int_stream` streams every type of `noila_fixture` and checks chunks, row limits, statuses and errors on every server, and `int_stream_memory` streams 1,000,000 rows on MySQL 8.4 and MariaDB 11.8 and measures the process's memory (ADR-0028). Since T3.1b `int_execute` runs SQL through the app built for WebDriver on MySQL 8.4, streams 1,000,000 rows to its page and measures the app's memory (ADR-0029). Since T3.2 the smoke test opens a table's rows in the data grid, reads its accessibility table, and checks that the data tab's session closes with the tab (ADR-0030). Since T3.3 `int_browse` runs the data tab's filters, literals, sorting and pages on every server, also with `NO_BACKSLASH_ESCAPES` and `ANSI_QUOTES`, and the smoke test filters and sorts a table through the filter panel (ADR-0031). Since T3.4 `int_edit` applies staged inserts, updates and deletes on every server, with another session's concurrent change, a deleted row, a duplicate key, warnings and tables without a key, and the smoke test edits a cell in the grid, applies it and closes a tab with a staged row (ADR-0032). Since T3.5 `int_transaction` begins, commits and rolls back a tab's transaction on every server, with a failed apply, another session's change, a deadlock and a killed connection, and the smoke test begins one, is asked about it when closing the tab, and rolls it back (ADR-0033). Since T3.6 `int_copy` runs the copied SQL into copies of the fixture's tables and compares them on every server, checks the copied JSON, reads whole binary values and edits bytes and bits, and the smoke test copies a cell, into the page instead of the clipboard, and opens the cell viewer (ADR-0034). Needs Docker with the Linux engine, the tools of `pnpm webdriver:setup`, on Linux an unlocked Secret Service and a display (CI uses `xvfb-run`); the tests take about 190 s once the images are pulled, and the app build about 30 s when the app's dependencies are already built. Created in T2.2 (ADR-0018). |
| `pnpm perf` | Measures the release build against the budgets of MASTER.md §11.5, on Windows only: builds the app in release for WebDriver, runs `perf_app` (starts, memory, scrolling, every page of 1,000,000 rows, large texts) and `int_execute` against it, then builds the installer and prints its size. It fails when the app does something wrong, not when it is slow; write the numbers into `docs/perf.md`. Needs what `pnpm check:int` needs, about 5 minutes in which the computer does nothing else, and the app's window uncovered on the screen: tell the maintainer first. Added in T3.7 (ADR-0035). |
| `pnpm webdriver:setup` | Installs the WebDriver tools of the smoke test into `target/webdriver`, nothing system-wide: `tauri-driver` 2.2.0 with cargo; on Windows the Microsoft Edge WebDriver of the installed WebView2 Runtime's version, downloaded from Microsoft and kept only with Microsoft's valid signature; on Linux it checks for `WebKitWebDriver` (package `webkit2gtk-driver`). Run it again after a WebView2 Runtime update. macOS has no driver. Added in T2.8 (ADR-0025). |
| `pnpm tauri dev` | Runs the app with the Vite development server on port 1420 |
| `pnpm tauri build --no-sign` | Builds the release binary and the installers for the host platform, without the updater signatures (since T1.8, ADR-0014). Without `--no-sign` it stops after bundling, because the signing key exists only in the `release` environment. On Windows the first run downloads the NSIS tools and Microsoft's WebView2 bootstrapper. |
| `pnpm tauri build --no-bundle` | Builds only the release binary, at `target/release/noila.exe` |
| `node scripts/runtime-deps.mjs` | The runtime-dependency gate on that binary, against `docs/runtime-deps.md` (ADR-0014). Run it before pushing a change that adds or updates Rust dependencies; macOS is checked only by the dry run. |
| `pnpm release:prepare <version>` | Prepares a release on a clean branch: sets the version in every place (`Cargo.toml`, each workspace package in `Cargo.lock`, `tauri.conf.json` and both `package.json` files), moves `[Unreleased]` under the version with today's UTC date, appends the open known issues, and checks the result. Does not commit; commit it as `chore(release): v<version>` (ADR-0016). |
| `pnpm manual:servers` | Starts the servers of the manual test scripts for the maintainer: MySQL 8.0 and 8.4 and MariaDB 11.8 with test certificates, MariaDB 10.11 without TLS, each with `noila_fixture`, `noila_meta` and, since T3.8, `noila_manual` (rows to edit, an image, a long text), 1,000,000 rows in `noila_fixture.big_rows` on MySQL 8.4, the account `noila_x509` that needs the client certificate, and an SSH server that forwards to the four. It prints each server's port and random passwords, writes the certificate and key files into `target/manual-servers`, and then reads commands: `password` (MySQL 8.4's password on the clipboard), `people` and `change` (its rows as another user sees them, and a change by that user; all three since T3.8, ADR-0036), `clients`, `kill`, `aborted`, `hostkey`, `pause`, `resume`, and `quit` (or Ctrl+C), which removes the containers and the files. The containers are labeled `noila-test`; `int_manual_servers` in `pnpm check:int` tests it. Added in T2.10 (ADR-0027). |
| `pnpm tauri icon icon/app-icon.svg` | Regenerates the app icons from the SVG source (ADR-0008) |
