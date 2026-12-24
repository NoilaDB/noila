# Noila DB

Open-source desktop database client with a safe, multi-provider AI assistant. Works with MySQL and MariaDB; PostgreSQL next.

**Status: pre-alpha.** Version 0.3 connects to MySQL 8.0 and 8.4 and MariaDB 10.11 and 11.8, with TLS and through SSH tunnels, and shows each server's databases and objects in a tree. A table's rows open in a data grid, where you can sort, filter, edit and copy them, and save your edits in one transaction. You cannot write your own SQL yet: the SQL editor comes in v0.4. Linux and macOS are not tested yet (KI-2, KI-15). See [Install](#install) and [Saved connections](#saved-connections).

## What Noila is built to be

- **One native desktop app.** It runs on Windows 11 first, then Linux, then macOS. There is no web version, no account and no cloud sync.
- **One installer per operating system.** Nothing else to install: no Docker, no database client libraries, no runtimes.
- **Database work.** Connections over TLS and SSH tunnels, an object tree, a data grid with staged edits applied in one transaction, and a SQL editor with cancel, timeouts and EXPLAIN.
- **An optional AI assistant.** It uses AI providers you configure:
  - OpenAI-compatible endpoints, including local servers you run yourself;
  - Anthropic;
  - Google Gemini.

  A policy engine, not the model, decides what may run:
  - destructive statements always need your confirmation;
  - connections tagged as production never run AI writes automatically;
  - every AI-executed statement is recorded in an audit log.

  The app works fully without any AI provider.
- **No telemetry.** The app connects only to the databases, SSH servers and AI endpoints you configure, and to GitHub to check for updates.

## Install

Download the installer for your system from the [latest release](https://github.com/noiladb/noila/releases/latest). Each release lists the SHA-256 checksum of every file in `SHA256SUMS.txt`. Nothing else needs to be installed.

### Windows

Run `Noila_<version>_x64-setup.exe`. It installs Noila for your user account only, so it asks for no administrator rights, and it installs Microsoft's WebView2 Runtime if your PC does not have it (Windows 11 has it). Windows 11 is the first supported system; Windows 10 is not tested yet.

**"Windows protected your PC."** The installer is not code-signed yet ([KNOWN_ISSUES.md](KNOWN_ISSUES.md), KI-14; [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md)), so Microsoft Defender SmartScreen does not know its publisher and stops it the first time. To run it:
1. Click "More info". The publisher shows as "Unknown publisher".
2. Click "Run anyway".

Your browser may also warn that the file is not commonly downloaded; choose to keep it. To check that the file is the one the release built, compare its checksum with the line for it in `SHA256SUMS.txt`, in PowerShell:

```powershell
(Get-FileHash .\Noila_<version>_x64-setup.exe -Algorithm SHA256).Hash.ToLower()
```

### Linux (experimental)

There are two packages, for distributions that provide WebKitGTK 4.1 and GTK 3, such as Ubuntu 22.04 and later, Debian 12 and later, and Fedora:
- Debian and Ubuntu: `sudo apt install ./Noila_<version>_amd64.deb`
- Fedora and other RPM distributions: `sudo dnf install ./Noila-<version>-1.x86_64.rpm`

Neither package has been installed on a real system yet (KI-15). There is no AppImage (KI-16).

### macOS (experimental)

Open `Noila_<version>_universal.dmg`, which runs on Apple silicon and Intel Macs with macOS 11 (Big Sur) or later, and drag Noila to Applications. The app is not signed with an Apple Developer ID, so macOS blocks it the first time. To open it:
1. In the message that Apple could not verify Noila, click "Done".
2. Open System Settings, Privacy & Security, click "Open Anyway" next to the message about Noila, and confirm.

If macOS says that the app is damaged, remove the download's quarantine flag in Terminal, but only for a file whose checksum you have checked: `xattr -dr com.apple.quarantine /Applications/Noila.app`. The macOS build has not been tested yet (KI-15).

### Updates

Noila checks GitHub for a new version 10 seconds after it starts and once a day while it runs. When one exists, an "Update available" button appears in the status bar. The update dialog shows the version, the date and the release notes, and nothing is downloaded until you click "Install and restart". Updates are signed: Noila installs only a package whose signature matches its public key.

To stop the automatic checks, clear "Check for updates automatically" in the help menu (the question mark in the status bar); "Check for updates…" stays available. The check is the only connection Noila makes on its own. It sends no data about you or your databases; GitHub sees the request for the update file and your IP address.

In-app updates are new in v0.1. The update from v0.1.0 to v0.1.1 was tested on Windows 11; on Linux and macOS they are not tested yet (KI-15, KI-18). On Linux, installing an update asks for an administrator password.

### Saved connections

Noila keeps your connections in its app database, `noila.sqlite3` in the app data folder (on Windows `%APPDATA%\dev.noiladb.noila`), without their passwords. Passwords, SSH passphrases and private keys go to your system's credential store: Windows Credential Manager, the Secret Service on Linux, or the Keychain on macOS. Where there is no credential store, Noila keeps them in a file encrypted with a master password that you choose; a forgotten master password cannot be recovered (KI-26). Deleting a connection in Noila deletes its secrets too.

SSH host keys that you trust are written to `known_hosts` in the app data folder. Noila also reads your own `~/.ssh/known_hosts`, but never writes to it.

### Uninstall

- Windows: Settings, Apps, Installed apps, Noila, Uninstall. The uninstaller offers to delete the application data as well (settings, logs and saved connections). It does not remove the secrets in Windows Credential Manager: delete your connections in Noila before you uninstall, or remove the entries whose names contain `dev.noiladb.noila` in Control Panel, Credential Manager, Windows Credentials (KI-38).
- Linux: remove the Noila package with your package manager.
- macOS: move Noila from Applications to the Trash.

## Roadmap

| Version | Content |
|---|---|
| v0.1 | App shell, CI, release pipeline, signed auto-update |
| v0.2 | MySQL and MariaDB connections (TLS, SSH), object tree |
| v0.3 | Data grid: browse, filter, edit with staged changes |
| v0.4 | SQL editor; first usable version |
| v0.5 | AI assistant: providers, MANUAL and DUAL modes, audit log, privacy controls |
| v0.6 | AUTO mode and safety hardening |
| v0.7 | PostgreSQL |
| v0.8 | Import, export, SQL dump, process list |
| v0.9 | MySQL to PostgreSQL transfer wizard |
| v1.0 | Table designer, ER diagram, Uzbek and Russian translations, stabilization |

Current progress: [docs/PROGRESS.md](docs/PROGRESS.md). Full specification: [docs/MASTER.md](docs/MASTER.md). Known limitations: [KNOWN_ISSUES.md](KNOWN_ISSUES.md).

## Contributing and security

- How to contribute: [CONTRIBUTING.md](CONTRIBUTING.md)
- Community rules: [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)
- Reporting a vulnerability: [SECURITY.md](SECURITY.md). Please do not use public issues for this.

## AI disclosure

Most of the code and documentation in this repository is written by AI coding agents and reviewed by a human maintainer. [AI_USAGE.md](AI_USAGE.md) lists the tools and models used, what they produce, and how their output is reviewed and tested. Commits made with AI assistance keep the tool's attribution trailer.

## License

Apache License 2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).

## Trademarks

Navicat is a trademark of PremiumSoft CyberTech Ltd. MySQL is a registered trademark of Oracle and/or its affiliates. MariaDB and PostgreSQL are trademarks of their respective owners. Noila is an independent project and is not affiliated with or endorsed by any of them.
