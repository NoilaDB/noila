# Noila DB

Open-source desktop database client with a safe, multi-provider AI assistant. Works with MySQL and MariaDB; PostgreSQL next.

**Status: pre-alpha.** Noila is in its bootstrap phase. This repository contains the specification and project documents, but no application yet, and there is nothing to download.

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
- **No telemetry.** The app connects only to the databases and AI endpoints you configure, and to GitHub to check for updates.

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
