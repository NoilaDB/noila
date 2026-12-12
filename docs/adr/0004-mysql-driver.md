# ADR-0004: MySQL and MariaDB driver
- Status: accepted
- Date: 2026-12-04

## Context

MASTER.md §5 proposes `mysql_async` for MySQL and MariaDB, "confirmed or replaced by spike T1.6a". ADR-0001 names `sqlx` as the alternative. T1.6a compares the two "for dynamic result sets, multiple result sets, cancellation", and its AC asks this ADR to state what was measured and what was not.

What a database client needs from the driver, from the spec:
- arbitrary SQL whose result shape is unknown in advance, streamed in chunks (§7.1, §7.3);
- every data type shown without silent conversion: zero dates, BIT, JSON, ENUM and SET, unsigned BIGINT, DECIMAL as a string, BLOB, geometry, NULL distinct from an empty string, utf8mb4 (§7.5);
- several result sets from one run, with affected rows and warnings per statement (T4.3);
- cancellation with `KILL QUERY` from a side connection (§7.4, T4.4);
- TLS with rustls and the `ring` provider, in the modes disabled, preferred, required, verify-CA and verify-identity (§5, T2.3);
- no OpenSSL or native-tls (R5), and root certificates from the operating system's trust store instead of `webpki-roots` (ADR-0002, Checkpoint A).

## How it was measured

- Spike code on the branch `spike/T1.6a-mysql-driver`, pushed to GitHub and not merged: `spikes/t1-6a-mysql-driver/`, with the raw output of two full runs in `results/`.
- Drivers:
  - `mysql_async` 0.37.1, default features off, feature `default-rustls-ring`;
  - `sqlx` 0.9.1, default features off, features `mysql`, `runtime-tokio` and `tls-rustls-ring-native-roots`.
- Servers: MySQL 8.4.10 (`mysql:8`) and MariaDB 11.8.10 (`mariadb:11`), in Docker containers labeled `noila-test`, reached on 127.0.0.1 from the maintainer's Windows 11 machine.
- Test data:
  - a table with 21 column types and three rows: typical values, zero and empty values, and NULLs;
  - a table with 1,000,000 rows;
  - a procedure that returns two result sets and then runs an UPDATE.
- The same program ran every check with both drivers on both servers. `cargo deny` ran with the repository's policy on each driver alone (`--no-default-features --features ma`, `sx` or `sx-rsa`).

## Results

| Check | `mysql_async` 0.37.1 | `sqlx` 0.9.1 |
|---|---|---|
| Values of an ad-hoc query (text protocol) | The server's text for every type | The same bytes, read with `try_get_unchecked::<&[u8]>` |
| Column metadata | Type, flags (NOT NULL, primary key, UNSIGNED, BINARY, ENUM, SET, ZEROFILL), character set, decimals, display length | Name and a type name only. Character set, flags, decimals and length are private. |
| Empty result set | All 22 columns | No columns: they arrive only with rows |
| Prepared statement (binary protocol) | Typed values: integers, floats, dates, times, bytes | Raw protocol bytes; decoding them is left to the caller |
| Several statements, and a procedure call | Every result set | Every result set |
| Status of each statement | Affected rows, last insert id, warning count, info text. But read after a row set with `for_each`, the status already belongs to the next statement. | Affected rows and last insert id at the end of each statement. No warning count, no info text. |
| An error in the middle of a batch | The documented `while !is_empty()` loop ends without it. `drop_result()` returns it. If the result is dropped without `drop_result()`, the next query fails with this error. | The rows of the first statement, then the error (1146) |
| UPDATE that changes nothing | 0 affected rows, as the server counts | 1, because `CLIENT_FOUND_ROWS` is on by default; `found_rows(false)` gives 0 |
| Session after connecting | Unchanged: `time_zone` SYSTEM, the server's `sql_mode` | `time_zone` '+00:00'; `sql_mode` gains PIPES_AS_CONCAT and NO_ENGINE_SUBSTITUTION; IGNORE_SPACE is always set by a capability flag. Options turn off all but IGNORE_SPACE. |
| Streaming 1,000,000 rows (3 columns, 22.7 MB of values) row by row | 0.49 to 0.82 s; memory did not grow (8 to 14 MB process) | 0.32 to 0.53 s; memory grew by at most 0.2 MB |
| `KILL QUERY` from a side connection | The query returned 0.4 to 3.4 ms after the kill; the connection stayed usable. `conn.id()` gives the id. | The same. The id needs `SELECT CONNECTION_ID()`. |
| Dropping the future of a running `SELECT SLEEP(5)` after 1 s | The next query waited 4 s and returned the abandoned query's result: `SELECT 1` gave 0, `SELECT 2` gave 1, `SELECT 3` gave 2 | The next query waited 4 s and returned the right result |
| TLS without a certificate check | TLS 1.3, `TLS_AES_256_GCM_SHA384` | The same |
| Verify-CA without a host-name check, against MySQL's auto-generated CA (its certificate has no subject alternative name) | Fails with `NotValidForNameContext`. The skip-domain option looks for the text "NotValidForName" in the error message, which rustls 0.23.48 no longer writes. There is no hook for our own rustls verifier or configuration. | Works (`VerifyCa`) |
| MySQL 8.4's `caching_sha2_password` without TLS, after `FLUSH PRIVILEGES` empties the server's cache | Works: `mysql_common` has its own RSA code | Fails unless the `mysql-rsa` feature is on. With it, `cargo deny` reports three advisories for the `rsa` crate: RUSTSEC-2023-0071, RUSTSEC-2026-0385 and RUSTSEC-2026-0387. |
| `cargo deny` with the repository's policy | **Licenses fail.** `webpki-roots` 1.0.12 is `CDLA-Permissive-2.0`. Its `rustls-tls` feature always compiles it in; `with_disable_built_in_roots(true)` only skips it at run time. Advisories, bans and sources pass. | Pass, without `mysql-rsa` |
| OpenSSL or native-tls | None | None |
| Crates in the spike's normal dependency tree (Tokio and the spike's helpers included) | 137 | 109 (128 with `mysql-rsa`) |

Details on some rows:
- **Values.** Both drivers return the same text for every type:
  - the largest BIGINT UNSIGNED, and DECIMAL(65,30) with all digits;
  - zero dates and BIT bytes;
  - JSON text, ENUM and SET, and geometry as WKB;
  - NULL apart from the empty string;
  - Uzbek Latin, Cyrillic and emoji intact.
- **Type names in `sqlx`.** They lose information:
  - TINYINT(1) is named BOOLEAN, and a SET column CHAR;
  - MariaDB's JSON is named BLOB;
  - a `VARCHAR` with the `utf8mb4_bin` collation is named VARBINARY, like real binary data, so the caller cannot tell text from bytes.
- **`sqlx` and ad-hoc SQL.** A SQL string that is not `'static` needs the `AssertSqlSafe` wrapper.
- **MySQL and MariaDB differ when `SLEEP` is killed.** MySQL 8.4 returns the value 1 as a normal row, while MariaDB returns error 1317. A long query gives error 1317 on both.

## Options considered

1. **`mysql_async` with a license exception for `webpki-roots`** (chosen). It has the metadata, typed values and per-statement status a database client needs, and it does `caching_sha2_password` without TLS. Its pitfalls are handled by the rules below. The license exception and the verify-CA fix are the costs.
2. **A patched copy of `mysql_async`**, without `webpki-roots` and with a hook for our own rustls configuration, which would also fix verify-CA. Not chosen: it is copied code to keep in step with every upstream release.
3. **`sqlx`.** It passes the policy, and its cancellation and error handling behaved better in the tests. Not chosen. A database client would have to work around missing column information for empty results, text that cannot be told from binary, missing warning counts, raw binary-protocol values and the forced IGNORE_SPACE. Without TLS, MySQL 8's default authentication would need the `rsa` crate and its advisories.
4. **Our own protocol layer on `mysql_common`** (the MIT OR Apache-2.0 crate under `mysql_async`). Not pursued now: it means writing and maintaining a driver.

## Decision

The maintainer chose option 1 in a question dialog on 2026-12-04 ("mysql_async + istisno (Recommended)"). This is a decision that ADR-0002 reserves for the maintainer: a needed crate cannot avoid `webpki-roots`.

1. **`mysql_async` is the MySQL and MariaDB driver**, as MASTER.md §5 proposes. It is used with default features off and `default-rustls-ring`. 0.37.1 (MIT OR Apache-2.0) is the version measured; the exact version is pinned and recorded in ADR-0001 when the dependency is added.
2. **`webpki-roots` is allowed, for that crate only.** The task that first adds `mysql_async` adds a `CDLA-Permissive-2.0` exception scoped to `webpki-roots` in `deny.toml`, and a `NOTICE` entry for it. ADR-0002 is updated.
3. **Root certificates still come from the operating system's trust store.** The driver turns off the bundled list (`with_disable_built_in_roots(true)`) and passes the trust store's certificates. How they are read is decided in T1.6c and T2.3. The bundled list is in the binary but not used.
4. **Verify-CA without a host-name check is fixed before T2.3 is merged**, upstream or with a small `[patch]`. A patch is copied code, so it needs the maintainer's approval and a `NOTICE` entry.
5. **Rules for `crates/driver-mysql`**, from the pitfalls above. Each rule needs a test in the task named:
   - A running query's future is never dropped:
     - each session runs its commands on its own task, and the UI cancels with `KILL QUERY` from a side connection (§7.4);
     - a connection whose command was interrupted any other way is closed and its session marked dead (§7.2), never reused (T2.3, T4.4).
   - Every query result is finished with `drop_result()`, so that an error in a later statement of a batch is reported for that batch, not for the next query (T3.1, T4.3).
   - Affected rows, warnings and info are taken at the end of each statement, so that a row set never shows the next statement's status (T3.1, T4.3).
   - The id for `KILL QUERY` comes from `conn.id()`.
   - A cancelled statement is reported as cancelled whatever the server returns, because MySQL returns a row for a killed `SLEEP` (T4.4).
   - The driver changes no session setting without saying so (§7.5). The connection's character set is set to utf8mb4 explicitly (T2.3).

## Consequences

- ADR-0001's MySQL/MariaDB row is confirmed. Its TLS question about the source of root certificates is answered for this driver by point 3.
- `deny.toml` and `NOTICE` change in the task that adds `mysql_async`, not now.
- T2.3 depends on the verify-CA fix (point 4).
- The rules in point 5 are part of the driver's design (T2.1) and of the tasks named.
- If the fix does not come or the rules prove too costly, the choice is reopened with option 2, 3 or 4 in a new ADR.

## What was verified, and what was not

Verified on 2026-12-04, with the results above: both drivers, MySQL 8.4.10 and MariaDB 11.8.10, two full runs; `cargo deny` and `cargo tree` for each driver alone.

Not verified:
- MySQL 8.0 and MariaDB 10.11, the rest of the server matrix (MASTER.md §11.2);
- `mysql_async` with the bundled roots turned off and the operating system's certificates passed in: point 3 is a plan, not a measured result;
- verify-identity, client certificates, and verify-CA against MariaDB (its auto-generated CA was not available as a file);
- SSH tunnels, compression, large BLOBs, prepared statements with more than one parameter, connection pools, and long-running stability;
- Linux and macOS;
- the size each driver adds to the release binary, including the unused root list;
- speed as a benchmark: two runs only, on a machine doing other work, so the times show the range and not which driver is faster;
- whether IGNORE_SPACE breaks real queries: the one test (`SELECT count FROM spike.ign`) worked under it;
- how `mysql_async` reports warnings for each statement of a batch, beyond the off-by-one status seen with `for_each`.

## Update in T2.3 (2026-12-12)

ADR-0019 records how T2.3 carried out this ADR:
- Point 1: `mysql_async` comes from an upstream commit (`f5fe460cc6cc29538077ca94261935ee077d069a`), not from the 0.37.1 release. Point 4 asked for this, and the maintainer chose it ("Upstream commit (Recommended)"). KNOWN_ISSUES.md KI-21 tracks the return to a release.
- Point 2: the `deny.toml` exception and the `NOTICE` entry for `webpki-roots` are in place.
- Point 3: the bundled list is off in every TLS mode. As ADR-0006 decided, the verifying modes trust the operating system's roots and the CA file.
- Point 4 is done. Upstream PR #408 matches the name mismatch by its rustls variant. Verify-CA passes on all four servers for a certificate that does not name the host, and a mutation that checks the name again fails the test with the error 0.37.1 gave.
- Point 5: an interrupted command closes its session, and `SET NAMES utf8mb4` runs on every connection. Both have integration tests.
- From "Not verified": MySQL 8.0 and MariaDB 10.11, verify-identity, client certificates, verify-CA against MariaDB, and the bundled roots turned off with the operating system's certificates passed in are now verified (ADR-0019).
