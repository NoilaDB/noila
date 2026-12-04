# ADR-0009: Tooling, checks and license exceptions
- Status: accepted
- Date: 2026-12-04

## Context

T1.2 wires the §11.3 checks into `pnpm check`: rustfmt, clippy, `cargo test`, ESLint, Prettier, the type check, Vitest, `cargo deny` and a JS license checker. The first real dependency tree also had to pass the R2 license rules.

The maintainer decided seven questions in this session through the question dialog: the TypeScript version, how to install `cargo-deny`, the JS license checker, the R1 name check, and three license findings. The other choices below are small and reversible, so the agent made them (CLAUDE.md).

## Options considered

**TypeScript version** (maintainer)
- `typescript-eslint` 8.74.0, the latest release, supports TypeScript `>=4.8.4 <6.1.0`. Its pre-release `8.74.1-alpha.11` declares the same range. So ESLint cannot parse TypeScript with TypeScript 7.0.2, which T1.1 had pinned.
- **TypeScript 6.0.3 for the whole workspace** (chosen). 6.0.3 is the latest 6.x release. Type-aware lint rules work.
- **TypeScript 7 for `tsc` and 6.0.3 only for ESLint, in a separate package**: rejected. Two compilers could disagree, and the setup is more complex.
- This replaces the T1.1 row in ADR-0001. Going back to TypeScript 7 needs a `typescript-eslint` release that supports it (KI-7).

**Installing `cargo-deny`** (maintainer)
- **`cargo install cargo-deny --locked --version 0.22.3`** (chosen), run by the agent. It builds from crates.io source into `~/.cargo/bin`. `scripts/check.mjs` fails with the install command if a different version, or none, is found.
- **The maintainer installs it**: not needed.

**JS license checker** (maintainer)
- **Our own script on `pnpm licenses list --json`** (chosen): pnpm already has the command, so no dependency is added.
  - `scripts/check-js-licenses.mjs` runs the command for all workspace projects, once for all packages and once with `--prod`.
  - `scripts/lib/spdx.mjs` evaluates SPDX expressions: an `OR` needs one allowed side, an `AND` needs both, and a `WITH` exception counts only if the whole expression is listed.
  - The allow list in `scripts/js-license-policy.json` must equal the one in `deny.toml`; a test checks this.
- **An npm license checker package**: rejected. It adds its own dependency tree.

**R1 name check** (maintainer)
- **Part of `pnpm check`** (chosen). `scripts/check-names.mjs` scans every tracked or new, not ignored, text file except `README.md` and `docs/MASTER.md`.
  - The names are stored only as their length, an FNV-1a hash and a SHA-256 digest of the lowercase spelling, so the code does not contain them.
  - Matching is case-insensitive and finds substrings, like the manual `grep -i` used before.
  - Commit messages are not checked: a slip there could not be fixed without rewriting history, and the check would then fail on `main` forever.
- **Keep the manual check**: rejected.

**License findings in the dependency tree** (maintainer)
- **`libdbus-sys`** (banned in `deny.toml`) came from Tauri's default `dbus` feature. On Linux, `tao` uses it only to read the light or dark setting from the desktop portal.
  - **Chosen: turn the `dbus` feature off.** The ban stays strict, and Linux gets no extra system library (§9.1: pure-Rust dependencies).
  - Rejected: allowing `libdbus-sys` only through `tao`.
  - Consequence: on Linux the app does not follow the system color scheme by itself (KI-5, T1.3).
- **`target-lexicon` 0.13.5, `Apache-2.0 WITH LLVM-exception`**, is used only at build time on Linux, by `system-deps` for the GTK and WebKitGTK `-sys` crates. It is not linked into Noila, and without it Tauri cannot be built for Linux.
  - **Chosen: an exception in `deny.toml` for this crate only.**
- **npm development tools**, not shipped in the bundle:
  - BlueOak-1.0.0: `minimatch` 11.0.10 and `@isaacs/nonrecursive-glob-match` 1.1.0, inside ESLint; `lru-cache` 11.5.4, inside jsdom.
  - CC-BY-4.0: `caniuse-lite`, browser data used by Babel inside `eslint-plugin-react-hooks`.
  - **Chosen: development-only exceptions for these four packages.** Each exception is scoped to one package and one license. The check fails if an excepted package is a production dependency, and also if an exception matches nothing.
  - Rejected: no exception. ESLint itself depends on `minimatch`, so ESLint, which §5 requires, could not be used.

**Other choices** (agent)
- **`unmaintained = "all"`** in `deny.toml`, up from `"workspace"`. ADR-0002 deferred this to T1.2. With the real tree, the stricter setting reports nothing (tested on 2026-12-04), so it costs nothing now. A future advisory gets an ignore entry with a reason, an expiry date and a `KNOWN_ISSUES.md` entry.
- **Clippy lints** in the root `Cargo.toml` (§11.1, R4):
  - `unwrap_used` and `expect_used` are denied. Tests may use them (`clippy.toml`). A startup invariant uses `#[expect(clippy::expect_used, reason = "...")]`.
  - `todo`, `unimplemented`, `dbg_macro`, `print_stdout` and `print_stderr` are denied.
  - `unsafe_code` is forbidden.
- **ESLint** (flat config, `eslint.config.mjs`):
  - `@eslint/js` recommended rules;
  - `typescript-eslint` strict type-checked rules for TypeScript;
  - `eslint-plugin-react-hooks` recommended rules for the UI;
  - every `eslint-disable` comment needs a description (`@eslint-community/eslint-plugin-eslint-comments`), and unused ones are errors. This serves §11.1 ("no `any` without a comment explaining why") and R4 (rules are not loosened quietly).
- **Prettier**: defaults, with a print width of 100 (the same as rustfmt). Markdown is excluded, because the documents are edited by hand and no tool may rewrite `docs/MASTER.md`.
- **Strict TypeScript** (`tsconfig.base.json`): `strict`, plus `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`, `noImplicitOverride`, `noImplicitReturns`, `noFallthroughCasesInSwitch`, `noUnusedLocals` and `noUnusedParameters`.
- **Vitest**: one root configuration with two projects. `desktop` runs the UI tests in jsdom, with Testing Library. `scripts` runs the tooling tests in Node.
- **jsdom** rather than happy-dom, as the more widely used DOM for Testing Library. `lru-cache`'s BlueOak license comes with it, but BlueOak needed an exception for ESLint anyway.

## Decision

As chosen above. Exact versions are in ADR-0001, "Pinned versions".

## Consequences

- `pnpm check` runs ten steps: rustfmt, clippy, cargo test, cargo deny, prettier, eslint, typecheck, vitest, js licenses and r1 names. Each step runs even after a failure.
- Every contributor needs `cargo-deny` 0.22.3 (`CONTRIBUTING.md`).
- New exceptions need the maintainer's approval and an ADR, in `deny.toml` or `scripts/js-license-policy.json`.
- The JS check sees only the packages installed on the current machine. Packages that exist only for macOS are not checked until a macOS job exists (KI-6).
- TypeScript stays at 6.0.x until `typescript-eslint` supports 7 (KI-7).

## What was verified, and what was not

Verified on 2026-12-04 on the maintainer's Windows 11 machine (details in the T1.2 entry of `docs/PROGRESS.md`):
- `pnpm check` passes all ten steps.
- With a temporary GPL-3.0-only crate, a temporary local crate named `openssl-sys` and a temporary GPL-3.0-only npm package added, `pnpm check` fails:
  - `cargo deny` rejects the license and the banned crate;
  - the JS license check rejects the npm package.

  The probes were then removed.
- ESLint fails on a probe file with an `any`, an undescribed and unused `eslint-disable` comment, a floating promise, and an unused variable in a script. The R1 check fails on a probe file containing one of the names. Both probe files were removed.

Not verified:
- the checks on Linux and macOS (CI, T1.7);
- the licenses of npm packages that are installed only on other operating systems.
