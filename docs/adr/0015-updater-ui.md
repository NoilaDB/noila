# ADR-0015: In-app updater: commands, version rule, dialog, release notes, links
- Status: accepted
- Date: 2026-12-07

## Context

T1.9 (MASTER.md §13): "Behavior from §9.2; update dialog with sanitized Markdown notes; settings toggle. AC: unit tests for version comparison and the failed-signature path; end-to-end proof is Checkpoint C."

Rules that apply:
- §9.2 and ADR-0003: check shortly after start-up and once a day, which the user can turn off, plus a manual "Check for updates"; show the version, the date and the Markdown release notes; install only after the user clicks; a failed signature check aborts and is logged; no rollback, no delta updates.
- §7.6: typed commands with `{ code, message, detail? }` errors; least-privilege capabilities; no network access from the webview; Markdown shown in the UI is sanitized, with no raw HTML, and its links open in the system browser.
- ADR-0006: one TLS stack, rustls with `ring`; the app installs the provider at start-up and a test checks it; the first task that adds a TLS crate bans `aws-lc-rs` and `aws-lc-sys`.
- ADR-0014, Consequences: `latest.json` points at GitHub API asset URLs, and its `notes` were empty. T1.9 was to look at both, and at whether .deb and .rpm installs can update themselves (KI-15).

The plugin is tauri-plugin-updater 2.14.1 with its default features (`rustls-tls`, `system-proxy`, `zip`), as ADR-0006 already chose. Its source was read for the decisions below.

## Options considered

**How the webview reaches the updater**
- **The plugin's JavaScript API with the `updater:default` permission.** Its `check` takes options from the caller, among them headers, a proxy, a target and `allowDowngrades`, so a compromised webview could ask for a downgrade. Its errors are strings, not command errors.
- **Noila's own commands in `updater.rs`** (chosen). The webview gets no `updater:` permission. Four commands, typed with tauri-specta like the others (ADR-0007): `check_for_update`, `install_update`, `get_update_settings`, `set_update_check_automatically`. The version rule, the timeouts and the error codes stay in Rust. `install_update` takes no arguments: it installs the update that the last check found and kept in Rust state.

**Which release is an update**
- **The plugin's default**: `release.version > current` with the `semver` crate's ordering, which also orders build metadata, and which offers a pre-release to a stable version.
- **Noila's rule, `updater::is_update`** (chosen): newer by semantic-version precedence (`cmp_precedence`, which ignores build metadata); equal and older versions are never offered, so a manifest cannot downgrade the app; a pre-release is offered only to a pre-release, because there is no beta channel (MASTER.md §4). GitHub's "latest release" is never a pre-release, so the last rule only matters if that changes.

**Binding the signature to the version** (`requireSignedVersion`)
- Off (the plugin's default): a signature without a version is accepted, so a manifest could pair a new version number with an older, validly signed package.
- **On** (chosen). The Tauri CLI 2.13 writes `version:<v>` into each signature's trusted comment; the test pre-releases of T1.8 have it. No release has been published, so no older unversioned signature needs to stay valid.

**Windows install mode**
- **`passive`** (chosen, also the plugin's default, now written in `tauri.conf.json`): the NSIS installer shows only a progress bar, asks nothing, and starts Noila again (`/P /R`). `basicUi` would ask the user to click through the installer; `quiet` shows nothing at all, so a slow install would look like a crash.

**Rendering the release notes**
- **`marked` to HTML, cleaned with DOMPurify, shown with `dangerouslySetInnerHTML`.** HTML from untrusted input reaches the DOM, which §7.6 rules out.
- **`react-markdown`** (remark and unified): safe by default, but about fifty packages for one dialog.
- **`marked`'s lexer and Noila's own renderer to React elements** (chosen). `marked` 18.4.0 (MIT, no dependencies) only splits the text into tokens; `src/markdown/Markdown.tsx` turns each token into an element. Raw HTML is shown as text, images as their alternative text (nothing is loaded), character references are decoded in text but not in code, and an https link is a button that calls `open_external_link`; other links are text. There is no `<a href>`, so a click cannot navigate the webview. The same component can render AI output later.

**Opening links in the system browser**
- **`tauri-plugin-opener`**: on Linux it depends on zbus 5, which `cargo deny` reports as unmaintained (ADR-0012), and it would give the webview a general opener.
- **A command of Noila's, `open_external_link`** (chosen), in `links.rs`. It accepts only `https` URLs with a host and without a user name or password, and logs only the host. Windows starts `explorer.exe` with the quoted URL, like "Open log folder" (ADR-0012); Linux and macOS use the `open` crate. The shared launch code moved to `launch.rs`.

**Where the daily check runs**
- A Rust background task, which would have to notify the UI.
- **Timers in the UI** (chosen): `useAutomaticUpdateChecks` in the status bar checks 10 seconds after start-up, and every 24 hours while Noila runs, while the setting is on. The time of the last check is not stored, so each start checks once. A background check is silent: it shows an "Update available" button in the status bar when it finds an update, and leaves failures to the log. It is skipped while another check or an install runs or the dialog is open, and its answer is dropped if the user started something else in the meantime.

**The setting**
- **The app database** (chosen), key `updater.check_automatically`, read and written by the two settings commands; unset means on (§9.2, §7.7). Not the webview's localStorage, which holds only UI preferences (ADR-0010).
- **The toggle is a checkbox item in the help menu**, next to "Check for updates…": there is no settings screen yet.

**Release notes in `latest.json`**
- **The draft job passes the version's `CHANGELOG.md` section to the build jobs, which give it to tauri-action as `releaseBody`** (chosen). With `releaseId` set, tauri-action uses `releaseBody` only for `notes`. The job output uses a random delimiter. The `checksums` job writes the notes again from `CHANGELOG.md` at the tag and fails if `notes` in `latest.json` is empty or different (`checkUpdaterManifest`, compared without surrounding white space, because tauri-action trims its inputs).

**GitHub API asset URLs in `latest.json`** (ADR-0014)
- Kept. tauri-action writes `https://api.github.com/repos/<repo>/releases/assets/<id>` because a draft's download URLs contain a temporary `untagged-…` tag that changes when the release is published. The plugin downloads with `Accept: application/octet-stream`, which this URL needs.
- Only the download uses the API, once per installed update. GitHub allows 60 unauthenticated API requests per hour per IP address, so many users behind one address installing at the same time could see "The update could not be downloaded" and try again later. The check itself reads `releases/latest/download/latest.json`, which is not an API request.

**Network limits**
- 30 seconds to connect and 60 seconds without data before a request fails. No limit on the whole download, which may be slow.

**Linux .deb and .rpm installs** (KI-15)
- The plugin can install both: the bundler marks each binary with its package type, and the updater picks `linux-x86_64-deb` or `linux-x86_64-rpm` from `latest.json`, then runs `dpkg -i` or `rpm -U` through `pkexec`, then a password prompt from `zenity` or `kdialog` piped to `sudo`, then `sudo`. The password stays inside the plugin. Noila restarts itself after the install. Not tested: there is no Linux desktop to test on (KI-15 stays open).

**macOS installs**
- The plugin replaces `Noila.app` with the new bundle. When the user cannot write to the app's folder, it runs `do shell script … with administrator privileges` through AppleScript (the `osakit` crate, MIT or Apache-2.0), so macOS asks for an administrator password; the current app is deleted only once the new one is in place. Not tested: macOS is best effort (MASTER.md §9.1, KI-15).

## Decision

1. The webview reaches the updater only through Noila's four commands; no `updater:` permission is granted. The commands, `open_external_link` and their permissions are in `ipc.rs`, `build.rs` and `capabilities/main.json`.
2. `is_update` decides which release is an update; `requireSignedVersion` is on; the Windows install mode is `passive`.
3. A failed step returns a command error: `UPDATE_CHECK_FAILED`, `UPDATE_DOWNLOAD_FAILED`, `UPDATE_INSTALL_FAILED`, `UPDATE_NONE_PENDING`, and `UPDATE_SIGNATURE_INVALID` for any signature or signed-version error. Each is logged at error level as `update <step> failed (<code>): <detail>`, with the detail redacted (ADR-0012). A package that fails its check is never handed to the installer; the plugin's `install` also verifies again.
4. Before installing, Noila saves the window state, because the Windows installer's exit skips the plugin's save on exit. The install runs on a blocking thread, because the installers can wait for the user.
5. `src/markdown/Markdown.tsx` renders untrusted Markdown without raw HTML; links go through `open_external_link`.
6. `tls::install_crypto_provider` runs first in `main`; `deny.toml` bans `aws-lc-rs` and `aws-lc-sys` (ADR-0006).
7. The update dialog is a native modal `<dialog>`: a library modal would inject a `<style>` element to lock scrolling, which the CSP blocks (ADR-0010).
8. Tests that check log lines register a logger for their own thread (`test_support.rs`): the `log` crate allows one global logger per process, and tests run in parallel. The log redaction test of T1.5 uses the same mechanism, with the same assertions.

## Consequences

- Every release must be signed by a Tauri CLI that records the version. The release pipeline uses the CLI from the lockfile, which does.
- The plugin's minor releases may change reqwest, which `configure` uses for the timeouts; the plugin is pinned exactly.
- The binary now asks for more system libraries, all part of the operating system (R5): on Windows `ws2_32.dll` (sockets), `crypt32.dll` (certificate verification by rustls-platform-verifier) and `bcrypt.dll` (`ring`'s random numbers through getrandom 0.2); on macOS the Security and SystemConfiguration frameworks (certificate verification, and the system proxy settings of reqwest's `system-proxy` feature) and OSAKit (the plugin's install step, below). They are listed in `docs/runtime-deps.md`. The runtime-dependency gate of the pull request's dry runs found them: first the three Windows DLLs, then OSAKit on macOS, where the two other frameworks, read in the crates' link attributes, were confirmed.
- A user who turns the automatic check off still sees no reminder; the manual check is always in the help menu.
- `open_external_link` lets the webview open any https URL in the browser. That is the minimum §7.6 needs; it cannot run programs or open files.
- The update dialog and the status-bar indicator are in English only until T10.3.

## What was verified, and what was not

Verified, on Windows 11 with `pnpm check` (all ten steps pass):
- **Version rule**: unit tests for newer, equal and older versions, build metadata and pre-releases (`updater::tests`).
- **Failed-signature path**, end to end through the plugin against a local HTTP server, with a throwaway key pair made for the tests (its private key was deleted; only the public key and signatures are in the test): a correctly signed package downloads and verifies; a tampered package, a package signed by another key, a package signed for another version and a package signed without a version are each refused with `UPDATE_SIGNATURE_INVALID`, logged once at error level, and refused again by the plugin's `install`. An older release is not offered; an unreachable endpoint is `UPDATE_CHECK_FAILED`.
- **The shipped configuration**: the endpoint, the public key (key ID `534ADD5776746771`), `requireSignedVersion: true` and the `passive` install mode, with none of the plugin's `dangerous…` options.
- **TLS**: the `ring` provider is the process default after start-up; `cargo tree --target all` shows no `aws-lc-rs`; `cargo deny` passes with the new bans.
- **Links**: only https URLs without credentials are accepted (unit tests).
- **UI**: component tests for the Markdown renderer (raw HTML, scripts, images, event handlers, link schemes), the dialog in each phase, the help menu items and the timers of the automatic check (fake timers).
- **`latest.json` notes**: `checkUpdaterManifest` tests for empty, missing, different and padded notes.
- **In the running app**: the release build (`pnpm tauri build --no-bundle`), started through File Explorer, made its automatic check 10.7 seconds after start-up. Its log has the plugin's line "update endpoint did not respond with a successful status code" and `ERROR noila::updater: update check failed (UPDATE_CHECK_FAILED): Could not fetch a valid release JSON from the remote`: the webview was allowed to call `get_update_settings` and `check_for_update`, the TLS connection to GitHub worked with the `ring` provider, and the endpoint answered with an error status because no release exists yet.

Not verified, with the step that proves it:
- The help-menu items, the dialog and the status-bar indicator in the running app: the screen locked before they were clicked, so they are covered only by component tests. The maintainer's visual check, or Checkpoint C.
- Installing an update, on any platform, and the release notes in a real `latest.json`: Checkpoint C (v0.1.0, then v0.1.1, on Windows).
- The `releaseBody` change in the release workflow, which only a tag run exercises: the next release run (a test pre-release or v0.1.0); the `checksums` job fails if the notes are missing.
- Self-update of .deb and .rpm installs, and opening links on Linux and macOS (KI-15).
- Opening a link from the release notes on Windows (`explorer.exe` with a quoted URL): Checkpoint C, whose release notes have links.
