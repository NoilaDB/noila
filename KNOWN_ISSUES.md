# Known issues

This file lists known bugs, limitations, untested platforms and server versions, flaky tests and performance gaps. An entry is removed only by a linked fix. At each release, the current list is copied into that version's section of `CHANGELOG.md`.

Last reviewed: 2026-12-04 (Phase 0, pre-alpha).

## Open

### KI-1: No application exists yet
- Area: whole product
- Since: 2026-12-04
- Detail: The repository contains only the specification and project documents. Application code starts in Phase 1 (v0.1), after the maintainer approves Phase 0 (Checkpoint A). There is nothing to install or run.
- Closed by: the first release (v0.1.0), which replaces this entry with its own list of tested and untested platforms.

### KI-2: No platform or database server version has been tested
- Area: platforms and servers
- Since: 2026-12-04
- Detail: Untested: Windows 11, Windows 10, Linux (Ubuntu, Fedora), macOS; MySQL 8.0 and 8.4; MariaDB 10.11 and 11.x; PostgreSQL 14 to 17.
- Closed by: per-platform and per-server entries as each phase is tested. Results are recorded in the manual test reports in `docs/manual-tests/` and in `README.md`.
