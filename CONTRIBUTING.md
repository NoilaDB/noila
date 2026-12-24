# Contributing to Noila

Thank you for your interest. Noila is pre-alpha. The roadmap and the architecture are fixed in [docs/MASTER.md](docs/MASTER.md), and current progress is in [docs/PROGRESS.md](docs/PROGRESS.md). Before starting anything larger than a small fix, open an issue and describe what you want to change.

By participating, you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Ground rules

These rules come from `docs/MASTER.md` §3 and apply to every contribution:

- **Clean room.** Do not contribute code, icons, screenshots, UI text, documentation, layouts or color schemes taken from proprietary database tools. Do not reverse-engineer their binaries, file formats or network traffic. Build only from public documentation of the databases and libraries used.
- **No vendor branding.** Do not add third-party logos, MySQL, MariaDB and PostgreSQL logos included. Use generic Lucide icons with text labels.
- **Licenses.** Dependencies must use one of these licenses: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, 0BSD, CC0-1.0, BSL-1.0, the Unicode licenses, or MPL-2.0 (unmodified, file-level). The following are never accepted:
  - GPL, AGPL or LGPL code;
  - `libmysqlclient` or Oracle connectors;
  - OpenSSL or `native-tls`; TLS is rustls only.

  Code copied from another project needs the maintainer's approval, a compatible license and an entry in [NOTICE](NOTICE).
- **Self-contained.** Users install one artifact per operating system and nothing else. Do not add anything that needs a system library or runtime at run time.
- **Secrets and privacy.** Passwords, API keys and private keys never appear in code, logs, error messages, commits or test fixtures. Do not add telemetry, analytics or crash upload.
- **Tests and databases.** Tests connect only to database containers started by the test harness (label `noila-test`), never to any other server.
- **Scope.** Features listed as out of scope in MASTER.md §4.3 are not accepted without a decision record approved by the maintainer.

## Licensing of contributions

Noila is licensed under the [Apache License 2.0](LICENSE). Under section 5 of that license, any contribution you submit is licensed under the same terms, unless you explicitly state otherwise.

## Development setup

The first development platform is Windows 11. You need:

- Rust through rustup, with the MSVC target (`x86_64-pc-windows-msvc`). The exact version is pinned in `rust-toolchain.toml`, and rustup installs it on the first build;
- Visual Studio Build Tools with the "Desktop development with C++" workload and the Windows SDK;
- the Microsoft Edge WebView2 Runtime (included in Windows 11);
- Node.js 26 (`^26.14.0`) and pnpm 12.26.0 (for example `npm install --global pnpm@12.26.0`);
- cargo-deny 0.22.3: `cargo install cargo-deny --locked --version 0.22.3`;
- Docker, for integration tests only. The finished app never needs Docker.

Run `pnpm install` once in the repository root. Then these commands are available:

| Command | What it does |
|---|---|
| `pnpm check` | Every check a change must pass: Rust format, clippy, Rust tests, `cargo deny`, Prettier, ESLint, type check, Vitest, the JS license check and the trademark-name check |
| `pnpm format` | Formats the code with Prettier |
| `pnpm lint` | Runs ESLint |
| `pnpm test` | Runs the Vitest tests |
| `pnpm ipc:bindings` | Writes the TypeScript bindings of the Rust commands to `apps/desktop/src/ipc/bindings.ts`. Run it after changing a command or a type it uses, and commit the file; `pnpm check` fails while it is out of date. |
| `pnpm check:int` | Integration tests against MySQL and MariaDB containers. Requires Docker with Linux containers; the first run pulls about 680 MB of official images. The tests start and remove their own containers, labeled `noila-test`. |
| `pnpm perf` | Measures the release build against the performance budgets, on Windows only. Needs what `pnpm check:int` needs, and a computer that does nothing else for about 5 minutes; [docs/perf.md](docs/perf.md) has the numbers. |
| `pnpm tauri dev` | Runs the app in development mode |
| `pnpm tauri build --no-sign` | Builds the release binary and the installers for your platform. `--no-sign` skips the updater signatures, whose key only the release pipeline has. |
| `pnpm tauri build --no-bundle` | Builds only the release binary |
| `node scripts/runtime-deps.mjs` | Checks the release binary's dynamic libraries against [docs/runtime-deps.md](docs/runtime-deps.md) |
| `pnpm release:prepare <version>` | For maintainers: prepares a release on a clean branch (versions, `CHANGELOG.md`, known issues). It does not commit; see [ADR-0016](docs/adr/0016-phase-close.md). |
| `pnpm manual:servers` | Starts MySQL 8.0 and 8.4, MariaDB 10.11 and 11.8 and an SSH server in Docker for the manual test scripts in [docs/manual-tests](docs/manual-tests), prints how to connect to them, and removes them when you type `quit`; `help` lists its other commands. Requires Docker with Linux containers; see [ADR-0027](docs/adr/0027-phase-2-close.md) and [ADR-0036](docs/adr/0036-phase-3-close.md). |

The app turns off the webview's browser shortcuts, including F12 (ADR-0010). In `pnpm tauri dev`, open the developer tools with Shift + right-click and "Inspect".

On Linux (Ubuntu 22.04 or later), also install the WebKitGTK headers that Tauri builds against, as CI does: `sudo apt-get install libwebkit2gtk-4.1-dev`. Setup instructions for macOS will be added when the app is built there.

## Making a change

1. Fork the repository and create a branch from `main`.
2. Keep the change focused on one thing. Add or update tests for every new or changed behavior.
3. Use [Conventional Commits](https://www.conventionalcommits.org/) for commit messages. Allowed types: `feat`, `fix`, `docs`, `refactor`, `test`, `chore`, `perf`, `ci`, `build`.
4. Update `CHANGELOG.md`:
   - for a user-visible change, add a line under `[Unreleased]`;
   - for a change with no user-visible effect, add the trailer `Changelog: skip` to the commit message (the pull request label is `skip-changelog`).
5. Add an entry to `KNOWN_ISSUES.md` for every limitation or untested case your change introduces.
6. Make sure `pnpm check` passes, and `pnpm check:int` too if your change touches database code. Then open a pull request.
7. CI runs on every pull request (ADR-0013): `pnpm check` on Windows and on Linux (`check (windows-latest)`, `check (ubuntu-22.04)`), `pnpm check:int` on Linux (`check:int (ubuntu-22.04)`), and the changelog check from step 4 (`changelog`). All four must pass before a pull request can be merged; pull requests are squash-merged. A pull request that changes the build or the release pipeline also gets a dry run of the release builds on Windows, Linux and macOS (`dry run (…)`, ADR-0014). It is not required, but reviewers expect it to pass.

Never make checks pass by deleting, skipping or weakening tests, or by loosening lint rules.

## AI-assisted contributions

Contributions written with AI tools are welcome. Name the tool in the pull request description and keep any attribution trailer the tool adds to commits. You are responsible for reviewing, understanding and testing everything you submit.

## Reporting bugs and vulnerabilities

- Bugs and feature ideas: open a GitHub issue. Include the Noila version, the operating system and the database server version.
- Security vulnerabilities: do not open a public issue; follow [SECURITY.md](SECURITY.md).
