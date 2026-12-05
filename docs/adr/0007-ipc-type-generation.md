# ADR-0007: IPC type generation
- Status: accepted
- Date: 2026-12-05

## Context

MASTER.md §13 T1.6d: "IPC type generation: `specta` vs `ts-rs`". Its AC asks this ADR to state what was measured and what was not.

What the spec and earlier ADRs require:
- §5: "IPC types | generated from Rust (`specta` or `ts-rs`, ADR-0007). Never hand-written twice." Exact current stable versions are pinned when a dependency is added.
- §7.6: commands are typed, TypeScript types are generated from Rust, and errors are structured (`{ code, message, detail?, serverCode?, position? }`).
- ARCHITECTURE.md §4: large results stream over Tauri `Channel`s.
- ADR-0012: the first command, `open_log_folder`, and `CommandError` are mirrored by hand in `apps/desktop/src/ipc/commands.ts` (KI-10).
- ADR-0001: the Tauri 2 line of `specta` and `tauri-specta` is still at release candidates; `ts-rs` 12.0.1 is stable.
- ADR-0009: `cargo deny` fails on unmaintained crates anywhere in the tree. An ignore entry needs a reason, an expiry date and a `KNOWN_ISSUES.md` entry.

## How it was measured

- Spike code on the branch `spike/T1.6d-ipc-types`, pushed to GitHub and not merged; the raw output is in `spikes/t1-6d-ipc-types/results/`.
  - Unlike the earlier spikes, it works in the app crate itself, so both generators see the real command and error types, Tauri 2.13.0 with the app's features, and the workspace lints.
  - Each generator sits behind its own feature.
- Exact versions:
  - `ipc-specta`: specta 2.0.0-rc.28 (`derive`), specta-typescript 0.0.15, tauri-specta 2.0.0-rc.29 (`derive`, `typescript`) and Tauri's `specta` feature;
  - `ipc-ts-rs`: ts-rs 12.0.1 with its default `serde-compat`.
- The shapes, all with serde attributes as later commands will have them, on the same Rust types:
  - `CommandError` (`&'static str` code, `#[serde(skip_serializing_if)]` detail, camelCase);
  - a unit-only enum;
  - options with `Option` fields, a `u64` and a `#[serde(default)]`;
  - an untagged cell enum (`null`, text, `i64`, bytes);
  - an internally tagged event enum sent over a `Channel`;
  - a newtype ID;
  - `open_log_folder`, an async `run_query` with a `Channel` argument, and a command declared but not granted to the window.
- Checks:
  - the `serde_json` output of sample values, written as TypeScript constants with `satisfies`, checked with `tsc` and the repository's strict settings (TypeScript 6.0.3, `exactOptionalPropertyTypes`);
  - Prettier and ESLint on the generated files;
  - a drift check: a test that compares the committed bindings with a fresh export, run before and after renaming a command argument;
  - three release builds (no generator, each generator) for size, and the tauri-specta build in the running app;
  - `cargo tree` for three targets, `cargo deny`, and clippy with `-D warnings` for every feature combination.
- Run on the maintainer's Windows 11 machine (10.0.26300, x86_64, Rust 1.100.1) on 2026-12-05. The release status, from crates.io and GitHub, is from the same day.

## Results

**Release status and licenses**

| | specta + tauri-specta | ts-rs |
|---|---|---|
| Newest | specta 2.0.0-rc.28 (2026-11-05), tauri-specta 2.0.0-rc.29 (2026-11-13), specta-typescript 0.0.15 | 12.0.1 (2026-01-31) |
| Latest stable | specta 1.0.5, tauri-specta 1.0.2 (the Tauri 1 line) | 12.0.1 |
| Release candidates in 2026 | specta rc.23 to rc.28, tauri-specta rc.24 to rc.29, the last three in October and November | — |
| License | MIT | MIT |
| Coming changes | tauri-specta's main branch has dropped `#[specta::specta]` and `paste` and reads Tauri's command metadata instead (pull request 287, merged 2026-11-19; Tauri 2.13.0 has that metadata). Not released yet. A specta v2 API review is open (pull request 645). | — |

**Generated types compared with the serde output**

| Check | specta + tauri-specta | ts-rs |
|---|---|---|
| Defaults | Export refused: "Specta forbids exporting BigInt-style types (usize, isize, i64, u64, i128, u128)", naming the field | 5 type errors: `i64` and `u64` are typed `bigint` but arrive as JSON numbers (4), and the `skip_serializing_if` detail is typed `detail: string \| null`, a required key that serde leaves out (1) |
| Configured | With `dangerously_cast_bigints_to_number()`: no errors | With `Config::with_large_int("number")` and `#[ts(optional)]` on the detail: no errors |
| 64-bit integers per field | Default kept, one override per field (`#[specta(type = …)]`): the export succeeds. An `f64` stand-in is exported as `number \| null`; a `u32` stand-in as `number`. An override changes only the TypeScript type. | `#[ts(type = "…")]` per field (not tried) |
| Input and output shapes | Serde phases are on by default. Types whose shapes differ get `_Serialize` and `_Deserialize` variants, and the plain name is their union. Command inputs are typed with the deserialize phase (`rowLimit?: number \| null`, `readOnly?: boolean`). `disable_serde_phases()` gives one type each. | One type each; the options type requires `rowLimit: number \| null` and `readOnly: boolean` |
| `Channel` argument | Typed `Channel<QueryEvent_Deserialize>`, although the payload is what Rust serializes. A channel typed `Channel<QueryEvent_Serialize>` fails the type check. The deserialize type is the looser of the two here. | Not generated |
| Command wrappers | Generated: names, argument keys after Tauri's camelCase, `Channel` types, return types and Rust doc comments, with an optional `InvokeOptions`. An argument named `options` became `_options` for the invoke options. | Not generated; written by hand |
| Error mode | Default "Throw": a failed command rejects the promise, and the error type is not in the binding. "Result" mode returns `{ status, data \| error }` and types the error as the command's error type. | — |
| Prettier | Fails on the generated file | Fails on every generated file |
| ESLint (strictTypeChecked) | Passes in Throw mode. Result mode: three errors in its generated helper (`any`, an unsafe assignment, a single-use type parameter). | Passes |

**Drift check: the Rust argument `on_event` of `run_query` renamed to `on_progress`**

| | specta + tauri-specta | ts-rs |
|---|---|---|
| Drift test | Fails: "specta.ts is out of date" | Passes, because no type changed |
| After regenerating | The binding sends `{ sql, options, onProgress }`; `tsc` passes | Nothing to regenerate; the handwritten wrapper still sends `onEvent`, and `tsc` passes |

**In the running app** (release build with tauri-specta's invoke handler, Windows 11)

| Call | Result |
|---|---|
| `run_query` through the generated binding and through the handwritten ts-rs wrapper | Both resolve with ID 7. The columns, rows and done events arrive over the `Channel` |
| `run_query` with empty SQL | Rejects with `{ code: "QUERY_EMPTY", message: "The query is empty." }`, a `CommandError` by the type guard |
| A command declared but not granted | Rejects with the string "Command spike_denied not allowed by ACL", not a `CommandError` |
| `i64::MAX` in a cell and `u64::MAX` rows affected | Arrive as 9223372036854776000 and 18446744073709552000: precision is lost in `JSON.parse`, whatever the type says. ESLint's `no-loss-of-precision` also flags them in the samples. |

**Build**

| | No generator | ts-rs | tauri-specta |
|---|---|---|---|
| `noila.exe` | 12,987,904 bytes | +512 bytes | +328,704 bytes (+2.5%) |
| Crates added to the release dependencies (same on Windows, Linux and macOS) | — | 3: ts-rs, ts-rs-macros, termcolor | 9: specta, specta-macros, specta-serde, specta-typescript, specta-util, tauri-specta, tauri-specta-macros, paste, Inflector; and Tauri is built with its `specta` feature |
| `cargo deny` | passes | passes | fails: `paste` 1.0.15 is unmaintained (RUSTSEC-2024-0436), through specta's `function` feature. Licenses pass (MIT, Apache-2.0, BSD-2-Clause). |
| clippy `-D warnings`, workspace lints | clean | clean | clean |
| Rust 2024 edition | — | — | `Builder::invoke_handler(&self)` returns `impl Fn + 'static` from a 2024-edition crate, so the result keeps the borrow of the builder: with a temporary builder this is error E0716. The spike leaks the builder once at start-up (`Box::leak`). |

## Options considered

The maintainer was asked, because the choice brings a pre-release and an advisory exception, or leaves part of the IPC contract handwritten:
1. **tauri-specta 2.0.0-rc.29 with specta 2.0.0-rc.28** (chosen).
   - It is the only option that generates the commands as well as the types, so nothing is written twice and a changed command signature fails the drift check.
   - Costs:
     - a pre-release, pinned exactly;
     - an advisory exception for `paste` until a release without it;
     - a known API change in the next release;
     - the channel phase issue;
     - 321 KB in the binary.
2. **ts-rs 12.0.1.** Stable, no advisory, nothing in the binary. The command name, argument keys and return type stay handwritten, so KI-10 stays partly open: the drift check did not catch a renamed argument.
3. **ts-rs plus our own generator for the command wrappers**, for example from Tauri 2.13's `command_metadata!` (names and argument keys, not types). More code of our own; not built in the spike.

The maintainer was also asked when the generator replaces the handwritten file:
1. **A separate small task right after T1.6** (chosen), so the drift check is part of `pnpm check` before CI exists.
2. With the next task that adds a command.

## Decision

The maintainer chose in a question dialog on 2026-12-05: "tauri-specta (Recommended)" and "T1.6 dan keyin alohida (Recommended)" (separately, after T1.6).

1. **tauri-specta generates the TypeScript side of every app command.**
   - Pins: tauri-specta `=2.0.0-rc.29` (features `derive`, `typescript`), specta `=2.0.0-rc.28` (`derive`) and specta-typescript `=0.0.15`. They move together, because tauri-specta pins specta exactly.
   - Tauri's `specta` feature comes with it.
   - This is a pre-release exception to §5's "current stable versions", approved by the maintainer as for the grid (ADR-0005). It is reviewed when tauri-specta or specta publishes a stable 2.0.
2. **The `paste` advisory.**
   - The task that wires the generator in first checks for a tauri-specta release without `paste`, and uses it if there is one.
   - Otherwise it adds an ignore entry for RUSTSEC-2024-0436 to `deny.toml`, with a reason, an expiry date at most three months ahead, and a `KNOWN_ISSUES.md` entry.
   - The entry goes when a release without `paste` is adopted. `paste` is a build-time macro crate; the advisory says unmaintained, not vulnerable.
3. **Wiring, a separate task right after T1.6, before the rest of Checkpoint B:**
   - The bindings are generated into one file under `apps/desktop/src/ipc/` and committed. It replaces the handwritten wrappers and the `CommandError` type in `commands.ts`; the type guard stays (point 5).
   - Bindings are exported by an explicit step, never at app start-up. A Rust test fails when the committed file differs from a fresh export, so `pnpm check` and CI catch drift.
   - The generated file is excluded from Prettier, because its output is not Prettier-formatted. ESLint keeps checking it; if a later version fails ESLint, the exclusion and its reason go into ADR-0009.
   - The handler is built from one list of commands (`collect_commands!`), the same list that is exported. The builder is kept for the whole run: a `static` or leaked once, because of the 2024-edition borrow.
   - KI-10 closes with that task.
4. **Settings:**
   - **The default error mode ("Throw").** Framework failures, such as an ACL refusal, reject with a plain string. The Result mode would type them as `CommandError`, and its helper fails ESLint.
   - **Serde phases on (the default).** The UI types a channel with the binding's own type. That type is the deserialize phase, the looser one here, until upstream types channel payloads with the serialize phase.
5. **The UI keeps the `isCommandError` type guard** for every rejection, because a rejection is a `CommandError` only when the command itself failed (measured).
6. **64-bit integers.**
   - No global cast to `number`: the default refusal stays, so each `i64` and `u64` that crosses IPC gets an explicit decision.
   - Values that can pass 2^53, such as cell values (§7.5: unsigned BIGINT and DECIMAL as strings), are strings on the wire, with the serde change and the type override together.
   - Counts and sizes that stay below 2^53 get a number override with a comment.
7. **Upgrades.**
   - The next tauri-specta release removes `#[specta::specta]` from commands and needs Tauri's command metadata (Tauri 2.13.0 or later).
   - Each upgrade updates ADR-0001's pinned versions, regenerates the bindings and runs the drift check.
   - If the specta project stops publishing, the fallback is option 2: the serde types can derive `ts_rs::TS` instead (the spike derived both from the same types).

## Consequences

- ADR-0001: the IPC types row is decided by this ADR. ADR-0002 gets an update.
- No dependency changes on `main` now. The wiring task adds the three crates, Tauri's `specta` feature, and the `deny.toml` entry from point 2 if it is still needed. It also closes KI-10.
- The release binary grows by about 0.3 MB.
- Command signatures must stay within what tauri-specta can express. A shape it cannot export fails the export step, and the command is changed or the case gets an ADR.

## What was verified, and what was not

Verified on 2026-12-05, with the results above:
- the generated types of both generators against the serde output, with `tsc`, Prettier and ESLint, in their default and configured forms; specta's per-field overrides;
- the drift check with a renamed command argument;
- three release builds, and the tauri-specta build in the running app on Windows 11: channels, a command error, an ACL refusal and 64-bit values;
- the dependency trees for Windows, Linux and macOS, `cargo deny`, and clippy with every feature combination.

Not verified:
- Linux and macOS at run time or build time: neither generator has platform code, but nothing was built there;
- Tauri events (`collect_events!`), tauri-specta's `mocks()` helpers for Vitest, and its semantic types;
- a setup in which the generator is a dev-dependency only. For ts-rs that means `cfg_attr(test, derive(TS))`; for tauri-specta the release build would also need Tauri's own handler and a second command list;
- the next tauri-specta release (only its merged pull request was read);
- serde string representations for 64-bit values together with a type override;
- compile time as a benchmark.

## Update in T1.6, IPC bindings (2026-12-05)

The wiring task from point 3, run right after T1.6d.

- **No release without `paste` yet.** On 2026-12-05 the crates.io index still listed tauri-specta 2.0.0-rc.29, specta 2.0.0-rc.28 and specta-typescript 0.0.15 as the latest versions, and tauri-specta and specta still depend on `paste`. So the pins from point 1 were added, with Tauri's `specta` feature.
- **The advisory entry (point 2).**
  - `deny.toml` ignores RUSTSEC-2024-0436 with `expiry = "2027-03-05"` and `allow = ["specta", "tauri-specta"]`; both fields are part of cargo-deny 0.22.3.
  - Tested with changed copies of the configuration: with a past expiry date, and with `tauri-specta` left out of `allow`, `cargo deny check advisories` failed again. Without the entry it fails as in the spike.
  - The entry is KI-13.
- **Wiring (point 3).**
  - `apps/desktop/src-tauri/src/ipc.rs` holds the one `collect_commands!` list, the handler with the builder leaked once, and the tests.
  - The export step is `pnpm ipc:bindings`. It runs the ignored test `ipc::tests::export_bindings`, which writes `apps/desktop/src/ipc/bindings.ts`, with a first line that names the command.
  - The drift check is `ipc::tests::committed_bindings_match_a_fresh_export`, part of `cargo test`. It failed before the file existed, and passes with the committed file.
  - The file is excluded from Prettier, which reports it unformatted when not excluded. ESLint and `tsc` pass on it without changes.
  - `commands.ts` is gone. Its type guard is now `apps/desktop/src/ipc/command-error.ts`, and the help menu calls `commands.openLogFolder()`.
- **`CommandError` has two phases.**
  - Although the Rust type is only serialized, specta exports `CommandError_Serialize` (`detail?: string`), `CommandError_Deserialize` (`detail?: string | null`) and their union `CommandError`.
  - `isCommandError` narrows to `CommandError_Serialize`, the shape the Rust side sends.
- **Mutation check.** With `detail` renamed by serde on the Rust side, the drift check failed. After `pnpm ipc:bindings`, `tsc` failed in `HelpMenu.tsx` (TS2339, `detail` does not exist), where the UI reads it.
- **In the running app.** The release build was started through File Explorer on Windows 11, and "Open log folder" was chosen in the help menu. The log file got "opening the log folder …" with no error, and a File Explorer window showed the log folder.
- **Size.** `noila.exe` is 13,147,648 bytes, 295,424 bytes more than the build from `main` before this task (12,852,224).
- **Not verified:** Linux and macOS, as before. The ACL refusal and channels were not checked again; the spike measured them with the same versions.
