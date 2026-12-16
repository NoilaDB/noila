# Performance

Measurements against the budgets of MASTER.md §11.5, newest first. Each entry says what was measured, where, and with which command, so that it can be measured again.

## Streaming 1,000,000 rows through the app to the page (T3.1b, 2026-12-16)

The same rows, from the driver through the app's `execute` command and a Tauri `Channel` into the page, which acknowledges each chunk (ADR-0029). Measured by `int_execute` in `apps/desktop/src-tauri/tests`, which `pnpm check:int` runs against the app built for WebDriver; `cargo test -p noila --test int_execute -- --ignored --nocapture` prints the numbers once that build is in `target/webdriver`. The page checks that the ids count up from 1 and drops the rows. At chunk 100 it holds its acknowledgements for 2 seconds; at chunk 300 it is busy for 4 seconds and takes no message at all. A thread of the test reads the memory of the app's process, where the Rust side runs, four times a second.

Debug build, Windows 11 on the maintainer's machine, WebView2 159.0.4402.55, MySQL 8.4.13 in a local Docker container:

| Build | JSON sent | Time, with the 6 s of pauses | Memory at the start | Highest | Growth | Chunks while held |
|---|---|---|---|---|---|---|
| The app | 62.1 MiB | 12.4 s | 47.8 MiB | 48.5 MiB | 0.8 MiB | 1 |
| The app without the credit (a mutation, to show what the test sees) | 62.1 MiB | 8.9 s | 47.7 MiB | 75.7 MiB | 28.0 MiB | 200 |

- "JSON sent" is the length of each chunk's rows as JSON, as a measure of what keeping them would cost. The test fails if the app's process grows by 16 MiB or more, or if more than one chunk comes while the acknowledgements are held.
- The first row is the run on the final code; an earlier run of the same test took 13.8 s and grew by 0.8 MiB too. Without the pauses, the first versions of the test streamed the rows in 6.3 s and 8.2 s, about 120,000 to 160,000 rows a second.
- Without the credit, the chunks that Rust sent while the page was busy waited in Tauri's channel queue in the app's process; with it, Rust sent nothing and the driver read nothing.
- Memory is the working set, read with `tasklist`; on Linux the test reads the resident set from `/proc`.

Not measured yet: release builds, Linux (CI runs the test there) and macOS, the webview's own memory, and the grid (T3.7).

## Streaming 1,000,000 rows in the MySQL driver (T3.1a, 2026-12-16)

§7.3 and T3.1 ask that memory stays bounded while 1,000,000 rows stream. Measured by `int_stream_memory` in `crates/driver-mysql/tests`, which `pnpm check:int` runs; `cargo test -p noila-driver-mysql --test int_stream_memory -- --ignored --nocapture` prints the numbers. The driver streams `SELECT * FROM noila_fixture.big_rows ORDER BY id` (six columns: BIGINT UNSIGNED, INT, VARCHAR, DECIMAL, DATETIME, VARCHAR with NULLs) without a row limit, in chunks of 1,000, into a sink that checks each row, drops it, reads the process's memory, and pauses for 2 seconds after chunk 100 (ADR-0028).

Debug build, Windows 11 on the maintainer's machine, servers in local Docker containers:

| Server | Values streamed | Time, with the 2 s pause | Memory at the start | Highest | Growth | During the pause | Default limit of 1,000 rows |
|---|---|---|---|---|---|---|---|
| MySQL 8.4.13 | 203.3 MiB | 8.9 s | 18.4 MiB | 18.9 MiB | 0.5 MiB | 18.7 → 18.7 MiB | 2.7 s |
| MariaDB 11.8.10 | 203.3 MiB | 9.1 s | 18.7 MiB | 19.0 MiB | 0.3 MiB | 19.0 → 18.9 MiB | 3.2 s |

- "Values streamed" counts each value's size in the core's `DbValue` plus its text, as a measure of what keeping the rows would cost. The test fails if the process grows by 32 MiB or more, or by 8 MiB or more during the pause.
- The last column is the same query with the default row limit: 1,000 rows reach the sink, and the driver reads and drops the other 999,000, so it takes about as long as reading them all (KNOWN_ISSUES.md KI-40).
- Memory is the resident set, the working set on Windows, read with `memory-stats`.

Not measured yet: release builds, Linux and macOS, results through an SSH tunnel, and the grid (T3.7). The app's path to the webview is measured above (T3.1b).
