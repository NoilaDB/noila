# Performance

Measurements against the budgets of MASTER.md §11.5, newest first. Each entry says what was measured, where, and with which command, so that it can be measured again.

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

Not measured yet: release builds, Linux and macOS, results through an SSH tunnel, and the app's path to the webview (T3.1b); the grid (T3.7).
