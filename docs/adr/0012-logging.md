# ADR-0012: Log file, redaction and the first IPC command
- Status: accepted
- Date: 2026-12-04
- Amended: 2026-12-04, after the maintainer reported that "Open log folder" opened nothing. Windows now starts `explorer.exe` (see "Opening the folder"). Its check in a normally started app is recorded under "What was verified".

## Context

T1.5 adds logging (MASTER.md §13): a rotating file log with redaction, and an "Open log folder" action. §7.10 asks for `tracing` to a rotating file in the app log directory, a redaction layer that removes secrets, and SQL text only at debug level, never with parameter values that could be credentials. §5 lists `tauri-plugin-log` among the shell plugins. R6 keeps secrets out of logs. "Open log folder" is the first command the webview calls, so it also fixes the error shape of §7.6 and how app commands are permitted.

The maintainer chose two points in a question dialog:
1. **Logging design: "tracing + log plugin (Recommended)".** Rust code logs with `tracing`; the events go through `tauri-plugin-log` to a size-rotated file in the OS log folder; our redaction runs in the plugin's formatter.
2. **Place of "Open log folder": "Status bar menu (Recommended)".** A small help menu in the status bar, next to the theme menu.

The other choices below are small and reversible, so the agent made them (CLAUDE.md).

## Options considered

**Logging pipeline** (maintainer's choice 1)
- **`tracing` macros, forwarded to the `log` crate, written by `tauri-plugin-log`** (chosen). With no `tracing` subscriber installed, tracing's `log` feature hands each event to the `log` crate, whose global logger is the plugin's. Libraries that log with `log` (Tauri, tao, wry) land in the same file. The plugin provides the OS log folder and size-based rotation, and can later receive log lines from the webview through its own command.
- **`tracing-subscriber` with `tracing-appender`**: not chosen. `tracing-appender` rotates by time, not by size, so the size limit would be our own code, and the webview would need a separate path.

**Redaction**
- **A formatter that redacts the whole formatted line** (chosen), in `apps/desktop/src-tauri/src/redact.rs`. The plugin's `Builder::format` applies it to every target (the file, and standard output in debug builds). Rules, in order:
  1. PEM private key blocks;
  2. the password in the user info of a URL (`postgres://alice:[REDACTED]@host`);
  3. quoted passwords in SQL (`PASSWORD '…'`, `SET PASSWORD FOR u = '…'`, `IDENTIFIED BY '…'`);
  4. `key=value` and `key: value` pairs whose key names a secret (`password`, `pwd`, `passphrase`, `secret`, `token`, `api_key`, `private_key`, `credentials`, `authorization` and keys that end in one of these, such as `db_password` or `client_secret`); quoted values, JSON, Rust `Debug` output and tracing fields included;
  5. `Bearer` tokens elsewhere;
  6. JSON Web Tokens;
  7. AI provider keys in the formats of MASTER.md §8.1 (`sk-`, `gsk_`, `xai-`, `AIza`).
- When a rule matches more than the secret, the extra text is lost; that is preferred to a leak. Examples: MySQL's "using password: YES" becomes "using password: [REDACTED]", and `token_count=5` is redacted. Words that only contain a secret word, such as `max_tokens` or `passwordless`, are kept.
- If the rules cannot be built, the whole line is replaced, so nothing unredacted is written.
- This is a guard against mistakes, not a proof: a secret in an unexpected format is not recognized (KI-12). Code must still not log secrets.
- **Redacting registered secret values** (each secret the app loads is replaced wherever it appears): not now. No secret is loaded before the credential store (§7.8). It can be added then.
- **A `tracing` layer that drops fields named like secrets**: not chosen. It would not cover text inside messages or lines from libraries that use `log`.

**File, size and level**
- **`noila.log` in the plugin's OS log folder** (chosen): `%LOCALAPPDATA%/dev.noiladb.noila/logs` on Windows, `~/.local/share/dev.noiladb.noila/logs` on Linux, `~/Library/Logs/dev.noiladb.noila` on macOS (paths from the plugin's documentation; only Windows was seen). Logs are machine-specific, so the local folder on Windows is right, unlike the app database in the roaming folder (ADR-0011).
- **5 MB per file, five files** (maintainer's choice 1): `max_file_size` is 5 × 1024 × 1024 bytes, and `RotationStrategy::KeepSome(4)` keeps four rotated files next to the active one. The plugin counts only rotated files in `KeepSome`, so four gives five files in all. Rotated files are named `noila_<UTC date and time>.log`.
- **Line format** `2026-12-04T13:13:40.592Z INFO  noila: message`: UTC time with milliseconds, the level, the target and the message. UTC avoids the local-offset lookup, which can fail on Linux in multi-threaded programs. The plugin's own `timezone_strategy` and `with_colors` would replace our formatter, so the builder calls `format` last.
- **Level:** info and above in release builds, debug and above in debug builds. SQL text is logged only at debug level (§7.10), so release builds do not write it.
- **Start-up:** the logger is installed first in the `setup` hook. If the log file cannot be opened, the app still starts, and the message goes to standard error; a missing log file is no reason to refuse to run. For the same reason the plugin's own `build()` is not used: its setup error would stop the app. `Builder::split` gives the logger, which we install ourselves.
- If the app database cannot be opened, the reason is now written to the log file before the app exits (KI-9).

**The plugin's command for the webview**
- **Not registered now** (chosen). `split` also returns the plugin's `log` command, which lets the webview write log lines. The UI does not log yet, so the command is not registered and no `log:` permission is granted. It is added, with its permission, when the UI needs it.

**Opening the folder**
- **Windows: `explorer.exe` with the folder, from a Rust command** (chosen in the amendment). The command starts `%SystemRoot%/explorer.exe` with the folder as one argument in double quotes, so spaces and commas in the path are not read as separators. explorer.exe hands the folder to the running File Explorer and exits; its exit code is not meaningful (1 on success), so it is only collected on a separate thread.
- **Linux and macOS: the `open` crate** (chosen). `open` 5.4.5 (MIT) is the crate `tauri-plugin-opener` uses inside: `xdg-open` and similar launchers on Linux, `/usr/bin/open` on macOS. It is a dependency on those platforms only.
- **The `open` crate on Windows** (first version, replaced). With its `shellexecute-on-windows` feature, `open::that_detached` calls the Windows Shell function `SHOpenFolderAndSelectItems` with the folder as its own item. On the maintainer's machine it returned success but opened no window: the maintainer reported that nothing opened, and so did the agent's tries, from the app started in its sandboxed shell (with the command on a worker thread and on the main thread) and from a test program started outside the sandbox. `explorer.exe` with the same folder, started outside the sandbox, opened it each time.
- **`tauri-plugin-opener` 2.7.3**: tried first and dropped. On Linux it depends on `zbus` 5, and `cargo deny` reports three of zbus 5's crates as unmaintained (RUSTSEC-2026-0370 and two siblings: merged into zbus 6). No opener release uses zbus 6 yet. Using `open` directly avoids the plugin's D-Bus code, needs no advisory exception and gives the webview nothing. When the webview needs to open links in the system browser (§7.6), the opener plugin is added and this advisory is decided then.
- The command is synchronous, so Tauri runs it on the main thread; it only starts a process, which is quick.
- The command creates the folder if it is missing, logs the request at info level, and on failure logs the error and returns a structured error.

**IPC error shape and permissions**
- **`CommandError` `{ code, message, detail? }`** (`apps/desktop/src-tauri/src/error.rs`), serialized in camelCase so `serverCode` and `position` fit later. `code` is a stable SCREAMING_SNAKE_CASE string (`LOG_FOLDER_OPEN_FAILED`); the UI picks its translated text by the code, and `message` is an English fallback. `detail` holds technical text and passes through redaction.
- **App commands need a permission** (chosen). `build.rs` declares `open_log_folder` in the app manifest, which makes Tauri require a permission for it like a plugin command. `capabilities/main.json` grants `allow-open-log-folder` to the main window. Without the manifest, every app command would be allowed for every window. Tauri generates the permission file under `src-tauri/permissions/autogenerated/` at each build; it is ignored by git like `gen/schemas/`.
- **TypeScript wrappers written by hand** (`apps/desktop/src/ipc/commands.ts`): `openLogFolder()` and the `CommandError` type with a type guard. MASTER.md §7.6 asks for types generated from Rust; how is decided by spike T1.6d (ADR-0007). Until then the wrappers are handwritten (KI-10).
  - Update, 2026-12-05 (T1.6, IPC bindings): replaced by the bindings that tauri-specta generates into `apps/desktop/src/ipc/bindings.ts` (ADR-0007). The type guard stays, as `isCommandError` in `apps/desktop/src/ipc/command-error.ts`. KI-10 is closed.

**UI** (maintainer's choice 2)
- A help menu (Lucide `CircleQuestionMark` icon) in the status bar, before the theme menu, with one item, "Open log folder". It is a Radix menu with `modal={false}`, like the theme menu (ADR-0010). `DropdownMenuItem` was added to the copied shadcn/ui `dropdown-menu.tsx`, without its `inset` and `variant` props.
- If the command fails, the status bar shows "The log folder could not be opened." (`role="alert"`, the detail as tooltip) until the menu is opened again. There is no toast component yet.

**Dependencies**
- `tauri-plugin-log` 2.10.2 (Apache-2.0 OR MIT), with `fern` 0.7.1 (MIT) and `log` 0.4.35 inside; `tracing` 0.1.44 (MIT) with only `std` and `log`; `regex` 1.13.2 (MIT OR Apache-2.0), already in the tree; `time` 0.3.55 (MIT OR Apache-2.0) for the time stamp, already in the tree; `open` 5.4.5 (MIT, Linux and macOS only); `serde` gains its `derive` feature. Tests only: Tauri's `test` feature (mock runtime), `serde_json`, `tempfile`. All pass `cargo deny`. The release binary grew from 11.1 MB (T1.4) to 12.9 MB.

## Decision

As chosen above. Exact versions are in ADR-0001, "Pinned versions".

## Consequences

- Every Rust log call goes through redaction, including libraries that log with `log`. New secret formats need a rule and a test in `redact.rs`.
- New app commands must be added to the app manifest in `build.rs` and granted in a capability, or the webview cannot call them.
- New commands return `CommandError`. Error codes are stable once released; the UI translates by code.
- The handwritten TypeScript wrappers must be kept in step with Rust by hand until T1.6d (KI-10). Since 2026-12-05 they are generated (ADR-0007), and the list of commands is in `src-tauri/src/ipc.rs`.
- The webview has no logging command and no opener command.

## What was verified, and what was not

Verified on 2026-12-04 on the maintainer's Windows 11 machine (details in the T1.5 entry of `docs/PROGRESS.md`):
- `pnpm check` passes. The acceptance test `a_secret_logged_through_tracing_is_redacted_in_the_log_file` builds the plugin's logger with the same builder as the app (mock runtime, a file in a temporary folder), installs it as the global logger, logs four secrets with the `tracing` macros and finds none of them in the file, with each line in the expected format. With redaction removed from the formatter, this test and the rotation test fail.
- With a 200-byte limit, the rotation test writes 40 lines and finds exactly five files, all redacted, with the newest lines in `noila.log`.
- 10 unit tests of the rules in `redact.rs`, including text that must stay unchanged and the accepted over-redaction above.
- `pnpm tauri dev` wrote `noila.log` with the start-up lines; the release build wrote the same lines and no debug lines. These runs were started from the agent's tools, and their files appeared under the package folder of the agent's host app (`%LOCALAPPDATA%/Packages/<host app>/LocalCache/Local/dev.noiladb.noila/logs`), not in the real `%LOCALAPPDATA%/dev.noiladb.noila/logs`: Windows redirects the app-data writes of programs started from a packaged (MSIX) app. A normally started Noila writes to the real folder.
- In the running dev app, the help menu opened and "Open log folder" reached the Rust command (its log line), which returned without error.
- **"Open log folder" in a normally started app on Windows**, with `explorer.exe` (T1.5 check, 2026-12-04). The release build, rebuilt with the fix and started through File Explorer like a double-click, opened File Explorer on `%LOCALAPPDATA%/dev.noiladb.noila/logs`, on the second monitor, where File Explorer opens new windows on this machine. The maintainer confirmed that the log folder opened. Their earlier report that nothing opened came from a release build made before the fix.
- With the first version (`open` crate), nothing opened, in the agent's session and in the maintainer's try. The "location unavailable" answer that File Explorer gave to the agent's sandboxed runs is most likely explained by the redirection above: the folder those runs created existed only in the host app's package folder.

Not verified:
- Linux and macOS, including their log paths and launchers (KI-11).
- Rotation at the real 5 MB size, and what happens to rotated files when two instances of the app write the same log.
- What the user sees when the app database cannot be opened (KI-9): now logged, but no message is shown.

## Update in T1.9 (2026-12-07)

- The code that starts `explorer.exe` moved to `launch.rs`, so that `open_external_link` uses it too; on Linux and macOS both commands use the `open` crate through the same module (ADR-0015). `tauri-plugin-opener` is still not used.
- The redaction test no longer installs the plugin's logger as the process's global logger: it registers it for its own thread through `test_support.rs`, because the updater tests also check log lines and the `log` crate allows one global logger per process. Its assertions are unchanged.
- Failed update steps are logged at error level as `update <step> failed (<code>): <detail>`, with the redacted detail; `open_external_link` logs only the host of a URL.
