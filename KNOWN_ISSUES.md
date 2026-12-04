# Known issues

This file lists known bugs, limitations, untested platforms and server versions, flaky tests and performance gaps. An entry is removed only by a linked fix. At each release, the current list is copied into that version's section of `CHANGELOG.md`.

Last reviewed: 2026-12-04 (T1.2, pre-alpha).

## Open

### KI-1: The application is an empty window
- Area: whole product
- Since: 2026-12-04 (updated in T1.1)
- Detail: Since T1.1 the application opens one window titled "Noila", with no features. It does not follow the system theme yet (T1.3). It runs only from source with `pnpm tauri dev`; there is no installer (T1.8) and no release.
- Closed by: the first release (v0.1.0), which replaces this entry with its own list of tested and untested platforms.

### KI-2: No platform or database server version has been tested
- Area: platforms and servers
- Since: 2026-12-04
- Detail: Untested: Windows 11, Windows 10, Linux (Ubuntu, Fedora), macOS; MySQL 8.0 and 8.4; MariaDB 10.11 and 11.x; PostgreSQL 14 to 17. Development builds have run only on the maintainer's Windows 11 machine (T1.1); Linux and macOS have not been built.
- Closed by: per-platform and per-server entries as each phase is tested. Results are recorded in the manual test reports in `docs/manual-tests/` and in `README.md`.

### KI-4: Enforcement of the Content Security Policy is not tested
- Area: security (webview)
- Since: 2026-12-04 (T1.1)
- Detail: `tauri.conf.json` sets a strict CSP (ADR-0008), and the app renders under it. No test has yet shown that the webview actually blocks what the policy forbids, such as `eval` or injected inline scripts. An attempt through the WebView2 DevTools port did not work.
- Closed by: an automated test that proves a forbidden script is blocked, at the latest in the security review of T6.4.

### KI-5: On Linux, the app cannot follow the system color scheme by itself
- Area: platform (Linux)
- Since: 2026-12-04 (T1.2)
- Detail: Tauri's `dbus` feature is off, because it links the system libdbus, which `deny.toml` bans (ADR-0009). Without it, the window does not pick up the desktop's light or dark setting on Linux. The app has no theme feature yet.
- Closed by: T1.3 (light, dark and system theme), which needs another way to read the setting on Linux, for example a pure-Rust D-Bus client.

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
