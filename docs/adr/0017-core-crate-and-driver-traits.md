# ADR-0017: Core crate and driver traits
- Status: accepted
- Date: 2026-12-12

## Context

T2.1 creates `crates/core` (MASTER.md §6): the domain types, `DbError`, `DbValue`, `ServerInfo`, and the traits of §7.1, which §7.1 gives as a shape "to refine in T2.1, record in an ADR". The acceptance criterion is "compiles with documentation; ADR records the trait design".

Earlier decisions that shape it:
- ADR-0004 point 5: the rules for the MySQL driver. A running query's future is never dropped; `KILL QUERY` comes from a side connection; each statement's status is taken at its end; a cancelled statement is reported as cancelled. Its consequences say that these rules are part of the driver design in T2.1.
- ADR-0007: IPC types are generated from Rust with tauri-specta. 64-bit values that can pass 2^53, such as cell values, travel as strings.
- `docs/ARCHITECTURE.md` section 2 proposed three dependency rules, two of them for T2.1 to decide: the core depends on no other workspace crate, and the session manager opens SSH tunnels, so the driver only gets a dial address.
- R4: no stubs presented as features on reachable paths. R6: secrets only in the credential store or the vault, and never in logs or error messages.

The choices below are small and reversible, so the agent made them (CLAUDE.md). None needed a maintainer decision.

## Options considered

1. **How the async traits are written.**
   - Native `async fn` in traits. Measured on the pinned toolchain, Rust 1.100.1: a trait with an `async fn` is not dyn compatible (error E0038), so `Box<dyn DbSession>` and `&mut dyn ResultSink` do not compile.
   - Hand-written methods that return `Pin<Box<dyn Future + Send + '_>>`: they work, but every signature and every implementation spells out the boxing.
   - `async-trait`, as §7.1 writes it and as ADR-0002 already allows (MIT OR Apache-2.0): it writes that boxing. **Chosen.**
2. **What the session trait holds before its methods are implemented.** The MySQL driver arrives in steps: connecting in T2.3, metadata in T2.7, streaming in T3.1, transactions in T3.4.
   - The trait grows with each task, so it only ever holds what a driver does. The session manager (T2.9) and the IPC layer would then be designed against a contract that changes three more times.
   - The whole §7.1 shape now, with default methods that return an error. A driver that forgets a method still compiles, and nobody notices.
   - The whole §7.1 shape now, implemented by every driver. A method whose task has not come returns `DbError::NotSupportedYet`, which names the operation. No command reaches it before its task, and that task replaces it. **Chosen.** It is not a stub in R4's sense: it is not presented as a feature, it is not reachable from the UI, and it says honestly what it is.
3. **Where IPC types come from.**
   - The core types derive `serde` and `specta::Type`. That would tie the core to the specta release candidates (ADR-0007), and the wire format differs from the domain anyway: decimals and large integers as strings, binary as a length plus a preview (§7.3).
   - The app crate defines the IPC types and maps the core types to them. **Chosen.**
4. **Date and time values.** The `time` and `chrono` crates cannot hold `0000-00-00`, dates such as `2024-00-00`, or a TIME of 838 hours, all of which MySQL and MariaDB can return (§7.5). Small structs of the core's own hold them exactly. **Chosen.**

## Decision

1. **`async-trait` 0.1.92** for `DbDriver`, `DbSession`, `ResultSink` and `CancelQuery`. The core re-exports it as `noila_core::async_trait`, so that each driver uses the same version.
2. **Dependency rules.**
   - The core depends on no other workspace crate. A driver crate depends on no workspace crate except the core. Engine-specific SQL lives only in driver crates (§7.1).
   - A driver never knows about SSH. The session manager in the app crate opens the tunnel (§7.9) and passes its local end as `ConnectionConfig::dial`. `ConnectionConfig::server_host` keeps the server's real name, which TLS sends in SNI and checks in verify-identity, so these work through a tunnel too.
   - These two rules of `docs/ARCHITECTURE.md` section 2 are decided. The third rule, the one for AI tools, stays for T5.1.
3. **Configuration and secrets.**
   - `ConnectionConfig` holds no secret, so it may be logged. It holds the dial endpoint, the server host, the user, an optional database, the TLS settings and the connect timeout.
   - TLS modes are those of T2.3: disabled, preferred, required, verify-CA and verify-identity. The CA file and the client certificate are public, so they are file paths.
   - Secrets come separately, in `SecretBundle`, which holds the password and the client certificate's private key (R6). The app layer resolves the bundle from the credential store just before connecting, and the driver keeps no copy.
   - `Secret` redacts itself in `Debug`, has no `Display`, and wipes its memory on drop with `zeroize` 1.9.2 (feature `alloc` only).
4. **The session contract** is §7.1 with these refinements:
   - `execute_stream(sql, options, sink)`: `sql` may hold several statements. For each statement, the sink gets `begin_result(columns)` if the statement returns rows, then `rows(chunk)` for each chunk of at most `chunk_rows` rows, then `end_statement(status)`.
   - `StatementStatus` is taken when its statement ends (ADR-0004): affected rows, last insert ID, warnings, the server's info text, the rows delivered, and whether the row limit cut the result.
   - The sink's methods are async. A sink that waits, for example until the UI has taken the last chunk, slows the driver down, which is how memory stays bounded (§7.3).
   - The first failing statement ends the call with its error. A cancelled statement ends it with `DbError::Cancelled`, whatever the server returned (ADR-0004).
   - `ExecOptions` has the row limit (default 1,000), the chunk size (default 1,000) and an optional statement timeout. How "load more" continues a result is decided in T3.1.
   - `cancel_handle()` returns a `CancelHandle`. It is cloneable and `Send + Sync`, and it wraps the driver's `CancelQuery`: `KILL QUERY` from a side connection on MySQL and MariaDB, the cancel request on PostgreSQL (§7.4). It is taken before a statement starts, because the session is borrowed while the statement runs.
   - Three rules are written on the trait:
     - a running method's future is never dropped: each session runs on its own task, and statements are stopped only through the handle;
     - after an error for which `DbError::ends_session()` is true, the session is closed;
     - an operation whose task has not come returns `DbError::NotSupportedYet`.
   - `close(self: Box<Self>)` closes the connection cleanly.
5. **`SqlDialect` grows with its users.** For now it has `quote_identifier`, which T2.7 needs for DDL lookups.
   - String literals are left out. MySQL's escaping depends on the session's SQL mode (`NO_BACKSLASH_ESCAPES`), so values go to the server as parameters. A literal writer for the SQL preview of staged edits (T3.4) has to take the session's mode into account.
   - Pagination (Phase 3), statement splitting (Phase 4), DDL generation (Phase 10) and the `sqlparser` dialect (T4.x and T5.x) are added with the tasks that first use them.
6. **Errors.**
   - `DbError` has one variant per way to fail, each with a stable code that never changes once released:
     - `DB_INVALID_CONFIG`, `DB_UNREACHABLE`, `DB_TLS_FAILED`;
     - `DB_AUTHENTICATION_FAILED`, `DB_SERVER_ERROR`;
     - `DB_CANCELLED`, `DB_TIMEOUT`, `DB_CONNECTION_LOST`;
     - `DB_UNSUPPORTED` (a server without the feature), `DB_NOT_SUPPORTED_YET` (the driver's task has not come);
     - `DB_SESSION_CLOSED`, `DB_RESULT_DELIVERY_FAILED`, `DB_DRIVER_ERROR`.
   - `ServerError` keeps the server's code as text (the error number on MySQL and MariaDB, the SQLSTATE on PostgreSQL), the SQLSTATE, the message and an optional position: a line on MySQL, a character offset on PostgreSQL.
   - The app crate maps a `DbError` to `CommandError` and adds `serverCode` and `position` (§7.6) with the first command that runs SQL.
   - Messages never contain a secret; drivers put no password or key into them.
7. **Values.** `DbValue` keeps what the server sent (§7.5):
   - NULL, distinct from empty text;
   - signed and unsigned 64-bit integers, FLOAT, DOUBLE, and DECIMAL as text;
   - text and binary;
   - BIT with its width, YEAR, DATE, TIME and DATETIME in the core's own structs;
   - JSON, ENUM and SET;
   - geometry as an SRID plus WKB.

   A TIMESTAMP is a `DateTime` in the session's time zone, and its column type tells the UI to label it. How values travel to the webview is decided in T3.1, by §7.3 and ADR-0007.
8. **Server information.**
   - `ServerInfo` holds the flavor (MySQL or MariaDB; PostgreSQL is added in Phase 7), a numeric version, the version text, and the session time zone, which the status bar shows (§7.5).
   - Features are detected with `is_at_least(flavor, version)`, which is false for any other flavor.
   - `ServerVersion::parse_prefix` reads `major.minor[.patch]` at the start of a version text. Engine-specific prefixes, such as the `5.5.5-` of older MariaDB servers, are the driver's to strip.
9. **Metadata types are minimal.** They hold databases, objects by kind, and a table's columns, indexes and foreign keys. T2.7 adds what the object tree needs, and Phase 7 adds PostgreSQL schemas.
10. **The core has no `serde` or `specta`.** IPC types are defined in the app crate and mapped from the core's types (option 3).

## Consequences

- T2.3 creates `crates/driver-mysql`, which implements `DbDriver` and `DbSession`. Until their tasks, these return `DbError::NotSupportedYet`:
  - listing, describing and DDL, until T2.7;
  - `execute_stream`, until T3.1;
  - transactions, until T3.4;
  - cancelling, until the task that implements `KILL QUERY`.

  Each of those tasks removes its `NotSupportedYet` and adds the tests that ADR-0004 names.
- `DbError` and `DbValue` are matched exhaustively, without wildcards, so a new variant shows every place that must handle it. A test fails if two error kinds share a code.
- `SqlDialect` and the metadata types change in later tasks. Each change is recorded in that task's entry, or in an ADR if it changes the design.
- Every boxed future is one allocation per call. That is small next to a network round trip; it was not measured.
- Phase 7 revisits `ServerFlavor`, `Scope` and `TableRef` for PostgreSQL schemas. `SqlPosition::Offset` is already there for PostgreSQL.

## What was verified, and what was not

Verified on 2026-12-12, on Windows 11:
- The pinned toolchain refuses a trait with an `async fn` as a trait object (E0038). That was measured with a ten-line program outside the repository.
- `cargo test -p noila-core`: 11 tests pass. They cover version parsing and ordering, feature detection, distinct error codes and the errors that end a session, server error details, secret redaction, the execution defaults and the zero date.
- One of the tests drives a test double through the traits as trait objects: `Arc<dyn DbDriver>`, `Box<dyn DbSession>` and `&mut dyn ResultSink`. It refuses a wrong password, streams 4 of 5 rows in chunks of 3 with the result marked as cut by the limit, cancels through a cloned handle, and gets `DB_NOT_SUPPORTED_YET` for transactions.
- Three mutations, each made for a moment, made one test fail each:
  - feature detection that ignored the flavor;
  - a timeout that ended the session;
  - a major number alone accepted as a version.
- `cargo clippy -p noila-core --all-targets -- -D warnings` passes.
- `RUSTDOCFLAGS="-D warnings" cargo doc -p noila-core --no-deps` passes.
- `#![deny(missing_docs)]` is enforced: a public function without documentation, added for a moment, failed the build with "missing documentation for a function".
- `cargo tree -p noila -i noila-core` finds no path from the app to the core, so this task does not change the release binary.

Not verified:
- No real driver implements the traits yet (T2.3 onward), so nothing ran against a server.
- Decoding MySQL and MariaDB values into `DbValue`, the sink's backpressure over a Tauri channel, and how PostgreSQL fits are all untested.
- The cost of the boxed futures was not measured.

## Update in T2.7 (2026-12-14)

T2.7 changed the metadata types and added two error kinds, as point 9 allowed (ADR-0024):
- `DatabaseInfo.system`;
- `ColumnDescription.default` is an `Option<ColumnDefault>`, and the column has `auto_increment` and `generated`;
- `IndexDescription.parts`, of `IndexPart`, replaces `columns`;
- `DbError::ObjectNotFound` (`DB_OBJECT_NOT_FOUND`) and `DbError::DefinitionHidden` (`DB_DEFINITION_HIDDEN`).

The MySQL driver now implements the four metadata operations, and no longer returns `NotSupportedYet` for them.
