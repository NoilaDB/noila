# Changelog

All notable changes to Noila are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html). Versions stay below 1.0.0 until the first stable release.

Every user-visible change updates the `[Unreleased]` section in the same commit. Each released version has a "Known issues" section, copied from `KNOWN_ISSUES.md` at release time. Features that were not verified are marked "experimental".

## [Unreleased]

### Added

- A desktop application window titled "Noila", built with Tauri 2 and React. It has no database features yet.
- The window layout: a sidebar for connections, a workspace for tabs, an AI panel that can be hidden, and a status bar with the app version. Each area shows an empty state until its feature arrives.
- Light, dark and system themes, chosen from the status bar. The choice, the panel widths and whether the AI panel is open are remembered.
- The window remembers its size and position between runs.
- Noila creates its own database file, `noila.sqlite3`, in the app data folder (for example `%APPDATA%/dev.noiladb.noila` on Windows). It will hold settings, saved connections without their passwords, and history.
- The window no longer behaves like a browser page: reload, back and forward, zoom, print, the browser's context menu and dropping a file on the window are turned off.
- A log file, `noila.log`, in the app's log folder (for example `%LOCALAPPDATA%/dev.noiladb.noila/logs` on Windows). Passwords, tokens and keys are removed from each line before it is written. A new file is started after 5 MB, and at most five log files are kept.
- A help menu in the status bar with "Open log folder", which shows the log folder in the file manager. Checked on Windows 11; experimental on Linux and macOS, where it is not tested yet (KI-11).
- Installers, built for each release: a Windows setup program that installs for the current user only and installs Microsoft's WebView2 Runtime if it is missing; .deb and .rpm packages for Linux, which use the WebKitGTK of the system; a universal .dmg for macOS. The Linux and macOS installers are experimental and not tested yet (KI-15). The installers are not code-signed (KI-14). Each release lists the SHA-256 checksums of its files, and its update files carry signatures for the in-app updater. No release has been published yet.
- In-app updates. Noila checks for a new version 10 seconds after it starts and once a day while it runs, and the help menu has "Check for updates…" and "Check for updates automatically", which is on unless you turn it off. When a newer version exists, an "Update available" button appears in the status bar, and the update dialog shows the version, the release date and the release notes. Nothing is downloaded until you click "Install and restart". An update whose signature does not verify against Noila's public key is not installed, and the failure is written to the log. Installing an update is experimental: it is first tested with the first two releases (Checkpoint C), and not yet on Linux (KI-15).
- Release notes are shown without raw HTML or images, and their https links open in your web browser.
- Installation instructions in `README.md`: the files for each system, the steps past the Windows SmartScreen and macOS Gatekeeper warnings, how to check a download against `SHA256SUMS.txt`, how to turn off the update check, and how to uninstall. `CODE_SIGNING_POLICY.md` describes how releases are built and approved, and what Noila sends over the network.

[Unreleased]: https://github.com/noiladb/noila/commits/main
