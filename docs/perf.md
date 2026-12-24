# Performance

Measurements against the budgets of MASTER.md §11.5, newest first. Each entry says what was measured, where, and with which command, so that it can be measured again.

## The release build against the budgets (T3.7, 2026-12-24)

Measured by `pnpm perf` on Windows (ADR-0035), which takes about 5 minutes when the app's dependencies are already built: it builds the app in release for WebDriver, runs `perf_app` in `apps/desktop/src-tauri/tests` and `int_execute` against it, and then builds the installer. The computer should do nothing else meanwhile, and nothing may cover the app's window: a covered window draws fewer frames. The benchmark stops if it sees 50 a second or fewer without scrolling.

Release build, Windows 11 Pro on the maintainer's machine, which is **a fast workstation and not the mid-range laptop of the budget**: Intel Core Ultra 9 285 (24 cores), 192 GB of memory, NVMe SSD, NVIDIA GeForce RTX 5090, 2560x1440 at 120 Hz. WebView2 159.0.4402.78, MySQL 8.4.13 in a local Docker container.

| Budget (§11.5) | Measured | Result |
|---|---|---|
| Cold start under 2 s on a mid-range laptop | First content 0.52 s after the process started (median of 5; 0.58 s with a new webview profile) | Met on this machine; not measured on a laptop, nor after a restart of Windows (KI-67) |
| Smooth scrolling on a 1,000,000-row table | 119 to 120 frames a second on a 120 Hz display, p95 8.4 ms, no long tasks | Met, for a page of 5,000 rows |
| Webview memory stays bounded | Through all 1,000,000 rows, in 200 pages: at most 287 MB, and 154 MB 20 s later | Met; large texts are not bounded (KI-47) |
| Idle memory under 250 MB | 92 MB private working set; 387 MB if the shared memory is counted once for each process | Met by the first measure, missed by the second (KI-67) |
| Windows installer under 30 MB | 8.7 MB | Met |
| Keyboard navigation and ARIA labels | Nothing to measure: component tests and `int_smoke` find the tree, tabs, grid and dialogs by their roles and use keys | Not checked with a screen reader |

Details, from the run on the final code; an earlier run of the same day is in parentheses where it differs by more than a tenth:

- **Start.** From the process's start, as Windows records it, to the page's first contentful paint, which is also its largest. The connection was then in the tree. First start: 577 ms. The next five: 519, 524, 533, 518 and 538 ms. Windows had the program's files in memory each time.
- **Memory** is the sum over the app's process and all of its WebView2 processes. The private working set is the memory in RAM that no other process shares; the working set counts shared memory, such as the code of WebView2, once for each process.

| When | Private working set | The app's process | The page's process | Other WebView2 processes | Working set |
|---|---|---|---|---|---|
| 20 s after a start, nothing open | 92 MB | 6 MB | 24 MB | 62 MB | 387 MB |
| A page of 5,000 rows, after 9 s of scrolling | 187 MB | 7 MB | 106 MB | 73 MB | 514 MB |
| After page 50 | 243 MB | 8 MB | 162 MB | 74 MB | 571 MB |
| After page 100 | 283 MB | 8 MB | 200 MB | 74 MB | 611 MB |
| After page 150 | 287 MB | 8 MB | 205 MB | 74 MB | 615 MB |
| After page 200, the last | 278 MB | 8 MB | 194 MB | 75 MB | 606 MB |
| 20 s later | 154 MB | 8 MB | 75 MB | 71 MB | 480 MB |

- **Scrolling.** The benchmark moves the grid's scroll position by a number of rows in each frame, for 3 s, up and down a page of 5,000 rows:

| Rows a frame | Frames a second | p95 | Slowest frame | Frames over 33 ms |
|---|---|---|---|---|
| 0, for comparison | 120 | 8.4 ms | 8.6 ms | 0 |
| 1 | 119 | 8.4 ms | 25.0 ms (41.7 ms) | 0 (2) |
| 10 | 120 | 8.4 ms | 8.5 ms | 0 |
| 100 | 120 | 8.4 ms | 8.5 ms | 0 |

- **Loading**, from the click until the rows are drawn, on the table of 1,000,000 rows: its first 1,000 rows in 60 ms with a new session (71 ms), and a page of 5,000 rows in 38 ms. With "Next page" through the whole table, the first 20 pages took a median of 37 ms and the last 20 of 103 ms. After that, the first page took 36 ms again, so the place in the table makes the last pages slower, not what the app showed before (KI-68). These times include reading the table's key before each page (KI-58).
- **Large texts.** 1,000 rows with a text of 65,536 bytes each, 66 MB in one chunk: 976 ms. The private working set was 156 MB before, 559 MB at the highest reading (256 MB in the earlier run; about one reading a second misses short peaks), and 243 MB 20 s later (KI-47).
- **Streaming**, the test of T3.1b below on the release build: 1,000,000 rows in 8.1 s with 6 s of pauses (12.4 s in the debug build), so about 2 s without them. The app's process grew by 0.7 MiB, and 1 chunk came while the acknowledgements were held. JSON is fast enough: no binary encoding is needed (ADR-0029).

Not measured: a laptop, a start after a restart of Windows, scrolling with a mouse wheel or a touchpad, a display with another scale, a slow link or an SSH tunnel, a tree with thousands of tables (KI-35), Linux and macOS. The measured build has the smoke test's configuration: a debugging port and its own data directory (ADR-0025).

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

Not measured then: release builds, the webview's own memory and the grid, which T3.7 measured (above). Not measured yet: Linux (CI runs the test there) and macOS.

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

Not measured yet: release builds of this test, Linux and macOS, and results through an SSH tunnel. The grid is measured above (T3.7). The app's path to the webview is measured above (T3.1b).
