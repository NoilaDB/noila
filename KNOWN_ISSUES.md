# Known issues

This file lists known bugs, limitations, untested platforms and server versions, flaky tests and performance gaps. An entry is removed only by a linked fix. At each release, the current list is copied into that version's section of `CHANGELOG.md`.

Last reviewed: 2026-12-24 (T3.8: every open entry read again for v0.3; KI-27, KI-34, KI-36 and KI-37 updated, ADR-0036). Before that: 2026-12-24 (T3.7: the budgets measured, KI-67 and KI-68 added, KI-35, KI-47, KI-50 and KI-58 updated, ADR-0035). Before that: 2026-12-24 (T3.6: copying and the cell viewer: KI-44, KI-45 and KI-49 closed, KI-66 added, KI-43, KI-47 and KI-59 updated, ADR-0034). Before that: 2026-12-24 (T3.5: manual transactions, KI-65 added; KI-62 updated, ADR-0033). Before that: 2026-12-24 (KI-64 closed: a tunnel lets its connections finish before it closes, with `int_ssh_tunnel` checking `Aborted_clients`, ADR-0022). Before that: 2026-12-24 (Checkpoint D: KI-64 added; its number follows KI-40 to KI-63, which Phase 3 uses; KI-2 and KI-18 updated). Before that: 2026-12-16 (T3.4: editing a table's rows, KI-59 to KI-63 added; KI-49 updated, ADR-0032). Before that: 2026-12-16 (T3.3: sorting, filtering and paging the data tab, KI-54 to KI-58 added; KI-40, KI-48 and KI-50 updated, ADR-0031). Before that: 2026-12-16 (T3.2: the data grid, KI-49 to KI-53 added; KI-40, KI-41 and KI-43 to KI-48 updated, ADR-0030). Before that: 2026-12-16 (T3.1b: streaming results to the webview, KI-44 to KI-48 added, ADR-0029). Before that: 2026-12-16 (T3.1a: streaming in the MySQL driver, KI-40 to KI-43 added, ADR-0028). Before that: 2026-12-15 (T2.10: the Phase 2 close, KI-38 and KI-39 added, KI-39 with its cause and a fix in the smoke test; KI-2, KI-18, KI-27 and KI-36 updated for the manual test script `docs/manual-tests/v0.2.md`, ADR-0027). Before that: 2026-12-15 (T2.9: the session manager, KI-37 added; KI-33 closed by reconnecting and by closing the connections at exit, ADR-0026; KI-36 updated). Before that: 2026-12-14 (T2.8: the object tree, KI-33 to KI-36 added; KI-25 closed by the tree's arrow keys, ADR-0025; KI-2 and KI-27 updated). Before that: 2026-12-14 (T2.7: metadata, KI-30 to KI-32 added). Before that: 2026-12-14 (T2.6b: SSH in the app, KI-29 added; KI-27 and KI-28 updated). Before that: 2026-12-14 (T2.6a: the SSH crate, KI-28 added). Before that: 2026-12-14 (T2.5: the connection manager, KI-24 to KI-27 added; KI-21 and KI-23 now apply to the app). Before that: 2026-12-13 (T2.4: the secrets crate, KI-22 and KI-23 added). Before that: 2026-12-13 (two fixes in the app database, each in its own change, so neither has an entry, ADR-0011: the storage test `waits_for_another_instance_that_is_migrating_the_same_file` failed once on Linux CI, because a stalled disk made the other connection's commit outlast the 5-second lock wait, fixed in the test; and a race in the identity check, where an instance that started at the same moment as another could refuse a new database as not Noila's, fixed in the code). Before that: 2026-12-12 (T2.3: the MySQL driver connects, KI-21 added; before it, KI-20 was closed by the CI job `check:int (ubuntu-22.04)`, ADR-0013).

## Open

### KI-2: Only Windows 11 is tested, on one machine
- Area: platforms and servers
- Since: 2026-12-04 (updated for v0.1.0, v0.1.1 and v0.2.0)
- Detail: v0.1.0 was tested on one machine, the maintainer's Windows 11 PC, before it was published: steps 3.1 to 3.8 of the manual test script `docs/manual-tests/v0.1.md` (Checkpoint C) passed on 2026-12-08. v0.1.1 was tested on Windows 11 through the in-app update from v0.1.0, after it was published: steps 6.1 to 6.6 passed on 2026-12-12. Untested: Windows 10, Linux (Ubuntu, Fedora), macOS, and Windows 11 machines without developer tools; PostgreSQL 14 to 17 (Phase 7). MySQL 8.0 and 8.4 and MariaDB 10.11 and 11.8 are tested in containers by the integration tests since T2.3, and other server versions are not (KI-31). Since T1.7, CI compiles the app and runs `pnpm check` on `ubuntu-22.04` and `windows-latest` for every pull request (ADR-0013), but the app is not started on Linux. Since T1.8, the release pipeline also builds the installers for Windows, Linux and macOS (ADR-0014); the Linux and macOS packages have not been installed yet (KI-15). Since T2.8, `pnpm check:int` also starts a test build of the app, which a WebDriver smoke test drives against MySQL 8.4 (ADR-0025): on Windows on the maintainer's machine, and on Linux in CI under Xvfb. Since T2.10 the manual test script `docs/manual-tests/v0.2.md` (Checkpoint D, ADR-0027) tests the installed v0.2.0 on Windows 11 against the four servers in `noila-test` containers, which `pnpm manual:servers` starts; Linux and macOS are not part of it, by the maintainer's decision. On 2026-12-24 a part of its steps was run, by the maintainer and the agent, on one machine, before v0.2.0 was published; the results table names the steps that were not run.
- Closed by: per-platform and per-server entries as each phase is tested. Results are recorded in the manual test reports in `docs/manual-tests/` and in `README.md`.

### KI-4: Enforcement of the Content Security Policy is not tested
- Area: security (webview)
- Since: 2026-12-04 (T1.1)
- Detail: `tauri.conf.json` sets a strict CSP (ADR-0008), and the app renders under it. No test has yet shown that the webview actually blocks what the policy forbids, such as `eval` or injected inline scripts. An attempt through the WebView2 DevTools port did not work.
- Closed by: an automated test that proves a forbidden script is blocked, at the latest in the security review of T6.4.

### KI-5: On Linux, the app cannot follow the system color scheme by itself
- Area: platform (Linux)
- Since: 2026-12-04 (T1.2)
- Detail: Tauri's `dbus` feature is off, because it links the system libdbus, which `deny.toml` bans (ADR-0009). Without it, the window may not pick up the desktop's light or dark setting on Linux. Since T1.3, the "System" theme follows the webview's `prefers-color-scheme`; whether WebKitGTK reports the desktop setting without D-Bus is not known. Light and dark work when chosen explicitly. The maintainer decided in T1.3 to settle this once the app is tested on Linux (ADR-0010).
- Closed by: a Linux implementation of the system theme, tested on Linux after CI exists (T1.7), for example with a pure-Rust D-Bus client.

### KI-6: npm packages that exist only for macOS are not license-checked
- Area: development tooling
- Since: 2026-12-04 (T1.2)
- Detail: The JS license check reads the packages pnpm installed on the current machine. Platform-specific packages for other operating systems are checked only where they are installed. CI (T1.7) covers Windows and Linux; there is no macOS job.
- Closed by: a CI job on macOS, or a check that reads the lock file for every platform.

### KI-7: TypeScript is held at 6.0.x
- Area: development tooling
- Since: 2026-12-04 (T1.2)
- Detail: TypeScript 7.0.2 is the latest release, but `typescript-eslint` 8.74.0 supports only TypeScript below 6.1.0, so the workspace uses TypeScript 6.0.3 (ADR-0009).
- Closed by: a move to TypeScript 7 once a stable `typescript-eslint` release supports it (needs an ADR).

### KI-9: If the app database cannot be opened, the app exits without a message
- Area: start-up
- Since: 2026-12-04 (T1.4; updated in T1.5)
- Detail: The app opens `noila.sqlite3` in the app data folder when it starts (ADR-0011). If that fails, for example because the file was written by a newer version of Noila, is not a Noila database, or the folder is not writable, the app does not start. Since T1.5 the reason is written to the log file (`start-up failed: …`, ADR-0012), but no message is shown, so the user does not see why. The file itself is left unchanged. Not tested in the running app; the refusals are covered by unit tests.
- Closed by: an error message at start-up, with the first use of the dialog plugin.

### KI-11: "Open log folder" is not tested on Linux and macOS
- Area: UI and platform
- Since: 2026-12-04 (T1.5; updated in the T1.5 fix and the T1.5 check)
- Detail: On Windows the command starts `explorer.exe` with the folder (ADR-0012); the maintainer confirmed in a normally started release build that the log folder opens. On Linux and macOS it uses the `open` crate (`xdg-open` and similar, `/usr/bin/open`). Since T1.7 that code compiles and passes clippy on Linux in CI, but it has not run on Linux or macOS, and the log paths on those systems are unchecked.
- Closed by: a manual check on Linux and macOS (the manual test scripts of Checkpoints C and D).

### KI-12: Log redaction recognizes only the usual shapes of secrets
- Area: security (logs)
- Since: 2026-12-04 (T1.5)
- Detail: The log formatter removes secrets by pattern (ADR-0012): `key=value` pairs whose key names a secret, URL passwords, quoted SQL passwords, bearer tokens, JSON Web Tokens, private key blocks and AI provider keys. A secret in another shape, such as an unquoted value with spaces or a key with an unusual name, is written as it is. Some harmless text is also removed, for example MySQL's "using password: YES".
- Closed by: the secret-leak scan of T6.4, and redaction of the secret values the app has loaded once the credential store exists (§7.8).

### KI-13: An unmaintained crate, `paste`, is in the build
- Area: dependencies
- Since: 2026-12-05 (T1.6, IPC bindings)
- Detail: `paste` 1.0.15 is reported unmaintained (RUSTSEC-2024-0436; not a vulnerability). It is a build-time macro crate that specta 2.0.0-rc.28 and tauri-specta 2.0.0-rc.29 use, and no release of them is without it. `deny.toml` ignores the advisory for those two crates only, until 2027-03-05; after that date `cargo deny` fails again (ADR-0007 point 2).
- Closed by: a tauri-specta release without `paste` (its main branch has dropped it), adopted with the next specta release.

### KI-14: The installers are not code-signed
- Area: distribution
- Since: 2026-12-05 (T1.8)
- Detail: The Windows installer and the macOS app carry no Authenticode or Apple Developer ID signature. Windows SmartScreen warns before the installer runs, and macOS Gatekeeper blocks the app until the user allows it. The updater signatures are separate: they cover the update files, not the installers (ADR-0003, ADR-0014).
- Closed by: code signing, once the maintainer provides credentials. Since T1.10, `README.md` explains the steps past the warnings, and `CODE_SIGNING_POLICY.md` is ready for a SignPath Foundation application, with the points still missing (ADR-0016).

### KI-15: The Linux and macOS installers are not tested
- Area: distribution
- Since: 2026-12-05 (T1.8; updated in T1.9)
- Detail: The release pipeline builds the .deb and .rpm packages and the universal .dmg, and checks the binaries' runtime dependencies, but none of them has been installed or started. They are the only Linux packages, so in-app updates on Linux depend on them (ADR-0014). Since T1.9 the app has the updater; its plugin installs a .deb with `dpkg -i` and an .rpm with `rpm -U`, through `pkexec`, a `zenity` or `kdialog` password prompt piped to `sudo`, or `sudo` (read in its source, ADR-0003 and ADR-0015). None of this has run on Linux, and a system without any of those tools cannot update in the app. Opening links from the release notes on Linux and macOS (the `open` crate) is not tested either. The macOS build is best effort (MASTER.md §9.1).
- Closed by: the manual tests at Checkpoints C, D and F, including an in-app update from each package type.

### KI-16: There is no portable Linux package (AppImage)
- Area: distribution
- Since: 2026-12-05 (T1.8)
- Detail: Releases ship only the .deb and .rpm packages, which need a distribution that provides WebKitGTK 4.1 and GTK 3 (for example Ubuntu 22.04 and later, Debian 12 and later, Fedora). An AppImage would carry its own copies of 171 libraries from 113 Debian packages, many of them LGPL (WebKitGTK, GTK, GLib, GStreamer, GnuTLS), which R2 does not accept; the maintainer decided on 2026-12-05 not to ship it (ADR-0014). MASTER.md §9.1 still names the AppImage as the primary Linux artifact.
- Closed by: a decision by the maintainer to ship an AppImage under an approved license exception, or the update of MASTER.md §9.1 that records the .deb and .rpm packages as the Linux artifacts.

### KI-17: The Linux packages contain a GStreamer plugin that Noila does not use
- Area: distribution
- Since: 2026-12-07 (T1.8)
- Detail: The .deb and .rpm packages install `/usr/lib/Noila/gstreamer-1.0/libgsttauriasset.so`, Tauri's plugin for playing audio and video from `asset://` URLs (Apache-2.0 or MIT). Tauri's bundler adds it to every Linux package and has no setting to leave it out. Noila does not enable Tauri's asset protocol, so the file is never loaded (ADR-0014).
- Closed by: a Tauri release with a setting that leaves the plugin out, or a decision to remove it from the packages after the build.

### KI-18: In-app updates are tested only on Windows
- Area: updater
- Since: 2026-12-07 (T1.9; updated at Checkpoint C)
- Detail: The update from v0.1.0 to v0.1.1 was installed in the app on Windows 11 on 2026-12-12: steps 6.1 to 6.6 of `docs/manual-tests/v0.1.md` passed, from the "Update available" button and the dialog with the release notes to the restarted app with its settings. Not tested: in-app updates on Linux and macOS (KI-15), and the in-app update from v0.1.1 to v0.2.0, which was installed with its installer over v0.1.1. While v0.1.1 was a draft, the updater address served the `latest.json` of the published v0.1.0, and in step 3.7, when only a draft existed, the app offered nothing. On 2026-12-24, step 3.1 of `docs/manual-tests/v0.2.md` passed: v0.1.1 did not offer the draft v0.2.0. Downloads go through GitHub's API, which allows 60 unauthenticated requests per hour per IP address, so many users behind one address could have to try again later.
- Closed by: in-app updates on Linux and macOS (KI-15, Checkpoints D and F).

### KI-19: An unmaintained crate, `astral-tokio-tar`, is in the test harness
- Area: dependencies
- Since: 2026-12-12 (T2.2, test harness)
- Detail: `astral-tokio-tar` 0.6.4 is reported unmaintained since 2026-11-03 (RUSTSEC-2026-0440; not a vulnerability). `testcontainers` 0.28.0, the latest release, uses it to copy files into test containers. Only the test harness (`crates/test-support`) uses `testcontainers`; the app does not contain either crate. `deny.toml` ignores the advisory for `testcontainers` only, until 2027-03-12; after that date `cargo deny` fails again (ADR-0018 point 10).
- Closed by: a `testcontainers` release without `astral-tokio-tar`, adopted in the workspace.

### KI-21: The MySQL driver uses `mysql_async` from a git commit, not from a release
- Area: dependencies
- Since: 2026-12-12 (T2.3, MySQL driver: connect)
- Detail: `crates/driver-mysql` pins `mysql_async` to the upstream commit `f5fe460cc6cc29538077ca94261935ee077d069a` (2026-11-08); `deny.toml` allows that git source. The latest release, 0.37.1, checks the host name in verify-CA, so the mode does not work, and it has a data race in the MariaDB column cache (upstream issue #406). Both are fixed only on the upstream branch. The maintainer chose the commit in T2.3 (ADR-0019). Until a release has both fixes: `cargo deny` matches advisories by version, and the commit says 0.37.0, so an advisory for a bug added after 0.37.1 would not match it, while one fixed in a later release would match even if the commit has the fix; and a new release does not reach Noila by itself. Since T2.5 the app uses the driver for "Test connection".
- Closed by: a crates.io release of `mysql_async` with both fixes, adopted with the integration tests of ADR-0019 passing again, and the `allow-git` entry removed.

### KI-22: Three unmaintained zbus crates are in the Linux credential store
- Area: dependencies
- Since: 2026-12-13 (T2.4, secrets crate)
- Detail: `zvariant` 5.15.1, `zbus_names` 4.3.5 and `zvariant_derive` 5.15.1 are reported unmaintained (RUSTSEC-2026-0370, -0371, -0372; not vulnerabilities): they were merged into zbus 6. `zbus-secret-service-keyring-store` 1.0.1, the latest release (checked on 2026-12-13), uses `secret-service` 5 and zbus 5. Only Linux builds contain them. The maintainer chose to ignore the advisories until the store moves to zbus 6 (ADR-0006, Checkpoint B). `deny.toml` ignores each only for the zbus crates that depend on it, until 2027-03-13; after that date `cargo deny` fails again (ADR-0020).
- Closed by: a release of the Linux store on zbus 6, adopted with the credential store tests passing in CI, and the three ignore entries removed.

### KI-23: On Windows, a deleted credential can come back if another program uses Credential Manager at that moment
- Area: secrets, Windows
- Since: 2026-12-13 (T2.4, secrets crate)
- Detail: Windows Credential Manager does not keep the order of calls made at the same time. Measured in T2.4: with four processes storing and deleting credentials at once, 1 to 5 of 30 deleted credentials per process were back 20 to 50 ms after the delete, and stayed. Noila makes its own calls one at a time, which removed the effect within one process (ADR-0020), but another program, or a second Noila instance, can still cause it. A secret that the user deleted can then stay in Credential Manager, where only the user's Windows account can read it, and the parts of a replaced long secret can stay behind. Since T2.5 the app keeps connection passwords and client keys there.
- Closed by: deletes that are checked and repeated, or a way to find and remove credentials that no saved connection uses, with a test that makes another process use Credential Manager at the same time.

### KI-24: Secrets saved in one store are not found when Noila uses the other
- Area: secrets
- Since: 2026-12-14 (T2.5, connection manager)
- Detail: Noila chooses where to keep secrets once per run: the operating system's credential store when it is available, otherwise the encrypted vault (ADR-0021). If the store is available in one run and not in another, for example on Linux when no Secret Service is running, the secrets saved in the other place are not found: the connection still says a password is saved, but the server refuses the connection without it. Nothing is deleted: the secrets are found again in a run that uses the same place.
- Closed by: recording in each connection which store holds its secrets, or moving secrets between the stores, with a test for each direction.

### KI-26: The vault's master password cannot be changed
- Area: secrets
- Since: 2026-12-14 (T2.5, connection manager)
- Detail: Where there is no credential store, Noila keeps passwords in a vault file encrypted with a master password (ADR-0020, ADR-0021). The app has no command to change that password, and a forgotten one cannot be recovered: the saved passwords must then be entered again after the vault file `secrets.vault` in the app data folder is removed by hand.
- Closed by: a "Change master password" action that re-encrypts the vault, with a test that the old password no longer opens it, and a way to start over with a new vault from the app.

### KI-27: Parts of the connection manager are not tested in the running app
- Area: testing
- Since: 2026-12-14 (T2.5, connection manager)
- Detail: The connection list and its dialogs are covered by component tests with a mocked IPC layer, and the commands by unit tests (ADR-0021). The running app was started once and created its database tables, but nothing was clicked in it: the agent's shell runs elevated, so the window it starts cannot be controlled, and a build started through File Explorer would move the maintainer's real app database to the new schema, which the installed v0.1.1 cannot open (KI-9). Not seen yet: the native file dialogs, the master-password prompt, "Test connection" against a server, the context menus under the Content Security Policy, and the layout of the dialog. Since T2.6b (ADR-0023) also: the SSH section, the key file dialog that starts in `~/.ssh`, the host key prompt and its focus, and "Test connection" through a tunnel. The driver through a tunnel is tested against containers (`int_ssh_tunnel`), but not from the app. Since T2.8 (ADR-0025) a WebDriver smoke test drives a test build of the app: it opens a saved connection from the tree, opens a table's structure, and shows its DDL from the context menu. That covers the tree, the tabs and one context menu under the Content Security Policy, with a connection written into the test's own app database; the dialogs, the prompts and SSH are still not seen in the running app. Since T2.10, parts 6 and 7 of `docs/manual-tests/v0.2.md` check them in the installed v0.2.0. At Checkpoint D (2026-12-24) these passed there: "Test connection" with TLS, a client certificate and an SSH tunnel, the file dialogs, the host key prompt and its refusal of a changed key, and the "Reconnect" menu. Still not seen in the running app: the master-password prompt, which Windows never needs, groups, clone and delete by the keyboard, and the dialog's layout and focus order (steps 6.4, 6.5 and 6.7 to 6.10, which were not run).
- Closed by: a run of those steps, or WebDriver tests of them.

### KI-28: SSH tunnels support only password and key logins, and only OpenSSH 10 is tested
- Area: SSH
- Since: 2026-12-14 (T2.6a, SSH tunnels)
- Detail: `crates/ssh` logs in with a password or a private key (ADR-0022). It cannot:
  - log in through an SSH agent (Pageant, `ssh-agent`);
  - log in with keyboard-interactive authentication, so servers that ask for a one-time code cannot be used;
  - use jump hosts;
  - use host certificates: a server with `@cert-authority` lines is asked about like any unknown host.

  The integration tests ran only against OpenSSH 10.x in a container on the maintainer's machine. Not tested: Dropbear, older OpenSSH releases, the OpenSSH server of Windows, PuTTY keys, RSA signatures with SHA-1, and IPv6 servers. The password is handed to the SSH library as a plain string, which is not zeroed when it is freed. Since T2.6b the app uses the crate for "Test connection" (ADR-0023). The passphrase of an encrypted key must be saved with the connection: Noila does not ask for it when it connects, so a key saved without it fails with "The private key is encrypted".
- Closed by: an ADR and integration tests for each login method that is added (agent, keyboard-interactive); tests against the servers listed above; and the password kept in zeroing memory up to the library, if the library allows it.

### KI-29: Recorded SSH host keys can be changed only by editing `known_hosts` by hand
- Area: SSH
- Since: 2026-12-14 (T2.6b, SSH in the app)
- Detail: When an SSH server's host key has changed, Noila blocks the connection and names the new fingerprint and the file and line of the old key (ADR-0022, ADR-0023). If the change is expected, for example after the server was reinstalled, the old line must be removed by hand: from `known_hosts` in Noila's app data folder, or from the user's `~/.ssh/known_hosts`. The app cannot list, remove or replace the host keys it has recorded.
- Closed by: a list of the app's recorded host keys with a way to remove one, and, after a changed-key warning, a replace action that asks for confirmation; with component and unit tests.

### KI-30: MariaDB sequences and packages are not listed
- Area: metadata
- Since: 2026-12-14 (T2.7, metadata)
- Detail: The metadata operations know six kinds of objects: tables, views, procedures, functions, triggers and events (ADR-0024). MariaDB also has sequences, which `information_schema.TABLES` lists as `SEQUENCE`, and packages, which `information_schema.ROUTINES` lists as `PACKAGE` and `PACKAGE BODY`. Noila lists neither, so the object tree will not show them. A table with history (`WITH SYSTEM VERSIONING`) is listed as a table, and the session's own temporary tables, which MariaDB 11.2 and later lists as `TEMPORARY`, are not listed.
- Closed by: a sequence kind, designed together with PostgreSQL's sequences (Phase 7), and a package kind if a task needs it; with integration tests on MariaDB.

### KI-31: Metadata is not tested with case-insensitive table names
- Area: metadata, servers
- Since: 2026-12-14 (T2.7, metadata)
- Detail: The test servers run on Linux with `lower_case_table_names = 0`, so database and table names are case-sensitive. Servers on Windows and macOS use 1 or 2 by default; there a name asked for in another case may be found by `SHOW CREATE` but not by the `information_schema` queries, or the other way round. Not tested either: servers outside the matrix (MySQL 9.x, MariaDB 10.6 and 11.4), and schemas with thousands of tables, whose listing time was not measured.
- Closed by: integration tests on a server with `lower_case_table_names = 1`, and a measurement of a large schema in `docs/perf.md`.

### KI-32: Some binary column defaults are reported wrongly by the servers, and break "show DDL" on MariaDB 10.11
- Area: metadata, servers
- Since: 2026-12-14 (T2.7, metadata)
- Detail: Noila reads column defaults from `information_schema.COLUMNS`, and writes the default of a BINARY, VARBINARY or BLOB column in hex, such as `0x7A7B` (ADR-0024). Some servers lose part of such a default before Noila sees it. For the test table `noila_meta.binary_defaults`, with the defaults `x'00ABCD'` and `x'ABCD'`:
  - MySQL 8.0.46 and 8.4.13 cut the first at its zero byte and report `0x`; the second is right;
  - MariaDB 10.11.20 reports both as text, with `?` for each byte that is not text: `0x003F3F` and `0x3F3F`;
  - MariaDB 11.8.10 reports both correctly.

  The DDL keeps these defaults on MySQL 8.0, MySQL 8.4 and MariaDB 11.8. MariaDB 10.11 writes the bytes themselves into its `CREATE TABLE` statement, which is then not UTF-8 text. For such a table Noila returns an error instead of the DDL: it does not replace the bytes, because a changed statement would create a different default. The tests check each of these results as it is (`tests/int_metadata.rs`, `binary_defaults`).
- Closed by: reading binary defaults from a source that keeps their bytes, and DDL as bytes or with such defaults written in hex; with the same integration tests then expecting the right values.

### KI-34: Open tabs are not kept when Noila restarts
- Area: workspace
- Since: 2026-12-14 (T2.8, object tree)
- Detail: The structure, DDL and data tabs that the tree opens (ADR-0025, ADR-0030) live only while Noila runs, with a data tab's sort, filters and page. After a restart the workspace is empty, and the tree's connections are closed again. Editing a connection keeps its tabs; they load again, with the new settings, when refreshed. Deleting a connection closes its tabs.
- Closed by: saving the open tabs in the app database and restoring them at start, with tests, with the SQL editor's tabs, which T4.1 restores, or after them.

### KI-35: The tree's filter searches only loaded names, and long lists are not virtualized
- Area: object tree, performance
- Since: 2026-12-14 (T2.8, object tree)
- Detail: The filter above the tree matches the databases and objects that are already loaded (ADR-0025). It does not open connections or load folders, so an object in a folder that was never expanded is not found. Every visible row is rendered: a database with thousands of tables renders thousands of rows. This was not measured; MASTER.md §11.5 sets no time budget for the tree.
- Closed by: a virtualized tree and a measurement with a large schema in `docs/perf.md` (T3.7 did not measure the tree); a search that also asks the server, if users need it.

### KI-36: The WebDriver smoke test does not cover every flow, and does not run on macOS or in CI on Windows
- Area: testing
- Since: 2026-12-14 (T2.8, object tree)
- Detail: `apps/desktop/src-tauri/tests/int_smoke.rs` opens a connection, a table's structure and its DDL (ADR-0025). Since T2.9 it also has the server end the app's connection, reconnects it, and quits the app by closing its window (ADR-0026); for that, the test build alone may close its window from the page. The dialogs for connections, groups and updates, and the other flows of the app, are tested only with a mocked IPC layer. It runs in `pnpm check:int`: on Windows where the maintainer runs it, and on Linux in CI. The Windows CI runners cannot run the Linux test containers, so CI does not run it on Windows. macOS has no WebDriver for its webview. On Windows it needs the Microsoft Edge WebDriver of the installed WebView2 Runtime's version: after the runtime updates itself, `pnpm check:int` fails at its "smoke app" step until `pnpm webdriver:setup` runs again. While it runs, the test build of the app has a DevTools port on `127.0.0.1`, which the release app never has. WebKitWebDriver 2.50 returns no text for an element with `overflow: hidden` that holds only text, so the test checks the tab titles by their text in the DOM (ADR-0025). The flows that it does not cover are checked by hand in the manual test scripts: since T2.10, `docs/manual-tests/v0.2.md`, and since T3.8, `docs/manual-tests/v0.3.md`. Since T3.2 to T3.6 the test also opens a table's rows, filters, sorts, edits and applies, begins and rolls back a transaction, copies a cell and opens the cell viewer. The test failed three times on Linux, until T2.10 found the cause in WebKitWebDriver (KI-39).
- Closed by: a macOS solution when Phase 2's macOS testing is planned, and more WebDriver flows with the tasks that add them.

### KI-37: A dropped connection is found only when Noila next uses it, and a silent drop only after 60 seconds
- Area: sessions
- Since: 2026-12-15 (T2.9, session manager)
- Detail: Noila sends nothing to a server in the background (ADR-0026). If the server or the network drops a connection, the tree finds out with its next request: at once when the connection was closed, as after a server restart or `KILL`, and after 60 seconds when the network loses the packets without a word, because each metadata request waits that long for an answer. The connection then shows "Connection lost", and nothing runs on it until Reconnect. A metadata request that a slow server answers after more than 60 seconds is treated as a drop too. Quitting Noila waits up to 3 seconds for the connections to close; a server or SSH tunnel that does not answer in that time sees an aborted connection.
- Closed by: an ADR that adds an optional keep-alive, or by user reports that the 60 seconds are too long or too short. Queries get their own time limits and cancellation in T4.4 (MASTER.md §7.4).

### KI-38: Uninstalling Noila leaves the saved passwords and keys in the credential store
- Area: secrets, installers
- Since: 2026-12-15 (T2.10, Phase 2 close)
- Detail: Noila keeps the passwords, client keys, and SSH passwords, keys and passphrases of saved connections in the system's credential store (ADR-0020, ADR-0021). The Windows uninstaller's "Delete the application data" removes the app database, and with it the connections, but not their entries in Windows Credential Manager, which stay readable by the user's Windows account. Removing the Linux packages, or the macOS app, leaves the Secret Service and Keychain entries in the same way. Deleting a connection in Noila removes its entries (with the exception of KI-23). `README.md` tells users to delete their connections before uninstalling, or to remove the entries whose names contain `dev.noiladb.noila`.
- Closed by: an uninstaller step, or a command in the app, that removes every secret Noila saved, with a test on each platform.

### KI-39: The WebDriver smoke test failed on Linux CI when two right-clicks became a double click
- Area: testing (flaky test)
- Since: 2026-12-15 (T2.9, in the CI of pull request #31)
- Detail: `int_smoke` failed in the job `check:int (ubuntu-22.04)` three times: in CI run 49451641935 on `fde1f86`, in run 49464765319 on `main` after #31 was merged (`d513dfc`), and in run 49483131088 on pull request #32. Each time, after Reconnect, the table `texts` was not listed at level 4 of the tree within 20 seconds, because the connection's row was collapsed. The event log that T2.10 added to the test showed why. WebKitWebDriver 2.50 sends the release of a right click as a release of the main button, so the page also sees a main-button click after each right-click. The test right-clicked the connection twice at its center, for "Refresh" and then for "Reconnect". When the two were less than the double-click time apart, the second became a double click of the main button (`dblclick`, detail 2), and a double click on a connection collapses it. Whether the gap was short enough depended on how fast the refresh and the `docker exec` query in between were. A real right-click sends no main-button events, so the app is not affected. Since T2.10 the test opens the second menu 40 pixels right of the first (`AppSession::context_click` takes the offset). Not explained: in T2.10, one of three local runs on Windows failed at the click on "Refresh" with "stale element reference": the menu item was replaced between being found and being clicked. A failed step prints the tree's rows and the page's events, so a repeat of that shows its cause.
- Closed by: 20 runs in a row of `int_smoke` passing on Linux CI with the fix, and the Windows "stale element reference" explained or not seen again in that time.

### KI-40: A result cut at the row limit is still read to its end from the server
- Area: SQL execution (MySQL driver)
- Since: 2026-12-16 (T3.1a)
- Detail: When a result set has more rows than the row limit, 1,000 by default, the driver passes the first rows on and then reads the rest from the server and drops it, so that the statement ends, its locks go, and the session can run the next command (ADR-0028). The server still sends every row. In `int_stream_memory`, `SELECT * FROM noila_fixture.big_rows` with 1,000,000 rows took 2.7 s on MySQL 8.4 and 3.2 s on MariaDB 11.8 with the default limit, in a debug build with the servers on the same machine (`docs/perf.md`); over a slow link or an SSH tunnel it takes longer. Since T3.3 the data tab is not affected: its SELECT has a LIMIT of one row more than its page, so the server sends at most that (ADR-0031).
- Closed by: for SQL that the user writes, stopping the statement with `KILL QUERY` once the limit is reached (T4.4, §7.4). Each with a test that a cut result ends early.

### KI-41: A failed receiver does not stop the rest of a batch
- Area: SQL execution (MySQL driver)
- Since: 2026-12-16 (T3.1a)
- Detail: When the receiver of a result fails, for example because its window was closed, the driver reads the rest of the batch and drops it, so that the session stays usable, and returns the receiver's error (ADR-0028). The server still runs every statement left in the batch: in `int_stream` the INSERT after a failed result runs. No UI runs a batch yet: the data tab runs one SELECT (T3.2).
- Closed by: stopping the running statement with `KILL QUERY` when the receiver fails (T4.4); an error ends a batch on the server, so the statements after it do not run. With a test.

### KI-42: A result set's warnings are unknown when a statement without a result set follows it in the batch
- Area: SQL execution (MySQL driver)
- Since: 2026-12-16 (T3.1a)
- Detail: `mysql_async` reads the reply of a batch's next statement before it reports the end of a result set, and when that statement has no result set, its OK packet replaces the end-of-rows packet that holds the result set's warnings. The driver then reports the warnings as unknown (`None`), with no other server values, rather than the next statement's (ADR-0028). In `SELECT 1/0; DO 1` the warning of the division is lost; in `SELECT 1/0; SELECT 2` and in a batch's last statement it is kept. For the same reason, when the statement after a result set fails, the receiver gets the error without the result set's end, so the error can look like the result set's; the server names the line only for syntax errors.
- Closed by: running a batch one statement at a time once statements are split (T4.2), or a `mysql_async` method that reads a result set's end before the next reply, with a test of `SELECT 1/0; DO 1`.

### KI-43: On MariaDB, JSON values arrive as text
- Area: SQL execution (MySQL driver), MariaDB
- Since: 2026-12-16 (T3.1a)
- Detail: MariaDB stores JSON as LONGTEXT and names the type only in its extended result metadata, which `mysql_async` does not request. A JSON column's values therefore arrive as text with the type `TEXT`, and MariaDB keeps the text as it was written, while MySQL returns `JSON` values in its normalized form (ADR-0028). `describe_table` also reports `longtext` on MariaDB (ADR-0024). Since T3.2 the data grid draws JSON and text alike, so it shows the same; only the column's type label reads `TEXT` (ADR-0030). Since T3.6 the cell viewer offers its JSON view for any text that is a JSON object or array, so also on MariaDB; copying as JSON writes such a value as a string there, and as JSON on MySQL (ADR-0034).
- Closed by: reading MariaDB's extended metadata, or telling JSON columns from the table's description, with a test on MariaDB.

### KI-46: SQL has no time limit and cannot be stopped yet
- Area: SQL execution (app)
- Since: 2026-12-16 (T3.1b)
- Detail: SQL runs on its tab session without the session manager's 60-second command timeout, because a statement may rightly take longer (ADR-0029). Until statements can be cancelled, a long statement keeps its session busy: the session's next command and closing the session wait for it, and quitting the app waits its 3 seconds and then exits. A session whose server stopped answering without closing the connection waits too. Since T3.2 the data tab's SELECT runs this way too (`browse_table`, ADR-0030): a table that the server is slow to read keeps its tab's session busy, and closing the tab closes the session only after the SELECT ends.
- Closed by: cancelling with `KILL QUERY` and statement timeouts (T4.4, §7.4), with the test that cancels `SELECT SLEEP(60)` on every server version, and closing a tab session that cancels its statement first.

### KI-47: Chunks are counted in rows, not in bytes
- Area: SQL execution (MySQL driver and app)
- Since: 2026-12-16 (T3.1b)
- Detail: A chunk holds 1,000 rows, whatever their size, and text travels whole: §7.3 shortens only binary values. A result whose rows hold large texts, such as LONGTEXT values of a megabyte each, makes chunks of a gigabyte in the driver, in the app and in the webview. The memory tests use rows of about 65 bytes of JSON (ADR-0028, ADR-0029). Measured in T3.7 (`docs/perf.md`): opening 1,000 rows with 64 KiB of text each, 66 MB in one chunk, took 1 s, and the app's and its webview's memory rose from 156 MB to 559 MB for a moment. Larger values were not tried.
- Closed by: ending a chunk at a size in bytes too, or shortening long text as binary is shortened, with a test of a large-text result. T3.6 did not change it: copying and the cell viewer use the whole text that the webview holds.

### KI-48: "Load more" runs the query again
- Area: SQL execution (app)
- Since: 2026-12-16 (T3.1b)
- Detail: "Load more" runs the same SELECT again and receives only the rows after those that the webview holds, as the maintainer chose on 2026-12-16 (ADR-0029). The server reads the held rows again, and the new rows do not continue the held ones exactly if the data changed in between or the query has no ORDER BY. Only SELECT statements that the app writes may load more. Since T3.3 the data tab pages with LIMIT and OFFSET in the order of the table's key instead (ADR-0031), so no UI uses "load more" now.
- Closed by: Phase 4 deciding how the SQL editor's results load more, with a test.

### KI-50: Going to a row of a large result is not offered yet
- Area: data grid
- Since: 2026-12-16 (T3.2)
- Detail: ADR-0005 found that Glide's `scrollTo` lands short past 33,554,432 px of grid height (6,640 rows short at row 500,000 of 1,000,000), and asks for scrollTop to be set proportionally there. Nothing goes to a row yet, so the workaround is not written and the test at rows 500,000 and 999,999 of 1,000,000 has not run (ADR-0030). Since T3.3 the data tab holds one page of at most 5,000 rows, 150,000 px, far below the limit (ADR-0031); a grid of more than 1,118,481 rows of 30 px would reach it.
- Closed by: the first grid that can hold that many rows, or a "go to row", with the workaround and the test. T3.7 did not need it: its benchmark goes through the 1,000,000 rows in pages of 5,000.

### KI-51: Column widths and order are not kept
- Area: data grid
- Since: 2026-12-16 (T3.2)
- Detail: Resized and moved columns stay so while the grid shows the same columns. They start again after a Refresh that returns other columns, and when Noila restarts, with the tabs themselves (KI-34).
- Closed by: keeping each table's column layout in the app database, with the tabs (KI-34), with a test.

### KI-52: The status bar does not show the session time zone
- Area: workspace
- Since: 2026-12-16 (T3.2)
- Detail: MASTER.md §7.5 asks for the session time zone in the status bar. The status bar still shows "Not connected" (T1.3). The data tab shows the time zone of its session in its own status line, and labels TIMESTAMP columns with it (ADR-0030).
- Closed by: a status bar that shows the selected tab's server, version and session time zone, with a test.

### KI-53: The data grid is a pre-release, with one peer dependency overridden
- Area: dependencies (data grid)
- Since: 2026-12-16 (T3.2)
- Detail: `@glideapps/glide-data-grid` is pinned at 6.0.4-alpha24, a pre-release; there was still no stable 6.0.4 on 2026-12-16 (ADR-0005, ADR-0030). It declares `marked` ^16.0.10 as a peer, and the app has `marked` 18, which `pnpm-workspace.yaml` allows. Glide uses `marked` only for Markdown cells and their editor, which Noila never creates; nothing tests Glide's Markdown code with `marked` 18.
- Closed by: a stable Glide release that supports React 19 and passes the license check, adopted with `pnpm check` and `pnpm check:int`; or Glide's peer range including `marked` 18.

### KI-54: The data tab does not count a table's rows
- Area: data tab
- Since: 2026-12-16 (T3.3)
- Detail: The data tab shows which rows a page holds, such as "Rows 1,001–2,000", and enables Next when the page came with one row more than it shows (ADR-0031). It does not say how many rows the table has, or how many match the filters, because `COUNT(*)` reads the whole table on InnoDB.
- Closed by: a count on request, with the filters, and an estimate from the table's statistics, with tests.

### KI-55: The data tab sorts by one column
- Area: data tab
- Since: 2026-12-16 (T3.3)
- Detail: A header click, and the filter panel, sort by one column. Rust's browse takes several sort keys (ADR-0031), but the UI offers one.
- Closed by: sorting by more columns (Shift and a header click, and more keys in the panel), with tests.

### KI-56: Pages of a view or of a table without a key can repeat or miss rows
- Area: data tab
- Since: 2026-12-16 (T3.3)
- Detail: The rows of a page follow the sort keys and then the table's key: its primary key, or a unique key of NOT NULL columns, so each row is on exactly one page (ADR-0031). A view has no key, and neither has a table like `noila_fixture.no_primary_key`; their pages are in the order that the server chooses, which may change between pages, so a row may show on two pages or on none, mostly where rows tie on the sort.
- Closed by: a stable order for them, such as all columns after the sort keys, measured on large views first, with an integration test.

### KI-57: The SQL condition cannot hold a semicolon, a backslash or a comment
- Area: data tab
- Since: 2026-12-16 (T3.3)
- Detail: The data tab's SQL condition is checked before it runs, so that it stays one condition of one SELECT (ADR-0031): a semicolon and a backslash are refused anywhere, even inside a string, and comments outside strings. Text with a backslash can be searched with a filter, whose literal is always safe.
- Closed by: checking strings with the session's SQL mode, read with each page, or a parser that knows it, with tests in both modes.

### KI-58: Each page reads the table's key first
- Area: data tab (performance)
- Since: 2026-12-16 (T3.3)
- Detail: Before each page, `browse_table` describes the table on the tab session to find its key (ADR-0031): one more round trip and the metadata queries of `describe_table` for each page. Over a slow link or an SSH tunnel each page waits for them.
- Measured in T3.7 (`docs/perf.md`): with a local server, a page of 5,000 rows is drawn 38 ms after the click, the key's query included, so it does not matter there. A slow link was not measured.
- Closed by: keeping the key with the tab until Refresh, if a measurement over a slow link shows that it matters, with a test.

### KI-59: Spatial and VECTOR values, and long binary values, cannot be edited
- Area: data tab (editing)
- Since: 2026-12-16 (T3.4; narrowed in T3.6)
- Detail: Since T3.6 BINARY, VARBINARY and BLOB values of up to 64 KiB are edited as hex digits in the cell viewer, and BIT values as their digits (ADR-0034). Geometry and VECTOR columns, longer binary values (up to 16 MiB they can be set to NULL), and generated columns are read-only. A row whose key is a binary value longer than the 64-byte preview cannot be changed or deleted, and the data tab says so.
- Closed by: editing geometry as WKT with its SRID, loading a long value from a file, and reading long keys whole, with tests.
### KI-60: A concurrent change of a FLOAT, JSON or spatial value is not detected
- Area: data tab (editing)
- Since: 2026-12-16 (T3.4)
- Detail: An update finds its row by the key and by the values that the user saw in the columns that it changes, so that another session's change is not overwritten (ADR-0032). FLOAT, JSON and geometry values are left out of that comparison, because their text in the grid does not compare equal to the stored value. If another session changed such a value since the page was read, Apply overwrites it. A table whose key is such a column is read-only.
- Closed by: comparing them by their stored form (the full value, fetched with the page), with an integration test of the concurrent change.

### KI-61: A concurrent change that the collation counts as equal is not detected
- Area: data tab (editing)
- Since: 2026-12-16 (T3.4)
- Detail: The values that the user saw are compared with `<=>`, in the column's collation (ADR-0032). In a case-insensitive collation, such as MySQL's default `utf8mb4_0900_ai_ci`, a change by another session from "abc" to "ABC", or one that only adds trailing spaces in a PAD SPACE collation, compares equal, and Apply overwrites it.
- Closed by: comparing with a binary collation where the column's character set allows it, with an integration test.

### KI-62: Quitting the app or closing a connection with staged edits or an open transaction does not ask
- Area: data tab (editing)
- Since: 2026-12-16 (T3.4)
- Detail: Closing a data tab with staged edits asks first (MASTER.md §7.2, ADR-0032). Closing the window quits the app, and deleting a connection closes its tabs, without asking; their staged edits are lost. Nothing is written, because nothing was applied. Since T3.5 the same goes for a manual transaction (ADR-0033): quitting, disconnecting or deleting the connection closes its session without asking, and the server rolls it back, so what was not committed is lost. After disconnecting, the tab says that the transaction ended.
- Closed by: asking before the window closes and before a connection with such tabs is closed or deleted, with tests.

### KI-63: Staged edits lock the page
- Area: data tab (editing)
- Since: 2026-12-16 (T3.4)
- Detail: Edits are kept for the page that they were made on (ADR-0032). While any are staged, the sort, the filters, the page size, the pages and Refresh are disabled, and the toolbar says to apply or discard them first.
- Closed by: keeping edits by row key across pages, if users ask for it, with tests.

### KI-65: Changes to tables without transactions cannot be rolled back
- Area: data tab (editing, transactions)
- Since: 2026-12-24 (T3.5; Apply since T3.4)
- Detail: Tables of engines without transactions, such as MyISAM, save each change at once. On them, Rollback does not undo what a manual transaction applied (ADR-0033), and an Apply that fails half-way leaves its earlier statements saved, although the tab says that nothing was saved (ADR-0032). This follows from how these engines work; it has not been tested. InnoDB, the default engine of all supported servers, is not affected.
- Closed by: reading the table's engine and saying so before the first edit, with an integration test on a MyISAM table.

### KI-66: A long binary value of a table without a key cannot be copied or shown whole
- Area: data tab (copying, cell viewer)
- Since: 2026-12-24 (T3.6)
- Detail: The webview holds the first 64 bytes of a binary value or geometry, and Rust reads the rest by the row's key (ADR-0034). In a view, in a table without a primary key or a unique key of NOT NULL columns, and for a row with a key longer than the preview, the rest cannot be read: the cell viewer shows the first bytes and says so, and a copy that includes such a value copies nothing and says why. The same happens over the limits: 16 MiB for a value in the viewer, and 64 MiB of such values in one copy.
- Closed by: the export wizard (T8.1), which streams a table from the server, or reading the value by the page's own query, with tests.

### KI-67: The performance budgets are measured on one fast workstation only
- Area: performance
- Since: 2026-12-24 (T3.7)
- Detail: MASTER.md §11.5 asks for a cold start under 2 s on a mid-range Windows laptop. The start took 0.5 s, but on a workstation with 24 cores and an NVMe disk, and with the program's files already in Windows' memory (`docs/perf.md`). A laptop, and a start after a restart of Windows, were not measured. Scrolling was measured by setting the scroll position, not with a mouse wheel or a touchpad. The budget of 250 MB of idle memory does not say how to count: the private working set is 92 MB, but the sum of the working sets, which counts memory that the processes share once for each of them, is 387 MB.
- Closed by: `pnpm perf`, or a start timed by hand, on a mid-range laptop after a restart, and the maintainer's decision on which measure of memory the budget means.

### KI-68: Pages far into a large table load more slowly
- Area: data tab (performance)
- Since: 2026-12-24 (T3.7; the pages since T3.3)
- Detail: A page is read with `LIMIT … OFFSET …` (ADR-0031), so the server reads and drops every row before it. In a table of 1,000,000 short rows sorted by its key, with a local server, the last pages of 5,000 rows took about 105 ms and the first ones 37 ms (`docs/perf.md`). Larger tables, wider rows and a sort without an index will be slower; this was not measured.
- Closed by: reading the next page from the last row's key where the sort allows it, with a test, if users meet it.
