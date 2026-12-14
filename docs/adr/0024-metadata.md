# ADR-0024: Metadata: databases, objects, table descriptions and DDL on MySQL and MariaDB
- Status: accepted
- Date: 2026-12-14

## Context

T2.7 implements the four metadata operations of `DbSession` (§7.1) in `crates/driver-mysql`:
- `list_databases`;
- `list_objects` for tables, views, procedures, functions, triggers and events;
- `describe_table`: columns, indexes and foreign keys;
- `get_ddl`.

The acceptance criterion is integration tests on every server version, including MariaDB differences. ADR-0017 kept the metadata types minimal and left T2.7 to add what the object tree needs (T2.8).

Before deciding, the agent ran the same queries on MySQL 8.0.46 and 8.4.13 and on MariaDB 10.11.20 and 11.8.10. It used `noila-test` containers and a throwaway test that was deleted afterwards. The differences that matter:

- **Column defaults in `information_schema.COLUMNS.COLUMN_DEFAULT`:**
  - MySQL gives the raw value (`active`, `1.50`, `it's`). It gives SQL `NULL` both for "no default" and for a nullable column that defaults to NULL. `EXTRA` says `DEFAULT_GENERATED` when the default is an expression (`CURRENT_TIMESTAMP`, `uuid()`).
  - MariaDB (since 10.2.7) gives SQL text: `'active'`, `1.50`, `'it''s'`, `NULL`, `current_timestamp()`. Backslash, newline, carriage return and NUL are escaped as `\\`, `\n`, `\r` and `\0`; a tab is not escaped. SQL `NULL` means "no default".
  - A generated column has `'NULL'` as its default on MariaDB.
  - Binary defaults are `0x6162` on MySQL and `x'6162'` (lowercase digits) on MariaDB 11.8. MariaDB 10.11 reports them as a quoted string, and replaces bytes that are not text with `?`; MySQL 8.0 and 8.4 cut them at the first zero byte (KI-32). MariaDB 10.11 also writes such bytes as they are into its `SHOW CREATE TABLE` statement, which is then not UTF-8. BIT defaults are `b'101'` on both.
- **Table types in `information_schema.TABLES`:**
  - MariaDB adds `SYSTEM VERSIONED` (a base table with history) and `SEQUENCE`. Since 11.2 it also lists the session's temporary tables as `TEMPORARY`.
  - Both servers call the tables of `information_schema` `SYSTEM VIEW`. On MySQL they are views: `SHOW CREATE VIEW` works. On MariaDB they are not: `SHOW CREATE VIEW` fails with error 1347, and `SHOW CREATE TABLE` returns `CREATE TEMPORARY TABLE`.
- **Indexes:**
  - MySQL (since 8.0.13) has functional key parts: `COLUMN_NAME` is NULL, and the `EXPRESSION` column, which MariaDB does not have, holds the expression.
  - A prefix length is in `SUB_PART`, and a descending part has `COLLATION = 'D'`, on both.
- **Types:** MariaDB writes display widths (`int(11)`), and its JSON type is `longtext` with a `json_valid` check.
- **DDL:**
  - each `SHOW CREATE` names its result columns differently (`Create Table`, `Create View`, `Create Procedure`, `SQL Original Statement`, `Create Event`);
  - `SHOW CREATE TABLE` on a view returns the view's columns;
  - a user who may run a routine but not read it gets a row whose `Create Procedure` is NULL;
  - a missing object is error 1146, 1305, 1360 or 1539, and 1049 for a missing database on MySQL.
- **Visibility:**
  - `information_schema` shows a user only what their privileges allow, on both servers;
  - triggers and events need the `TRIGGER` and `EVENT` privileges even to be listed.

## Options considered

1. **Where to read metadata.**
   - a. `information_schema` with parameters for the lists and descriptions, and `SHOW CREATE` for DDL.
   - b. Only `SHOW` statements (`SHOW DATABASES`, `SHOW FULL TABLES`, `SHOW COLUMNS`, `SHOW INDEX`). These need the names in the SQL text, and give no foreign keys.
   - c. Parse `SHOW CREATE TABLE`. That needs a DDL parser for both dialects, which is Phase 10 work.
2. **Column defaults.**
   - a. Keep `Option<String>` "as the server reports it". Then "no default" and "defaults to NULL" look the same on MySQL, and every consumer must know both dialects, which §7.1 forbids outside the driver.
   - b. SQL text, the same on both servers. Writing MySQL's raw values as literals depends on the session's `NO_BACKSLASH_ESCAPES` (ADR-0017 point 5).
   - c. A small enum: NULL, a constant's value, or an expression. The driver converts each server's form.
3. **What a missing object returns.** The server's own error, which differs by kind and by flavor; or one new error kind.
4. **MariaDB sequences.** A new `ObjectKind::Sequence`; listing them as tables; or not listing them yet.

## Decision

1. **Option 1a.**
   - Lists and descriptions are prepared statements on `information_schema`, with the database and the table name as parameters.
   - DDL is `SHOW CREATE <kind>` with the names quoted by `MySqlDialect::quote_identifier`, read by its result column's name. A statement that is not UTF-8 is an error (`DbError::Driver`), not text with replaced bytes, because running a changed statement would create a different object (KI-32).
   - The session keeps the `ServerInfo` it read when it opened, and chooses the index query by it: the `EXPRESSION` column only on MySQL 8.0.13 and later (§7.1, feature detection by flavor and version).
2. **The core's metadata types change (ADR-0017 point 9).**
   - `DatabaseInfo.system`: true for `information_schema`, `mysql`, `performance_schema` and `sys`. Which schemas belong to the server is engine knowledge, so the driver says it, and the object tree decides what to do with it.
   - `ColumnDescription.default` becomes `Option<ColumnDefault>`, option 2c:
     - `None`: no default: the column is NOT NULL without one, AUTO_INCREMENT, or generated;
     - `Null`;
     - `Value(text)`: the constant as text, without quotes or escapes. BIT and binary constants are in SQL notation, `b'101'` and `0x7A7B`, because their bytes need not be text. A binary constant always has `0x` and uppercase digits; MariaDB 10.11's string is turned into hex;
     - `Expression(sql)`: evaluated on insert, as the server writes it (`CURRENT_TIMESTAMP` on MySQL, `current_timestamp()` on MariaDB).
   - `ColumnDescription` gains `auto_increment` and `generated`, so that a column without a default can be told apart from one the server fills in.
   - `IndexDescription.columns` becomes `parts: Vec<IndexPart>`. A part is a column, with its prefix length if any, or an expression; each says whether it is descending. A key with a prefix or an expression part cannot identify a row, which the row-editing rule of §7.5 (T3.4) needs to know.
3. **Two new error kinds**, with codes that never change once released:
   - `DbError::ObjectNotFound` (`DB_OBJECT_NOT_FOUND`): the object, or its database, does not exist or is not visible to the user. It is returned:
     - for server errors 1049, 1146, 1305, 1347, 1360 and 1539 from `SHOW CREATE`;
     - when `describe_table` finds no columns;
     - when `list_objects` finds nothing in a database that the user cannot see;
     - when an object is asked for as the wrong kind, such as a view as a table.
   - `DbError::DefinitionHidden` (`DB_DEFINITION_HIDDEN`): the server shows the object but not its definition to this user.
   - Access errors, such as 1142 or 1227, stay `DbError::Server`, with the server's code and message.
4. **Which objects each kind lists:**
   - **tables:** `BASE TABLE` and `SYSTEM VERSIONED`, and on MariaDB also `SYSTEM VIEW`;
   - **views:** `VIEW`, and on MySQL also `SYSTEM VIEW`;
   - **procedures and functions:** by `ROUTINE_TYPE`. MariaDB's packages are not listed;
   - **triggers and events:** from their own `information_schema` tables;
   - MariaDB's `SEQUENCE` and `TEMPORARY` tables are not listed (option 4, the third choice). Sequences get their own kind when PostgreSQL needs one (Phase 7), so that the kind is designed for both engines at once (KI-30).
5. **Order.** Every list is sorted by the driver: by name case-insensitively, then by exact name. The order is then the same on every server, whatever the collation of `information_schema`. Columns keep the table's order. Indexes come primary key first, then by name. Foreign keys are by name, with their columns in key order.
6. **Tests.**
   - `crates/driver-mysql/tests/int_metadata.rs` runs on all four servers. It loads `tests/sql/noila_meta.sql` as root through the harness. Then the flavor's own objects are added: on MySQL a functional index, and on MariaDB a system-versioned table and a sequence.
   - Expected values that differ by flavor are written per flavor in the test, so that each difference is visible where it is checked.
   - A second account, with only `SELECT` and `EXECUTE`, checks what a user with fewer privileges sees.
   - The conversions (defaults, kinds, errors, order, grouping) have unit tests in the driver crate.

## Consequences

- No user-visible change yet: the object tree (T2.8) and its commands (T2.8, T2.9) use these operations. The change carries `Changelog: skip`.
- T2.8 shows messages for `DB_OBJECT_NOT_FOUND` and `DB_DEFINITION_HIDDEN`.
- Foreign keys carry no `ON UPDATE` and `ON DELETE` rules, and indexes no type (BTREE, FULLTEXT, SPATIAL). A column carries no comment, no `ON UPDATE` expression, and no visibility (MySQL's and MariaDB's invisible columns). The DDL shows all of these; each gets a field when a task needs it.
- On MariaDB a JSON column is described as `longtext`, as MariaDB reports it. The grid takes value types from result metadata (T3.1), not from `describe_table`.
- Binary defaults that a server has already damaged in `information_schema` stay damaged (KI-32).
- The fixture's foreign key `order_lines_order` references a unique key, not only an index: MySQL 8.4 refuses a foreign key to columns without a unique key (`restrict_fk_on_non_standard_key`).
- Phase 7 adds PostgreSQL schemas to `Scope` and `TableRef`, and decides `ObjectKind::Sequence` for both engines.

## What was verified, and what was not

- Verified: see `docs/PROGRESS.md`, entry T2.7: the integration tests on the four servers, the unit tests, and mutation checks.
- Not verified:
  - servers outside the matrix, such as MySQL 9.x, MariaDB 10.6 or MariaDB 11.4;
  - `lower_case_table_names` set to 1 or 2, the default on Windows and macOS servers (KI-31);
  - large schemas: thousands of tables were not measured.
