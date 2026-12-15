# ADR-0027: Phase 2 close: the manual test servers and the v0.2 test script
- Status: accepted
- Date: 2026-12-15

## Context

T2.10 (MASTER.md §13): "Phase close. Manual test script, docs, Known issues. **Checkpoint D.**" At Checkpoint D the maintainer "Runs the manual test script on Windows 11, reviews Known issues, tags and publishes the release" (§12). The agent prepares `docs/manual-tests/v0.2.md` with steps and expected results, and prepares the release with `pnpm release:prepare` (§10.3, ADR-0016).

Version 0.2 needs database servers to test against, which v0.1 did not. The integration tests start their own servers in Docker and remove them when the test ends (ADR-0018), and the agent may connect only to those (R3). The maintainer needs servers that stay up while they click through the installed app: with TLS and without it, with a client-certificate account, behind an SSH server, and with objects of every kind for the tree. They also need a way to drop Noila's connections from the server side, to change the SSH server's host key, and to make the SSH server stop answering.

The maintainer answered three questions before work started (2026-12-15):
1. Servers: "Yordamchi buyruq (Recommended)". A new `pnpm manual:servers` starts `noila-test` containers with MySQL 8.0 and 8.4, MariaDB 10.11 and 11.8 and an SSH server, with the test data, prints the connection details and the CA file, has a command that ends Noila's connections, and removes everything at the end.
2. Release: "Draft'dan o'rnatish (Recommended)". As for v0.1: once the v0.2.0 draft is built, check in v0.1.1 that the draft is not offered (KI-18), install the draft's installer over v0.1.1, so the app database moves to the new layout, run the script, and publish.
3. Platforms: "Faqat Windows 11 (Recommended)". Linux and macOS stay untested at this checkpoint (KI-2, KI-15).

## Options considered

1. **Where the servers come from.**
   - a. A helper of the test harness that starts the same containers as the integration tests and keeps them until the maintainer quits it (chosen, answer 1).
   - b. Steps in the script with `docker run` commands. The certificates, the `noila_x509` account, the SSH server's image and its forwarding would be dozens of commands, untested, with fixed passwords written in the repository.
   - c. Servers that the maintainer installs. Outside R3, and the script could not say what they contain.
2. **How the helper ends.** The answer said the helper removes everything "when Enter is pressed".
   - a. Commands typed at a prompt, with `quit` (or Ctrl+C) to remove everything (chosen). The helper also needs `kill`, `hostkey`, `pause` and the rest while it runs, and a stray Enter between them would end the test.
   - b. Enter ends it, and the other actions are separate commands in a second window. They would need to find the running containers again.
3. **How the helper is tested.**
   - a. An integration test, `int_manual_servers`, that starts the helper's servers and does what the script does with the files and details the helper prints (chosen). It runs in `pnpm check:int`.
   - b. Only a manual run. The script would then depend on a helper that no test checks.

## Decision

Options 1a, 2a and 3a.

1. **`crates/test-support/src/manual.rs`**, `ManualServers`:
   - starts MySQL 8.0 and 8.4 and MariaDB 11.8 with the harness's throwaway test certificates (ADR-0019), and MariaDB 10.11 without TLS, so that "Required" can be seen failing;
   - loads `noila_meta`, the metadata tests' database with one object of every kind (ADR-0024), next to `noila_fixture`;
   - on the three servers with TLS, creates `noila_x509` with a random password and `REQUIRE X509`, allowed to read `noila_fixture` only;
   - starts the SSH server of ADR-0022 and lets it forward to the four servers at their addresses on Docker's bridge network;
   - writes the CA, a second CA that signed nothing, the client certificate and key, and two Ed25519 keys for the SSH server, one with a passphrase, into `target/manual-servers`. The directory is emptied first and removed at the end; `target/` is ignored by Git;
   - prints each server's version, port, TLS and root password; the `noila_x509` password; the SSH server's port, user, password, key passphrase and host key fingerprints; each server's address as the SSH server reaches it; and the files.

   Every password and key is made for the run, is printed only to the maintainer's own terminal, and is gone when the containers are. The containers are the harness's own, labeled `noila-test`, on `127.0.0.1` (R3).
2. **`crates/test-support/src/bin/manual-servers.rs`**, run by `pnpm manual:servers`, reads commands:
   - `clients`, `kill` and `aborted`: Noila's connections on each server (those of `root` and `noila_x509`, except the helper's own), `KILL` for each of them, and `Aborted_clients`;
   - `hostkey`: new host keys for the SSH server;
   - `pause` and `resume`: the SSH server's container is frozen and thawed, so its tunnels stop answering without closing;
   - `quit`, or Ctrl+C: everything is removed.

   Standard input is read on a thread of its own, because a read from it cannot be cancelled and would keep the program from ending after Ctrl+C. Tokio's `signal` feature is enabled for the test-support crate; `Cargo.lock` does not change.
3. **`crates/driver-mysql/tests/int_manual_servers.rs`** starts `ManualServers` in a temporary directory, checks the report and the files, connects to each server as the script does (verify-CA with the written CA, the refusal of "Required" on MariaDB 10.11, `noila_x509` without and with the written client certificate, a tunnel with the written encrypted key and its passphrase), checks `kill` and `hostkey`, and checks that `stop` removes the directory.
4. **The smoke test's failures say more, and their cause is fixed** (KI-39). On `main`, after T2.9's merge, `int_smoke` failed on Linux for the second time: after Reconnect the tree held only the connection's row, connected and collapsed, though the test does nothing that collapses it. `int_smoke` now records in the page the pointer, mouse and key events and each change of a row's `aria-expanded`, and a failed step, in `find` or `click`, prints them with every row of the tree. The fix waited for that output, because a guess, such as waiting for each menu to close, could hide a fault of the app. The third failure, in this pull request's CI, printed it: WebKitWebDriver 2.50 sends the release of a right click as a release of the main button, so two right-clicks at the connection's center, for "Refresh" and then "Reconnect", became a `dblclick` of the main button when they were close enough in time, and a double click collapses a connection. A real right-click sends no main-button events. `AppSession::context_click` now takes an offset from the element's center, and the test opens the "Reconnect" menu 40 pixels right of the "Refresh" one, beyond any double-click distance. The test's other steps and its checks do not change.
5. **`docs/manual-tests/v0.2.md`** is the Checkpoint D script, in the order of answer 2. Parts 6 to 11 cover the connection manager with each TLS mode and the client certificate, SSH logins and host keys, the tree and its keys, the structure and DDL tabs, lost connections, Reconnect, Disconnect and quitting, and the log. It ends with a table that maps each Phase 2 acceptance criterion to its evidence and to the steps that check it again, as ADR-0016 did for Phase 1.

## Consequences

- `pnpm check:int` starts four more servers and an SSH server for `int_manual_servers`, which adds about 20 seconds.
- `noila_meta.sql` is now used by the helper too, so a change to it changes what the script expects in part 8.
- The helper needs Docker, Rust and the repository, like `pnpm check:int`; it is for maintainers and contributors, not for users.
- If the helper's window is closed without `quit`, its containers stay. The script gives the command that removes them, and `pnpm check:int` fails until they are removed.
- The script's expected texts follow the English UI strings and the driver's messages of today; a change to them must change the script too.

## What was verified, and what was not

Verified on 2026-12-15:
- `int_manual_servers` passed (1 test, 18.3 s), and no `noila-test` container was left. With the second CA written as `ca.pem` it failed as it should: "TLS failed: invalid peer certificate: UnknownIssuer".
- `pnpm manual:servers` with `clients`, `kill`, `aborted`, `hostkey`, `pause`, `resume`, `help` and `quit` sent to its standard input: each command answered, the report listed MySQL 8.0.46, MySQL 8.4.13, MariaDB 10.11.20, MariaDB 11.8.10 and OpenSSH 10.6 with four host key fingerprints, and after `quit` no container and no `target/manual-servers` was left. A pipe from PowerShell starts with a byte order mark, which the helper now ignores.
- The smoke test's new output, with the step after Reconnect changed to look for a table that does not exist: it failed after 20 s and printed the 14 rows of the tree and the events from the first double click to the click on "Reconnect"; the step was restored. Of three such runs on Windows, one failed earlier, at the click on "Refresh", with "stale element reference" (KI-39).
- In CI run 49483131088 of this pull request, the smoke test failed on Linux and printed: `mousedown button 2 detail 2` on the connection, `contextmenu`, then `mouseup button 0 detail 2`, `click button 0 detail 2`, `dblclick button 0 detail 2` and `aria-expanded true -> false`. The fix, the 40-pixel offset, was checked on Linux by this pull request's CI after it; on Windows, where WebDriver clicks do not behave this way, by `pnpm check:int`.
- Each expected text in the script was compared with `apps/desktop/src/i18n/en.ts`, the driver's error messages and the tree's code.

Not verified:
- The script itself, in the installed app: that is Checkpoint D.
- The helper on Linux and macOS.
