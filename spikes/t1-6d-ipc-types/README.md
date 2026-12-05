# Spike T1.6d: IPC type generation

Throwaway code for MASTER.md §13 T1.6d: `specta` (with `tauri-specta`) compared with `ts-rs` for generating the TypeScript side of the IPC commands from Rust. The result is ADR-0007. This branch is kept as evidence and is not merged.

## What is here

Unlike the earlier spikes, this one works in the app crate itself, so that both generators see the real command shape (`open_log_folder`, `CommandError`), the real Tauri version and features, and the workspace lints.

- `apps/desktop/src-tauri/Cargo.toml`: two features, each with exact versions:
  - `ipc-specta`: specta 2.0.0-rc.28 (`derive`), specta-typescript 0.0.15, tauri-specta 2.0.0-rc.29 (`derive`, `typescript`), and Tauri's own `specta` feature;
  - `ipc-ts-rs`: ts-rs 12.0.1 (default features, `serde-compat`).
- `apps/desktop/src-tauri/src/spike_ipc.rs`: shapes that later commands will have:
  - a unit-only enum;
  - options with `Option` fields, a `u64` and a `#[serde(default)]`;
  - a column struct;
  - an untagged cell enum (`null`, text, `i64`, bytes);
  - an internally tagged event enum sent over a `Channel`;
  - a newtype ID;
  - the commands `run_query` (async, with a `Channel`, returns `Result<QueryId, CommandError>`; it sends made-up events and connects to nothing) and `spike_denied` (declared in the app manifest, not granted, so the ACL refuses it).

  The types derive both `specta::Type` and `ts_rs::TS` through `cfg_attr`. Its tests:
  - write the bindings;
  - write the `serde_json` output of sample values as TypeScript constants checked with `satisfies` (`apps/desktop/src/ipc/spike/samples.*.ts`);
  - check that the committed bindings equal a fresh export (the drift check).
- `error.rs`, `logging.rs`, `main.rs`: the derives on `CommandError`, `#[specta::specta]` on `open_log_folder`, and the invoke handler from tauri-specta when `ipc-specta` is on.
- `apps/desktop/src/ipc/generated/`: the generated files:
  - `specta.ts` (default error mode, 64-bit integers cast to `number`);
  - `specta-result-mode.ts`;
  - `specta-unified.ts` (serde phases off);
  - `ts-rs/` (configured).
- `apps/desktop/src/ipc/spike/ts-rs-commands.ts`: the command wrappers that stay handwritten with ts-rs.
- `apps/desktop/src/spike/IpcSpike.tsx`: a panel shown in the running app (not in the tests). It calls the commands through both the tauri-specta bindings and the ts-rs wrappers and shows what arrived.
- `eslint.config.mjs`, `.prettierignore`: the generated files, the samples and the result copies are excluded on this branch only.
- `results/`: the raw output.

## How it was run

- Windows 11 Pro 10.0.26300, x86_64, Rust 1.100.1, TypeScript 6.0.3, on 2026-12-05.
- `cargo test -p noila --features ipc-specta,ipc-ts-rs spike_ipc` writes the bindings and samples. `pnpm --filter @noila/desktop exec tsc --noEmit -p tsconfig.json` checks them with the repository's strict settings, including `exactOptionalPropertyTypes`.
- `pnpm tauri build` without a generator, with `--features ipc-ts-rs`, and with `--features ipc-specta`. The last binary was started through File Explorer. The panel's results were copied with its button.

## Files in `results/`

| File | What |
|---|---|
| `tsc-defaults.txt` | serde output against each generator's default types: five errors for ts-rs, none for specta (which refuses `i64`/`u64` unless told how to export them) |
| `tsc-prettier-eslint-configured.txt` | after configuring ts-rs: no type errors; Prettier fails on every generated file of both; ESLint passes on the generated files |
| `tsc-specta-channel-phase.txt` | tauri-specta types a `Channel` argument with the deserialize phase, so a channel typed with what Rust sends fails the type check |
| `eslint-specta-result-mode.txt` | tauri-specta's Result error mode: its runtime helper fails three strict ESLint rules, and it would type an ACL refusal string as the command's error |
| `specta-per-field.txt` | specta's default refusal of 64-bit integers with per-field type overrides instead |
| `drift-check.txt` | a renamed command argument: the specta drift check fails and the regenerated binding sends the new key; nothing fails for ts-rs, whose handwritten wrapper still sends the old key |
| `windows-runtime.txt` | the running release build: both paths resolve, channel events arrive, the command error arrives as a `CommandError`, the ACL refusal is a plain string, and 64-bit values lose precision in the webview |
| `release-sizes.txt` | `noila.exe` sizes: +512 bytes with ts-rs, +328,704 bytes with tauri-specta |
| `trees.txt` | crates each generator adds to the release dependencies, per target |
| `cargo-deny.txt` | `paste` (RUSTSEC-2024-0436, unmaintained) through specta's `function` feature; everything else passes |
| `generated-defaults/`, `generated-configured/`, `samples/` | copies of the generated files and samples at each step |

`pnpm check` on this branch: nine steps pass; `cargo deny` fails on the `paste` advisory. That failure is one of the findings.

## Not measured here

- Linux and macOS: no generator has platform-specific code, but nothing was built there.
- Tauri events (`collect_events!`), tauri-specta's `mocks()` helpers for Vitest, and its semantic types.
- A setup where either generator is a dev-dependency only and leaves nothing in the release build. For ts-rs this means `cfg_attr(test, derive(TS))`. For tauri-specta the release build would also need Tauri's own `generate_handler!` with a second list of commands.
- The next tauri-specta release: its main branch dropped `#[specta::specta]` and `paste` (pull request 287, merged 2026-11-19) but is not on crates.io.
- Compile time as a benchmark.
