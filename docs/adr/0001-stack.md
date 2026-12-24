# ADR-0001: Technology stack
- Status: accepted (Checkpoint A, 2026-12-04)
- Date: 2026-12-04

## Context

Noila is one native desktop GUI application (MASTER.md §1), for Windows 11 first, then Linux, then macOS. The stack itself is fixed by MASTER.md §5. This ADR records:
- that stack and the reasons behind it;
- the parts still open, which are decided by spikes;
- the toolchain choice;
- the version policy.

Constraints that shape the stack:

- **R5, self-contained:** exactly one installed artifact per OS. No runtimes, no database client libraries, no OpenSSL, nothing else to install.
- **R2, licenses:** permissive licenses only (ADR-0002).
- **R6 and §7.6, privacy:** secrets and all network I/O stay in the native process. The UI has no network access.
- **§8, AI safety:** a policy engine must classify SQL with a real parser before anything the model proposes can run.
- **§11.5, budgets:**
  - cold start under 2 s;
  - Windows installer under 30 MB;
  - idle memory under 250 MB;
  - smooth scrolling over 1,000,000 rows;
  - keyboard navigation and accessible labels.

## Options considered

**Application shell**
- **Tauri 2** (chosen by §5): a Rust backend plus the system webview: WebView2 on Windows, WebKitGTK on Linux, WKWebView on macOS. Its IPC is permission-based ("capabilities"). It ships plugins for updates, dialogs and window state, and bundles NSIS, AppImage, .deb, .rpm and .dmg installers. License: Apache-2.0 OR MIT.
- **Electron**: rejected. Each installer carries its own Chromium and Node.js runtime, which works against the 30 MB installer budget. It also puts a JavaScript runtime with file and network access next to the secrets.
- **Qt**: rejected. Its open-source editions are LGPL or GPL, which R2 excludes.
- **Pure-Rust GUI toolkits**: rejected. They avoid a webview, but the SQL editor (CodeMirror 6) and the virtualized data grid would have to be built from scratch.
- **One native UI toolkit per OS**: rejected. Three UI codebases are not feasible for a one-maintainer project.

**MySQL and MariaDB driver**
- **`mysql_async`** (proposed by §5): pure Rust, with rustls support. It is confirmed or replaced by spike T1.6a (ADR-0004). Confirmed on 2026-12-04, with a license exception for `webpki-roots` (ADR-0004, ADR-0002).
- **`sqlx`**: compared in T1.6a. Its compile-time-checked queries target known schemas, while a database client runs arbitrary SQL with result shapes unknown in advance. The spike measures dynamic result sets, multiple result sets and cancellation.
- **Bindings to `libmysqlclient`**: excluded. The library is GPL (R2) and a system library (R5).

**Data grid**
- **Glide Data Grid** (canvas-based) versus **TanStack Table plus TanStack Virtual** (DOM-based). Spike T1.6b decides, with 1,000,000 synthetic rows on the current React version (ADR-0005). Decided on 2026-12-04: Glide Data Grid, pinned at 6.0.4-alpha24, because 6.0.3 does not declare React 19 and fails the license check through a build-time dependency (ADR-0005, ADR-0002).

**IPC type generation**
- **`specta`** (with `tauri-specta`) versus **`ts-rs`**. Spike T1.6d decides (ADR-0007).
- Input for the spike, not a decision. Observed on 2026-12-04:
  - the Tauri 2 line of `specta` and `tauri-specta` is still at release candidates (2.0.0-rc.28 and 2.0.0-rc.29), and their latest stable releases are 1.x;
  - the latest `ts-rs` is 12.0.1, a stable release.
- Decided on 2026-12-05: tauri-specta 2.0.0-rc.29 with specta 2.0.0-rc.28, pinned exactly, because only it also generates the command wrappers, so nothing is written twice. It is wired in by a separate task right after T1.6 (ADR-0007).

**TLS**
- **rustls with the `ring` provider** (preferred by §5).
- The other rustls provider, **`aws-lc-rs`**, is not preferred.
- The source of trusted root certificates is still open: the operating system's trust store, or a bundled list. Licensing makes this a real choice (ADR-0002). It is decided in spike T1.6c and in T2.3. Decided on 2026-12-05: `ring` is the only provider; HTTPS uses the platform verifier, and MySQL gets the operating system's roots plus the connection's CA file, with the bundled list off (ADR-0006).

**AI provider adapters**
- Hand-written adapters on `reqwest`, or wrappers around the `genai` crate. Decided in T5.1.

## Decision

The stack is MASTER.md §5, unchanged:

| Layer | Choice | Status |
|---|---|---|
| Shell | Tauri 2 with plugins: updater, dialog, log, process, opener, window-state | fixed |
| Frontend | React + TypeScript (strict) + Vite, pnpm workspace | fixed |
| UI | Tailwind CSS + shadcn/ui (Radix) + Lucide | fixed |
| State | Zustand (UI state) + TanStack Query (IPC data) | fixed |
| i18n | i18next | fixed |
| Data grid | Glide Data Grid; fallback TanStack Table + TanStack Virtual (decided by spike T1.6b) | decided by spike T1.6b: ADR-0005. Glide 6.0.4-alpha24, added in T3.2 |
| SQL editor | CodeMirror 6 + `@codemirror/lang-sql` | fixed |
| ER diagram (v1.0) | `@xyflow/react` + elkjs | elkjs is blocked by its license; see ADR-0002 |
| Async runtime | tokio | fixed |
| MySQL/MariaDB | `mysql_async` (confirmed or replaced by spike T1.6a) | confirmed by spike T1.6a: ADR-0004; added in T2.3 at an upstream commit (ADR-0019) |
| PostgreSQL (v0.7) | `tokio-postgres` + `deadpool-postgres` | fixed |
| TLS | rustls everywhere, `ring` provider preferred. No OpenSSL, no native-tls. | decided by spike T1.6c: `ring` only; roots from the platform verifier for HTTPS and from the OS store plus a CA file for MySQL (ADR-0006) |
| App storage | `rusqlite` with the `bundled` feature | fixed |
| SQL parsing | `sqlparser` | fixed |
| SSH | `russh` | fixed |
| Credentials | `keyring` (Linux: pure-Rust Secret Service backend, not libdbus) + encrypted vault fallback | confirmed by spike T1.6c, as `keyring-core` with one store crate per platform (ADR-0006); added in T2.4 with the vault (ADR-0020) |
| HTTP for AI | `reqwest` with rustls, default features off | fixed |
| AI | our own `LlmProvider` trait; adapters hand-written on `reqwest` or wrapping the `genai` crate (decide in T5.1) | open: T5.1 |
| IPC types | generated from Rust (`specta` or `ts-rs`, ADR-0007). Never hand-written twice. | decided by spike T1.6d: tauri-specta with specta, release candidates pinned exactly (ADR-0007) |
| Rust tests | `cargo test`, `testcontainers` | fixed |
| Frontend tests | Vitest + Testing Library; WebDriver smoke tests through `tauri-driver` (Windows, Linux) | fixed |
| Lint and audit | rustfmt, clippy, ESLint, Prettier, `cargo deny`, JS license checker | fixed |
| CI | GitHub Actions; release through `tauri-apps/tauri-action` | fixed |

**Toolchain**

- **Rust:** the stable channel, with the MSVC toolchain on Windows. T1.1 pins the exact version in `rust-toolchain.toml`. On 2026-12-04 the current stable release is 1.100.1.
- **Node.js:** line v26 "Lithium", chosen by the maintainer at Checkpoint A.
  - v26 has been the active LTS line since 2026-10-28. It moves to maintenance on 2027-10-20 and reaches end of life on 2029-04-30.
  - v24 "Krypton" has been in maintenance since 2026-10-20 and reaches end of life on 2028-04-30.
  - T1.1 pins the line in `package.json` (`engines`).
  - The maintainer installs v26 on the development machine, which had v24.14.1, before T1.1.
- **pnpm:** T1.1 pins the exact version in the `packageManager` field of `package.json`. Node 25 and later no longer bundle Corepack, so pnpm is installed on its own. At Checkpoint A the maintainer chose `npm install --global pnpm@12`; the agent runs it at the start of T1.1.

**Version policy (§5)**

- The task that adds a dependency pins its exact current stable version and adds a row to the table below.
- No major upgrade without an ADR.
- `Cargo.lock` and `pnpm-lock.yaml` are committed.
- §5 asks for stable versions. A pre-release version (alpha, beta, release candidate) is an exception: it needs the maintainer's approval, recorded in the ADR that chooses it (MASTER.md §0).

**Pinned versions**

Exact versions, as pinned in `rust-toolchain.toml`, `package.json` files and `Cargo.toml` files (`=` requirements). Lock files pin the transitive dependencies.

| Component | Version | Added in task |
|---|---|---|
| Rust toolchain (`rust-toolchain.toml`, with rustfmt and clippy) | 1.100.1 | T1.1 |
| Node.js (`engines`) | ^26.14.0 | T1.1 |
| pnpm (`packageManager`) | 12.26.0 | T1.1 |
| `tauri` (crate) | 2.13.0 | T1.1; default features without `dbus` since T1.2 (ADR-0009); with `specta` since T1.6 (ADR-0007) |
| `tauri-build` (crate) | 2.8.0 | T1.1 |
| `@tauri-apps/api` | 2.13.0 | T1.1 |
| `@tauri-apps/cli` | 2.13.0 | T1.1 |
| `react`, `react-dom` | 19.3.1 | T1.1 |
| `@types/react` | 19.3.3 | T1.1 |
| `@types/react-dom` | 19.3.0 | T1.1 |
| `vite` | 8.4.1 | T1.1 |
| `@vitejs/plugin-react` | 6.3.1 | T1.1 |
| `typescript` | 6.0.3 | T1.1 (7.0.2); changed in T1.2 to 6.0.3, because `typescript-eslint` does not support 7 (ADR-0009) |
| `cargo-deny` (developer tool, `cargo install`) | 0.22.3 | T1.2 |
| `eslint` | 10.16.0 | T1.2 |
| `@eslint/js` | 10.0.1 | T1.2 |
| `typescript-eslint` | 8.74.0 | T1.2 |
| `eslint-plugin-react-hooks` | 7.1.1 | T1.2 |
| `@eslint-community/eslint-plugin-eslint-comments` | 4.8.1 | T1.2 |
| `globals` | 17.15.0 | T1.2 |
| `prettier` | 3.10.2 | T1.2 |
| `vitest` | 5.1.2 | T1.2 |
| `@testing-library/react` | 16.3.3 | T1.2 |
| `@testing-library/dom` | 10.4.2 | T1.2 |
| `jsdom` | 31.0.1 | T1.2 |
| `tauri-plugin-window-state` (crate) | 2.5.1 | T1.3 (ADR-0010) |
| `tailwindcss`, `@tailwindcss/vite` | 4.3.5 | T1.3 |
| `@radix-ui/react-dropdown-menu` | 2.2.1 | T1.3 |
| `@radix-ui/react-slot` | 1.5.0 | T1.3 |
| `class-variance-authority` | 0.7.1 | T1.3 |
| `clsx` | 2.1.1 | T1.3 |
| `tailwind-merge` | 3.7.3 | T1.3 |
| `lucide-react` | 1.87.0 | T1.3 |
| `zustand` | 5.1.0 | T1.3 |
| `i18next` | 27.2.10 | T1.3 |
| `react-i18next` | 18.0.3 | T1.3 |
| `react-resizable-panels` | 4.27.0 | T1.3 (ADR-0010) |
| `rusqlite` (crate, `bundled` only) | 0.43.0 | T1.4 (ADR-0011) |
| `thiserror` (crate) | 2.0.21 | T1.4 |
| `serde` (crate) | 1.0.230 | T1.4; 1.0.230 on 2026-12-12, after crates.io yanked 1.0.229 |
| `serde_json` (crate) | 1.0.157 | T1.4; 1.0.157 in T1.8 for RUSTSEC-2026-0649 and RUSTSEC-2026-0650 |
| `tempfile` (crate, tests only) | 3.27.0 | T1.4 |
| `tauri-plugin-log` (crate) | 2.10.2 | T1.5 (ADR-0012) |
| `tracing` (crate, features `std` and `log` only) | 0.1.44 | T1.5 (ADR-0012) |
| `regex` (crate) | 1.13.2 | T1.5 (ADR-0012) |
| `time` (crate, features `std`, `formatting`, `macros`) | 0.3.55 | T1.5 (ADR-0012) |
| `open` (crate, Linux and macOS only) | 5.4.5 | T1.5 (ADR-0012); Windows uses `explorer.exe` since the T1.5 fix |
| `tauri-specta` (crate, features `derive`, `typescript`; release candidate) | 2.0.0-rc.29 | T1.6, IPC bindings (ADR-0007) |
| `specta` (crate, feature `derive`; release candidate) | 2.0.0-rc.28 | T1.6, IPC bindings (ADR-0007) |
| `specta-typescript` (crate) | 0.0.15 | T1.6, IPC bindings (ADR-0007) |
| `actions/checkout` (GitHub Action, pinned by commit `3d3c42e5aac5ba805825da76410c181273ba90b1`) | 7.0.1 | T1.7 (ADR-0013) |
| `actions/setup-node` (GitHub Action, pinned by commit `8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce`) | 7.2.0 | T1.7 (ADR-0013) |
| `Swatinem/rust-cache` (GitHub Action, pinned by commit `d1527c8f67ef9af357290475d4af4b0fab8f12e0`) | 2.9.3 | T1.7 (ADR-0013) |
| `tauri-apps/tauri-action` (GitHub Action, pinned by commit `1deb371b0cd8bd54025b384f1cd735e725c4060f`) | 1.0.0 (`action-v1.0.0`) | T1.8 (ADR-0014) |
| `async-trait` (crate) | 0.1.92 | T2.1 (ADR-0017) |
| `zeroize` (crate, feature `alloc` only) | 1.9.2 | T2.1 (ADR-0017) |
| `testcontainers` (crate, tests only, default features off) | 0.28.0 | T2.2 (ADR-0018) |
| `tokio` (crate, tests only: in `crates/test-support`) | 1.54.1 | T2.2 (ADR-0018); the version Tauri already uses |
| `getrandom` (crate, tests only: in `crates/test-support`) | 0.4.3 | T2.2 (ADR-0018); already in the tree through `testcontainers` |
| Test images (Docker Hub, official) | `mysql:8.0.46`, `mysql:8.4.13`, `mariadb:10.11.20`, `mariadb:11.8.10` | T2.2 (ADR-0018) |
| `mysql_async` (crate, git commit `f5fe460cc6cc29538077ca94261935ee077d069a` of `blackbeam/mysql_async`, default features off, `default-rustls-ring`) | 0.37.0 in that commit's `Cargo.toml`; its code is newer than the 0.37.1 release | T2.3 (ADR-0019, KI-21) |
| `rustls` (crate, in `crates/driver-mysql`, features `ring` and `std`) | 0.23.48 | T2.3; the app pins the same version since T1.9 |
| `rustls-native-certs` (crate) | 0.8.5 | T2.3 (ADR-0006, ADR-0019) |
| `tokio` (crate, in `crates/driver-mysql`, features `fs`, `rt`, `sync`, `time`) | 1.54.1 | T2.3 |
| `tracing` (crate, in `crates/driver-mysql`, feature `std` only) | 0.1.44 | T2.3 |
| `keyring-core` (crate) | 1.1.0 | T2.4 (ADR-0006, ADR-0020) |
| `windows-native-keyring-store` (crate, Windows only, default features off) | 1.1.0 | T2.4 (ADR-0020) |
| `zbus-secret-service-keyring-store` (crate, Linux only, default features off, `rt-tokio-crypto-rust`) | 1.0.1 | T2.4 (ADR-0020, KI-22) |
| `apple-native-keyring-store` (crate, macOS only, default features off, `keychain`) | 1.0.3 | T2.4 (ADR-0020) |
| `argon2` (crate, default features off, `alloc` and `zeroize`) | 0.6.0 | T2.4 (ADR-0020) |
| `chacha20poly1305` (crate, default features off, `alloc` and `zeroize`) | 0.11.0 | T2.4 (ADR-0020) |
| `getrandom` (crate, in `crates/secrets`) | 0.4.3 | T2.4; the version already in the tree |
| `thiserror`, `tracing` (crates, in `crates/secrets`) | 2.0.21, 0.1.44 | T2.4; the versions already in the workspace |
| `tempfile` (crate, tests of `crates/secrets` only) | 3.27.0 | T2.4 |
| `webpki-roots` (crate, through `mysql_async` only, turned off at run time) | 1.0.12 | T2.3 (ADR-0004) |
| `rcgen` (crate, tests only: in `crates/test-support`, features `crypto`, `pem`, `ring`) | 0.14.12 | T2.3 (ADR-0019) |
| `tauri-plugin-dialog` (crate, default features: `gtk3`) | 2.9.0 | T2.5 (ADR-0021) |
| `zeroize` (crate, in the app, feature `alloc` only) | 1.9.2 | T2.5; the version already in the workspace |
| `@radix-ui/react-context-menu` | 2.4.1 | T2.5 (ADR-0021) |
| `russh` (crate, default features off; `ring`, `cipher-aes-ctr`, `cipher-aes-gcm`, `kex-dh`, `kex-mlkem`, `key-ecdsa`, `key-rsa`, `key-encryption`) | 0.66.1 | T2.6a (ADR-0022) |
| `hmac`, `sha1`, `data-encoding` (crates, in `crates/ssh`, for hashed `known_hosts` names) | 0.13.0, 0.11.0, 2.11.1 | T2.6a; the versions russh already brings |
| `rand` (crate, tests of `crates/ssh` only) | 0.10.5 | T2.6a; the version russh already brings |
| `alpine` (Docker image of the test SSH server, built from `crates/test-support/docker/sshd`) | 3.25.0 | T2.6a (ADR-0022) |
| `memory-stats` (crate, tests of `crates/driver-mysql` only) | 1.2.0 | T3.1a (ADR-0028); the T1.6a spike's version |

## Consequences

- One Rust process owns all I/O, secrets and safety policy. The webview is presentation only (see `docs/ARCHITECTURE.md`).
- The three platform webviews are different engines: Chromium-based WebView2, WebKitGTK and WKWebView. The UI needs tests on each platform, and some CSS and JavaScript behavior can differ.
- On Linux, WebKitGTK is a system library with LGPL-licensed parts, which raises a distribution question (ADR-0002).
- Windows 11 includes WebView2. The installer also embeds the WebView2 bootstrapper for machines without it (MASTER.md §9.1).
- Two languages, Rust and TypeScript, meet at the IPC boundary. Types are generated from Rust, so the contract cannot drift.
- Spikes T1.6a to T1.6d can replace `mysql_async`, the grid component or the type generator, or change the keyring backend. Each replacement gets a new ADR that supersedes the matching row here.

## What was verified, and what was not

- Verified on 2026-12-04, in the agent session:
  - the declared license and latest version of the §5 libraries and tools tabled in ADR-0002, from the crates.io API, the npm registry and the GitHub API. Not included: toolchain components (rustfmt, clippy), `cargo-deny` itself, and tools not chosen yet (the JavaScript license checker);
  - the Node.js release schedule, from `nodejs/Release` `schedule.json`;
  - the release status of `specta` and `tauri-specta` on crates.io;
  - the current Rust stable release, with `rustup check`.
- Not verified: nothing has been built. None of the reasons above about size, speed, memory or compatibility has been measured for Noila. Spikes T1.6a to T1.6d and the performance task T3.7 measure them and record the numbers in `docs/perf.md`.
