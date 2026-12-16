# ADR-0032: Editing a table's rows
- Status: accepted
- Date: 2026-12-16

## Context

T3.4 (MASTER.md §13) is "Editing. Staged insert, update and delete with visual marks, SQL preview, Apply in one transaction, Discard; key requirement from §7.5; each statement must affect exactly one row or the whole Apply rolls back with a report. AC: integration tests including the concurrent-change case and the table without a key." It builds on the data tab of ADR-0030 and ADR-0031.

What shaped the decisions:

- **§7.5.** Editing needs a primary key or a unique key of NOT NULL columns; otherwise the table is read-only, with an explanation. `TableDescription::row_key` (ADR-0031, point 6) is that rule.
- **§7.2.** Closing a tab with an open transaction or unapplied edits asks the user.
- **§8.2.** On a production connection, every statement that is not a read needs a confirmation.
- **Affected rows.** MySQL and MariaDB report the rows that an UPDATE *changed*, not those it *matched*, unless the client sets `CLIENT_FOUND_ROWS`. An update that sets a value the row already holds, after the server's conversion (such as `3.0` into a DECIMAL that holds `3.00`), reports 0 rows.
- **Concurrent changes.** The rows on screen were read at some time before Apply. Another session may have changed or deleted a row since then.
- **Conversions.** In a mode without `STRICT_TRANS_TABLES`, the server cuts a too-long string or turns a wrong number into 0 with a warning, and the statement succeeds.
- **Exact comparison.** A FLOAT is shown with fewer digits than it is stored with; JSON is compared as a document, not as its text; geometry has no text form in the grid. Comparing such a value with the text that the user saw can fail although nothing changed.
- **The webview writes no SQL** (§7.1, ADR-0031): values travel with their kind, and Rust writes the literals through the dialect.

## Options considered

| Question | Options | Chosen |
|---|---|---|
| Finding the row of an update | by key only; by key and every column; by key and the columns that change | by key and the original values of the columns that change, compared with `<=>`, so that another session's change of the same column is not overwritten, and changes of other columns merge |
| Telling "matched" from "changed" | `CLIENT_FOUND_ROWS`; parsing the server's info message ("Rows matched: 1 Changed: 0"); a locking SELECT first | `SELECT 1 … FOR UPDATE` with the same WHERE, which must return one row, then the UPDATE, which may affect one row or none. `CLIENT_FOUND_ROWS` changes what every statement of the connection reports, also the SQL editor's; the info message is the server's text and may be localized |
| Warnings | ignore them; show them after commit; roll back | roll back: nothing is saved with a value that the server changed |
| The order of the statements | as staged; deletes, updates, inserts | deletes, then updates, then inserts, so that a row can be deleted and a new one with its key added in one Apply |
| Columns that do not compare exactly | compare them anyway; refuse the edit; leave them out of the WHERE | leave their originals out (`SqlDialect::compares_exactly`): FLOAT, JSON and the geometry types in MySQL. A key column of such a type makes the table read-only |
| Where the plan is made | the webview; the app crate; `noila-core` through the dialect | `noila-core`'s `plan_edits` and `apply_plan`, through `SqlDialect` (`not_distinct`, `compares_exactly`, the literals of ADR-0031), so that PostgreSQL reuses them; the app crate only turns the request into edits |
| Which session applies | the tree's; the tab's; a new one | the data tab's own session (ADR-0030), with `START TRANSACTION READ WRITE` and `COMMIT` or `ROLLBACK` |
| The editor | Glide's own text editor; a cell editor of Noila's | Noila's (`provideEditor`): a text box that starts with the value, or with the key typed to open it, with the caret after it; Enter keeps the value, Shift+Enter adds a line, Escape drops it |
| Values that are not text | edit them as text; not yet | not yet: binary, BIT, geometry and VECTOR cells, and generated columns, are read-only until the cell viewer (T3.6) |
| Production connections | confirm every Apply; never; the preview | Apply shows the statements and asks, with a red Apply button |
| Staged edits and other pages | keep them across pages; lock the page | lock it: sort, filters, page size, the pages and Refresh are disabled while edits are staged, and a line says why |

## Decision

1. **Commands.** `table_editing(sessionId, database, name)` returns the key, why the rows are read-only if they are (`noKey`, or `keyNotComparable` with the column), and each column's `nullable`, `generated` and `required` (NOT NULL, without a default, not generated, not AUTO_INCREMENT). `preview_edits(…, request)` returns each statement with its edit. `apply_edits(…, request)` returns `applied` with the counts and the time, or `rolledBack` with the edit, its statement and the reason: `rows` (with the count), `warnings` (with the count) or `failed` (with the server's error). Errors: `TABLE_READ_ONLY`, `EDIT_INVALID`, `EDIT_ROLLBACK_FAILED`, `EDIT_COMMIT_FAILED`, and the session's own.
2. **The plan.** An update is `SELECT 1 FROM t WHERE key AND col <=> original … FOR UPDATE`, which must return one row, then `UPDATE t SET … WHERE` the same, which may affect one row or none. A delete is `DELETE FROM t WHERE key`, an insert `INSERT INTO t (columns) VALUES (…)` with only the columns that the user set; both must affect one row. Each statement runs with a row limit of 2. A statement with any warning, another row count or an error rolls the transaction back.
3. **Failures.** An error that ends the session before anything was applied is that error. If the rollback fails, the tab's session is closed, so that no transaction stays open, and the error is `EDIT_ROLLBACK_FAILED`. If COMMIT fails, the outcome is not known: the session is closed and the error is `EDIT_COMMIT_FAILED`.
4. **The webview.** The data tab keeps the edits of its page: changed cells, deleted rows and new rows (`workspace/edit-model.ts`). A change back to the value as read is dropped. The grid marks changed cells in amber, new rows in green and deleted rows in red, and screen readers hear "changed", "new row" or "deleted row" after the value; a new row's cell without a value shows DEFAULT. The toolbar has Add row, Delete rows (Restore rows when they are deleted), Set to NULL, Discard, Preview SQL and Apply. The webview checks numbers and required columns before it sends anything, and points at the row and column. After an Apply the page is read again; after a rollback the edits stay and the report names the grid row and the statement.
5. **Closing.** A data tab with staged edits records their count in the tabs store; closing it (its button, a middle click or Delete) asks "Discard the edits?" first.
6. **The grid.** Glide's overlay editor needs `<div id="portal">` in `index.html`. Its editor location counts the row numbers' column, unlike its other callbacks.

## Consequences

- An Apply takes one round trip more for each update, and locks each updated row until COMMIT.
- A concurrent change of a FLOAT, JSON or geometry column is not detected (KI-60), nor one that the column's collation counts as equal, such as another letter case (KI-61).
- Quitting the app, or deleting the connection, with staged edits does not ask (KI-62).
- The edits are kept for one page; to edit another page, apply or discard first (KI-63).

## What was verified, and what was not

See docs/PROGRESS.md, T3.4. Not verified here: Linux and macOS, other display scales, Narrator, and MariaDB's and MySQL's behaviour with triggers that change other rows.
