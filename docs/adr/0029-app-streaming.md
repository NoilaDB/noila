# ADR-0029: Streaming results to the webview
- Status: accepted
- Date: 2026-12-16

## Context

T3.1 (MASTER.md §13) is split into T3.1a, the driver (ADR-0028), and T3.1b, the app. This ADR is T3.1b's: the `execute` command, the Tauri `Channel`, backpressure from the webview, "load more" and the transport rules of §7.3. The AC of T3.1 asks for integration tests for every fixture type, and that memory stays bounded while 1,000,000 rows stream, measured.

What shaped the decision:

- **§7.3.** Results travel in chunks of 1,000 rows over a `Channel`; the webview never holds an unbounded result; the row limit is 1,000 by default, with "load more"; integers beyond 2^53 and all decimals travel as strings; binary values as their length and a preview, and the full value is fetched on demand.
- **Tauri's `Channel` has no backpressure.** In Tauri 2.13, `Channel::send` returns at once. A message under 8,192 bytes of JSON is run in the page with `eval`. A larger one waits in the app's process, in Tauri's channel queue, until the page fetches it. A page that falls behind therefore makes the app's process grow; the test below measured 28 MiB in 4 seconds.
- **The driver reads the next row only after the sink has taken the chunk** (ADR-0028). So if the sink waits for the webview, the server waits too, held back by TCP. The server's `net_write_timeout` is 60 seconds by default; after it, the server drops a connection that it cannot write to.
- **The session manager gives each command 60 seconds** and then marks its session lost (ADR-0026). That suits metadata, but SQL that the user runs may rightly take longer.
- **§7.10.** SQL text is logged only at debug level. Server errors quote the SQL near the error.
- **The maintainer's decision.** On 2026-12-16 the agent asked how "load more" should work, and the maintainer chose "Qayta ishga tushirish (Recommended)". "Load more" runs the query again with a larger limit and adds the next 1,000 rows. It is only for SELECT statements that the app writes and may run again, as in Phase 3's table view. SQL that the user writes is decided in Phase 4. The rows may differ if the data changed. The other options were:
  - keeping the rows that the driver reads past the limit in the app's memory;
  - keeping the statement open on the server. This holds metadata locks and is dropped after `net_write_timeout`.

## Options considered

| Question | Options | Chosen |
|---|---|---|
| Backpressure | none; the webview pulls each chunk with a command; credits: the webview acknowledges each chunk, and a few may be on their way | credits, 2 chunks |
| Where the execution's outcome goes | the command's return value; the last event of the channel | the channel: the command returns when the last event has been sent, which may still be on its way, so the page can miss nothing only by waiting for the event |
| Cells on the wire | a tagged object per cell; plain JSON values, typed by the column; a binary encoding | plain JSON values; a binary encoding is for T3.7 to measure if JSON is too slow |
| Time limit for SQL | the 60-second command timeout; a timeout that restarts with each chunk; none until T4.4 | none until T4.4: a statement may compute for minutes before its first row |
| The full value of a binary cell | fetched now from values kept in the app; later, with the cell viewer | later (KI-44): whether to keep values or read them again depends on the viewer and on editing |

## Decision

1. **The command.** `execute(sessionId, sql, options, onEvent)` runs SQL on a tab session (§7.2) through `Sessions::run_sql`. It sends these events over `onEvent`, in order:
   - `started { executionId }`;
   - for each statement, `resultStarted { columns }` and `rows { rows }` if the statement returns rows, then `statementEnded { status }`;
   - last, `finished { statements, elapsedMs }` or `failed { error }`.

   Every outcome is an event, including "the session is not open" and "the session was lost". The command itself fails only when Tauri cannot deliver to the channel. The execution's ID comes from Rust. The code is in `apps/desktop/src-tauri/src/execute.rs`.
2. **Backpressure.**
   - At most `ROWS_IN_FLIGHT`, 2, chunks are sent and not yet acknowledged. The page calls `acknowledge_rows(executionId)` when it has taken a chunk, and only then does the next chunk go.
   - The app counts the unacknowledged chunks. An acknowledgement gives back the credit of one of them, so an extra or late acknowledgement adds nothing; `acknowledge_rows` succeeds for it too.
   - A page that acknowledges nothing for `ACK_TIMEOUT`, 30 seconds, ends the execution with `DB_RESULT_DELIVERY_FAILED`. That is shorter than the server's `net_write_timeout`. The driver then reads the rest of the batch and drops it (ADR-0028).
3. **Row limit and "load more".**
   - `options.rowLimit` is the most rows of each result set to send. It is required: the webview decides, with 1,000 as the default (`DEFAULT_ROW_LIMIT` in `src/results/execute.ts`).
   - `options.skipRows` is the number of rows at the start of each result set that the driver reads but the app does not send. The driver's limit is the sum of the two.
   - A status's `rows` counts the rows sent, and `truncated` says that more rows follow them.
   - `loadMore(query, result, step)` in `src/results/execute.ts` runs the query again with `skipRows` set to the rows held and `rowLimit` set to `step`, and adds the rows it gets. It takes only a `RerunnableQuery`, which app code makes for a SELECT that it wrote. It fails with `NOTHING_MORE_TO_LOAD` when the result is not truncated, and with `RESULT_CHANGED` when the query now returns other columns or several results (KI-48).
4. **Transport (§7.3).** A cell is a plain JSON value; the column's type says what it means. The code is in `src/execute/cells.rs`.

   | Value | On the wire |
   |---|---|
   | NULL | `null`, never an empty string |
   | An integer within ±(2^53 − 1), YEAR | a number |
   | An integer beyond that | its decimal text |
   | DECIMAL, text, JSON, ENUM | the server's text |
   | FLOAT and DOUBLE | a number with the fewest digits that read back as the same value: FLOAT 0.3 is `0.3`, not `0.30000001192092896` |
   | A FLOAT or DOUBLE that is not finite | text. serde would write `null`, which means NULL here |
   | DATE, TIME, DATETIME, TIMESTAMP | text with zero parts kept, such as `0000-00-00` and `-838:59:59`, and six fraction digits when there is a fraction (KI-45) |
   | BIT | its digits, the column's width of them, such as `00000101` |
   | SET | an array of its members |
   | Binary | `{ byteLength, preview }`, the preview being the first 64 bytes in lowercase hex |
   | Geometry | `{ srid, byteLength, preview }` of its WKB |

   A status's `affectedRows` is a number. Its `lastInsertId` is text, because an AUTO_INCREMENT BIGINT UNSIGNED can pass 2^53. Its `warnings` is a number or `null` (ADR-0028).
5. **Typing.** The bindings type a cell's numbers and the counts as `number`. Each uses `u32` as its stand-in (ADR-0007 point 6), because specta refuses `i64` and exports `f32` and `f64` as `number | null`. A cell's integers, FLOATs and DOUBLEs are one variant, `Cell::Number`, so that the union has `number` once, as ESLint requires of the bindings too. The page reads events with the deserialize phase of the generated types (ADR-0007), whose optional fields `src/results/execute.ts` reads as `null`.
6. **No time limit for SQL until T4.4.** `Sessions::run_sql` runs without the command timeout; only an error that ends the session marks it lost (KI-46).
7. **Logging (§7.10).** A failed SQL command is logged at info level by its code only. Its message, which may quote the SQL, is logged at debug level.
8. **Error position.** `CommandError` gains `position: { kind: "line", line } | { kind: "offset", offset }`, from the server error's position, as its documentation planned for the first command that runs SQL. The MySQL driver does not read a position from MySQL's messages yet; that is T4.3.

## Consequences

- T3.2's grid builds on `execute` and `loadMore` in `src/results/execute.ts`. The webview holds what it asked for: a result set up to its row limit, and more only when the user loads more.
- Each chunk costs an IPC call for its acknowledgement: 1,000 calls for 1,000,000 rows. In the test this did not show in the throughput; T3.7 measures it in a release build.
- T3.6 adds the full value of binary cells (KI-44). T4.4 adds cancelling and timeouts (KI-46), which also end a cut result early (KI-40). T3.3 pages a table's rows by its key (KI-48).
- A webview that stops taking chunks ends the execution after 30 seconds; the result is reported as failed. No UI can stop taking chunks yet.

## What was verified, and what was not

Verified, on Windows 11 with WebView2 159.0.4402.55, in debug builds:

- **Unit tests** (`src/execute/tests.rs`, 21 tests, with a fake session and `Channel::new`):
  - the wire form of every `DbValue` kind, including the 2^53 limits, `u64::MAX`, shortest floats, NaN and infinity, zero dates, TIME with sign and fraction, BIT widths 1 to 64, and binary and geometry previews;
  - the order of the events of a batch, and the driver's options;
  - row limits on several result sets;
  - "load more" across a chunk, in the middle of one, and with fewer rows than were skipped;
  - with the clock paused: nothing more after 2 unacknowledged chunks, one chunk for each acknowledgement, extra acknowledgements ignored, the 30-second end, and the session still usable after it;
  - a failing statement with its server code and position;
  - a session that is not open, or was lost, without reaching the driver again;
  - SQL that runs three times longer than the command timeout;
  - a window that is gone;
  - a failed statement's message, which held a password, logged only at debug level.
- **Vitest** (`src/results/execute.test.ts`, 10 tests): collecting events into statements, acknowledging each chunk, events that come after the command returned, a failed run, a refused command, and `loadMore`'s arguments, its result and its three failures.
- **End to end** (`int_execute` in `pnpm check:int`), the app built for WebDriver against MySQL 8.4.13:
  - every column of `all_types` arrives as the rule above makes the driver's values, with eleven values written out;
  - "load more" returns ids 1,001 to 2,000 after 1 to 1,000;
  - a failing batch ends with server code 1146;
  - 1,000,000 rows (62.1 MiB of JSON) arrived in order. The page held its acknowledgements for 2 seconds, and was busy without taking messages for 4 seconds. The app's process grew by 0.8 MiB, and 1 chunk came while the acknowledgements were held (`docs/perf.md`).
- **Mutations**, each restored afterwards:
  - without the credit, two unit tests failed, and in the app 200 chunks came while the acknowledgements were held, and the process grew by 28.0 MiB;
  - without the 2^53 check, and without the skip, one unit test failed each;
  - with the message logged at info level, the logging test failed.

Not verified:

- Linux and macOS, whose CI runs `int_execute` on Linux;
- release builds and throughput, which T3.7 measures;
- the webview's own memory, which T3.7 measures with the grid;
- results through an SSH tunnel;
- MariaDB through the app, whose values the driver's tests cover (ADR-0028).
