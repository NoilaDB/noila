# ADR-0028: Streamed execution in the MySQL driver: values, chunks, the row limit and each statement's status
- Status: accepted
- Date: 2026-12-16

## Context

T3.1 (MASTER.md §13): "Streaming execution. `execute_stream` with chunks over a `Channel`, backpressure, row limit and "load more", transport rules from §7.3. AC: integration tests for every fixture type; memory stays bounded while streaming 1M rows (measured)." §7.3: results travel in chunks of 1,000 rows by default, with a default row limit of 1,000 and "load more"; integers beyond 2^53 and all decimals travel as strings, and binary values as their length plus a preview. §7.5 lists the values that must survive: zero dates, BIT, JSON, ENUM and SET, unsigned BIGINT, DECIMAL as text, BLOB, geometry as WKB, and NULL apart from the empty string.

T2.1 fixed the shape (ADR-0017): `execute_stream(sql, options, sink)` takes SQL that may hold several statements; the sink gets `begin_result`, then `rows` per chunk, then `end_statement` with a `StatementStatus` taken when that statement ends. The sink's methods are async, which is how a slow receiver slows the driver down. ADR-0004 point 5 adds two rules for this task: every result is finished with `drop_result()`, so that an error in a later statement of a batch is reported for that batch and not for the next query; and affected rows, warnings and info are taken at the end of each statement. ADR-0017 left one question for T3.1: how "load more" continues a result.

T3.1 is two days of work, so it is split, as §13 asks for tasks larger than a day:
- **T3.1a**, this ADR: the driver. `execute_stream` on MySQL and MariaDB, the values of every fixture type, chunks, the row limit, statuses, errors, and the memory measurement with 1,000,000 rows.
- **T3.1b**: the app. The `execute` command with a Tauri `Channel`, backpressure from the webview, "load more", and the §7.3 transport rules, measured end to end. It decides "load more", because that depends on where the rows are kept.

The maintainer started T3.1 on 2026-12-16 while Checkpoint D waits for their tests ("Ha, T3.1ni boshla"), on a branch whose pull request is not merged until Checkpoint D passes.

What was found in `mysql_async` (commit `f5fe460`, ADR-0019):
- `query_iter` sends the SQL as one text query; a text result's values arrive as bytes, or NULL. Each column's metadata has its type, its flags (`UNSIGNED`, `ENUM`, `SET`), its character set (63 is binary) and, for a BIT, its width in bits. This tells VARCHAR in a binary collation (text) from VARBINARY (bytes), which the T1.6a spike found that `sqlx` could not (ADR-0004).
- `QueryResult::next()` returns `None` at the end of a result set only after it has read the reply of the next statement in the batch. The connection keeps the last OK packet: a result set's end-of-rows packet, with its warnings, is replaced when the next statement has no result set, because its reply is an OK packet too. No public method reads a result set's end without moving on.
- An error in that next reply comes out of the same `next()` call as an error in a row, so the two cannot be told apart.
- A `QueryResult` that is dropped unread is read by the connection's next query, which then reports its errors.

## Options considered

1. **Text protocol for every statement, values read by their column's metadata** (chosen). One path for single statements and batches; every value is the server's own text or bytes, so nothing is rounded.
2. **Prepared statements (binary protocol), with typed values.** Not chosen: a prepared statement holds one statement, many statements cannot be prepared, and a batch would need the statement splitting of T4.2.
3. **Patching `mysql_async` to read a result set's end before the next reply.** Not chosen now: a patch is copied code that needs the maintainer's approval (ADR-0004 point 4). The loss it fixes is reported honestly instead (point 4 below), and T4.2 removes it by running statements one at a time.

For the rows past the row limit:
- **Read and drop them** (chosen). The statement ends at once, its locks go, and the session can run the next command or statement of the batch.
- **Pause at the limit until the user asks for more.** Not chosen: the statement would stay open on the server while the user decides, holding its metadata locks, which block DDL on those tables and, behind the DDL, every other query on them; and after `net_write_timeout` (60 s by default) the server drops the connection.
- **Stop the server with `KILL QUERY`.** The right way to stop early, but cancelling is T4.4 (§7.4); until then the cost is recorded in `KNOWN_ISSUES.md`.

## Decision

1. **`execute_stream` runs SQL as one text query** (`query_iter`), which may hold several statements. Statement timeouts (`ExecOptions::timeout`) return `DbError::NotSupportedYet` until T4.4 adds `max_execution_time` and `max_statement_time` (§7.4).
2. **Values come from the column metadata** (`values.rs`), with no conversion:

   | Column | Value | Type name |
   |---|---|---|
   | TINYINT, SMALLINT, MEDIUMINT, INT, BIGINT | `Int`, or `UInt` with the `UNSIGNED` flag | the type, plus ` UNSIGNED` |
   | DECIMAL | `Decimal`, the server's text, checked to be digits | `DECIMAL` |
   | FLOAT, DOUBLE | `Float`, `Double`, parsed from the server's shortest text | `FLOAT`, `DOUBLE` |
   | BIT(n) | `Bit` with width n, from the big-endian bytes | `BIT` |
   | YEAR, DATE, TIME, DATETIME, TIMESTAMP | `Year`, `Date`, `Time`, `DateTime`; zero parts kept; a TIMESTAMP is in the session's time zone | the type |
   | CHAR, VARCHAR, TEXT in a character set | `Text`; bytes that are not UTF-8, for example after a user's own `SET NAMES`, stay `Bytes` | `CHAR`, `VARCHAR`, `TEXT` |
   | the same with character set 63 | `Bytes` | `BINARY`, `VARBINARY`, `BLOB` |
   | ENUM, SET (by their flags) | `Enum`, `Set` with its members | `ENUM`, `SET` |
   | JSON (MySQL) | `Json`, the server's normalized text | `JSON` |
   | spatial types | `Geometry`: the SRID from the first four bytes, little-endian, then the WKB | `GEOMETRY` |
   | the `NULL` literal | `Null` | `NULL` |

   On MariaDB a JSON column is LONGTEXT: its values are `Text` and its type is `TEXT`, because MariaDB names JSON only in its extended metadata, which `mysql_async` does not request (KNOWN_ISSUES.md). MariaDB's INET6, UUID and INET4 arrive as their text, typed `CHAR`, and VECTOR as its bytes, typed `VARBINARY`. Type names stay generic (`TEXT` for every TEXT size, `BLOB` for every BLOB size), because the metadata gives the size in bytes, not the declared type. A value that cannot be read fails the call with `DbError::Driver`, whose message names the column and its type, never the value.
3. **Chunks and backpressure.** Rows are read one at a time and passed in chunks of `chunk_rows` (at most 1,024 rows are reserved up front, whatever `chunk_rows` says). The next row is read only after the sink has taken the chunk, so a waiting sink stops the reads, the socket fills, and TCP slows the server down; nothing is buffered ahead.
4. **The row limit applies to each result set.** Rows past it are read and dropped, the status says `truncated`, and the batch goes on with its next statement. "Load more" is not a driver operation: T3.1b decides it.
5. **Each statement's status is its own.** A statement without a result set is reported from its OK packet before the next statement's reply is read. A result set's status comes from its end-of-rows packet: its warnings, and the affected rows, generated ID and info if the packet has them. When the next statement of the batch has no result set, that packet has been replaced, and the status says so with `warnings: None` and no other server values, rather than show the next statement's. For that, `StatementStatus::warnings` became `Option<u32>`.
6. **Errors.** The first failing statement ends the call with its error; the statements before it got their `end_statement`. A failure read right after a result set's last row may belong to the next statement, so the sink gets no `end_statement` for that result set; the server's message says where for syntax errors (`at line N`).
7. **A sink failure, or a value that cannot be read, stops the call.** The driver then reads the rest of the batch and drops it, so that the connection can run the next command, and returns the sink's error. The server still runs the batch's remaining statements; stopping them is T4.4's cancel. If reading the rest loses the connection, that error is returned and the session closes.
8. **A call whose future is dropped** leaves the connection in the middle of a reply; the next call closes the session and returns `DbError::SessionClosed` (ADR-0004 point 5, unchanged).
9. **Memory is measured in its own test target**, `int_stream_memory`, with `memory-stats` 1.2.0 (MIT OR Apache-2.0, tests only; the T1.6a spike's version) because the workspace forbids the `unsafe` code of a counting allocator. It reads the process's resident set (the working set on Windows) at every chunk.

## Consequences

- `crates/driver-mysql` gains `values.rs` (with 14 unit tests) and `execute.rs`. `execute_stream` no longer returns `NotSupportedYet`.
- `StatementStatus::warnings` is `Option<u32>` in the core.
- New known issues: a cut result is read to its end; a failed sink does not stop the rest of a batch; a result set's warnings are lost before a statement without a result set; MariaDB JSON arrives as text.
- T3.1b builds the app's `execute` command on this, and decides "load more" and the transport. T4.2 can run statements one at a time, which removes the status loss of point 5 and the error attribution of point 6; T4.4 adds `KILL QUERY`, which can end a cut result early and stop a batch.
- `docs/perf.md` starts with the streaming numbers.

## What was verified, and what was not

Verified on 2026-12-16 on Windows 11, in debug builds:
- 14 unit tests of `values.rs`: type names from types, flags and character sets; the full range of the integers; decimals; text and bytes; BIT widths; zero dates; TIME durations; fractions; JSON, ENUM, SET and geometry; refused inputs; an error message that names the column and not the value.
- `int_stream` on MySQL 8.0 and 8.4 and MariaDB 10.11 and 11.8: every column of `all_types` in its three rows, the spatial values against the server's own `ST_SRID` and `ST_AsBinary`, MariaDB's own types, `texts`, `zero_dates` and `no_primary_key`; chunks of 1,000 and of 7; the default limit, a limit of the row count and a limit of 0, with the next statement of the batch still run; an empty result; the statuses of a six-statement batch; errors in a batch and in the first statement, with the next call unaffected; a failing sink, after which the batch's INSERT ran and its failing statement did not affect the next call; a timeout refused; a dropped call that closes the session.
- Three changes to `execute.rs` each made `int_stream` fail: always reading the status after a result set, stopping at the row limit instead of reading on, and not reading the rest of the batch after a sink failure. The last one first passed, because the connection's next query reads what was left; the test now ends its batch with a failing statement, whose error then surfaced in the next call.
- `int_stream_memory`: 1,000,000 rows of `big_rows` (203 MiB of values) streamed in 8.9 s on MySQL 8.4.13 and 9.1 s on MariaDB 11.8.10, each with a 2-second pause; the process grew by 0.5 MiB and 0.3 MiB, and not during the pause. The default limit on that table took 2.7 s and 3.2 s, reading and dropping the rest.

Not verified:
- release builds, Linux and macOS (CI runs `pnpm check:int` on Linux);
- results through an SSH tunnel, and over slow links;
- MySQL 9 types such as VECTOR on MySQL, and MariaDB's `… RETURNING`, whose end-of-rows packet may carry affected rows;
- a server error in the middle of a result set's rows.
