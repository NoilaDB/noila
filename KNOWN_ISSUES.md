# Known issues

This file lists known bugs, limitations, untested platforms and server versions, flaky tests and performance gaps. An entry is removed only by a linked fix. At each release, the current list is copied into that version's section of `CHANGELOG.md`.

Last reviewed: 2026-12-04 (T1.1, pre-alpha).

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

### KI-3: `pnpm check` does not run every planned check yet
- Area: development tooling
- Since: 2026-12-04 (T1.1)
- Detail: `pnpm check` runs the rustfmt check, clippy, `cargo test` and the TypeScript type check. ESLint, Prettier, Vitest, `cargo deny` and the JS license check are not wired in yet, so the licenses of transitive dependencies and the OpenSSL and native-tls bans are not checked automatically.
- Closed by: T1.2 (tooling).

### KI-4: Enforcement of the Content Security Policy is not tested
- Area: security (webview)
- Since: 2026-12-04 (T1.1)
- Detail: `tauri.conf.json` sets a strict CSP (ADR-0008), and the app renders under it. No test has yet shown that the webview actually blocks what the policy forbids, such as `eval` or injected inline scripts. An attempt through the WebView2 DevTools port did not work.
- Closed by: an automated test that proves a forbidden script is blocked, at the latest in the security review of T6.4.
