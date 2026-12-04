# ADR-0008: Workspace skeleton conventions
- Status: accepted
- Date: 2026-12-04

## Context

T1.1 creates the pnpm workspace, the Cargo workspace and the first Tauri application (MASTER.md §6, §11.3, §13). Several small choices are not fixed by the spec. They are reversible, so the agent decided them and records them here (CLAUDE.md: "Small reversible decision: decide, write an ADR, continue"). The maintainer chose the exact Rust toolchain pin in this session.

## Options considered

**When the library crates under `crates/` are created**
- **Create each crate in the task that first needs it** (chosen). For example, T1.4 creates `crates/storage` and T2.1 creates `crates/core`.
- **Create all §6 crates now, empty**: rejected. Empty crates would be placeholders with no code or tests (R4), and `driver-postgres` and `transfer` belong to v0.7 and v0.9.

**What `pnpm check` runs in T1.1**
- **Only the checks whose tools exist after T1.1** (chosen): rustfmt, clippy with `-D warnings`, `cargo test` and the TypeScript type check.
- **The full §11.3 list now**: rejected. ESLint, Prettier, Vitest, `cargo deny` and the JS license checker are T1.2's scope (R7).

**How `pnpm check` is implemented**
- **A Node script, `scripts/check.mjs`** (chosen). §6 asks for cross-platform `.mjs` scripts. The script runs every step even after a failure, prints a summary and exits with 1 if any step failed.
- **A chain of commands joined with `&&` in `package.json`**: rejected. It stops at the first failure and is hard to read once T1.2 adds more steps.

**The application crate**
- **One binary crate, `noila`, in `apps/desktop/src-tauri`, with only `main.rs`** (chosen). The binary is `noila` (`noila.exe` on Windows).
- **A library plus a thin binary**, as in the Tauri template: not now. The template uses the split for mobile builds, which Noila does not target. It can be introduced when commands need their own modules.

**The development version**
- **`0.0.0`** in the Cargo workspace, `package.json` (root and app) and `tauri.conf.json` (chosen). No release exists; `pnpm release:prepare` sets `0.1.0` in T1.10.

**The Rust toolchain pin**
- **`1.100.1`**, the current stable release on 2026-12-04, in `rust-toolchain.toml` with `rustfmt` and `clippy` (chosen by the maintainer in this session). rustup installs the pinned toolchain on its own.
- **The `stable` channel without a version**: rejected by the maintainer. It would let machines build with different compilers.

**The Content Security Policy**
- **A strict CSP from the first commit** (chosen): `'self'` only for scripts, styles, images (plus `data:`) and fonts; `connect-src` only for Tauri's IPC; no objects, no `<base>`, no form targets, no framing. §7.6 requires a strict CSP, and loosening a policy later is easier to review than adding one to an existing UI.
- **Tauri's template default, no CSP**: rejected.

**Installers in T1.1**
- **`bundle.active: false`** (chosen). `pnpm tauri build` compiles the release binary but makes no installer. T1.8 configures the §9.1 installers and turns bundling on.

**The application icon**
- **A provisional, original icon**: a white geometric "N" on a teal rounded square, drawn as an SVG in `apps/desktop/icon/app-icon.svg` (chosen). The Tauri build needs an icon, and an original drawing avoids any third-party mark (R1). `pnpm tauri icon icon/app-icon.svg` (run from the repository root) generates the files in `src-tauri/icons/`; only the files `tauri.conf.json` uses, plus `icon.png`, are kept.
- The maintainer may replace the icon at any time.

## Decision

As chosen above.

## Consequences

- Each later task that adds a crate also adds it to `members` in the root `Cargo.toml`.
- T1.2 extends `scripts/check.mjs` with the remaining §11.3 steps.
- The strict CSP applies in development too. If the Vite development server ever needs more (for example inline scripts for hot reload), the exception goes into `devCsp` only, with a comment.
- Nobody can produce an installer before T1.8.

## What was verified, and what was not

Verified on 2026-12-04 on the maintainer's Windows 11 machine (details in the T1.1 entry of `docs/PROGRESS.md`):
- `pnpm check` passes; its summary reports a failing step and exits with 1 when a step fails;
- `pnpm tauri dev` opens one window titled "Noila" that renders the React page, with the CSP configured;
- `pnpm tauri build` builds `target/release/noila.exe` (9.0 MB, no installer), and that binary opens the same window and renders the page under the strict CSP.

Not verified:
- that the webview enforces the policy, for example that it blocks `eval` and injected inline scripts. A probe through the WebView2 DevTools port failed twice, because the port did not open. Recorded as KI-4;
- builds on Linux and macOS.
