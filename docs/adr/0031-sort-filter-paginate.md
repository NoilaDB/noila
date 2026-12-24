# ADR-0031: Sorting, filtering and paging the data tab
- Status: accepted
- Date: 2026-12-16

## Context

T3.3 (MASTER.md §13) is "Sort, filter, paginate. Server-side sort, a filter builder, a raw WHERE box, pagination. AC: generated SQL covered by dialect unit tests and integration tests." It builds on the data tab of ADR-0030 and on `browse_table`.

What shaped the decisions:

- **§7.1.** `SqlDialect` owns identifier quoting, literal escaping and pagination. Until T3.3 it had only `quote_identifier`; ADR-0017 adds each method with the task that first needs it.
- **The SQL mode.** On MySQL and MariaDB, whether a backslash escapes a quote in a string depends on the session's `NO_BACKSLASH_ESCAPES`, and `ANSI_QUOTES` makes double quotes quote names. The session's mode is the server's default or whatever the user set; the app cannot assume either.
- **Multiple statements.** The driver runs a batch of statements in one call (T3.1a), so anything that the user types into a WHERE box could end the SELECT with a semicolon and start another statement.
- **Production connections** (§8.2): every statement that is not a read needs a confirmation there. The WHERE box must not be a way around that.
- **Numbers.** MySQL compares an integer column with a string as two doubles, so `big = '9007199254740993'` also finds 9007199254740992.
- **Pages.** `LIMIT … OFFSET …` without a total order may show a row on two pages, or on none, when rows tie on the sort keys.
- **Load more** (ADR-0029) runs the SELECT again and skips the rows that the webview holds; the data tab used it in T3.2.

## Options considered

| Question | Options | Chosen |
|---|---|---|
| Where the SELECT is built | in the webview; in the app crate; in `noila-core` through the dialect | `noila-core`'s `Browse` through `SqlDialect`, so that PostgreSQL (Phase 7) reuses it; the app crate only turns the request into it |
| String literals | backslash and quote escaping; quote doubling; hex | quote doubling, which every SQL mode reads alike, when the value has no backslash and no control character; otherwise the UTF-8 bytes in hex with the `_utf8mb4` introducer, which no mode changes |
| `LIKE` wildcards in the user's text | leave them; escape them with a backslash; escape them with another character | escape `%`, `_` and `!` with `!`, and add `ESCAPE '!'`: a backslash escape depends on the mode |
| Number values | as strings; as number literals after a check | number literals, after a strict check of their syntax in the webview and in Rust; the webview chooses the kind by the column's type |
| Binary values | as text; as hex | hex, with or without `0x`, as the grid shows them; equality only |
| The raw WHERE box | refuse it; parse it with `sqlparser`; check it with a small lexer | a lexer in the dialect (below); `sqlparser` is not a dependency yet and would not know the session's SQL mode either |
| Total order for pages | none; the primary key; the row key | the table's key, read with `describe_table` on the tab session before each page, after the user's sort keys |
| Pages and load more | keep load more; pages; both | pages of 100, 500, 1,000 (the default) or 5,000 rows, with First, Previous and Next; the data tab no longer uses load more |
| Counting the rows | `COUNT(*)` with each page; on request; never | not yet: Next is enabled when the page came truncated, from one row more than the page (KI-54) |
| Sorting | one column; several | one column, by a header click (ascending, descending, none) or in the panel; several keys are possible in Rust but not offered (KI-55) |
| Validation errors | Rust only; the webview first | the webview checks each value and shows the problem at its field, translated; Rust checks again and returns `FILTER_INVALID`, `CONDITION_INVALID` (with the character) or `PAGE_SIZE_INVALID` before anything runs |

## Decision

1. **The request.** `browse_table(sessionId, database, name, request, onEvent)` takes a `BrowseRequest`: filters (column, operator, value with its kind: `text`, `number` or `hex`), `matchAny`, the condition, the sort keys, `pageSize` (1 to 10,000) and `offset` (a `u32`, ADR-0007 point 6). Rust asks for `pageSize + 1` rows with `pageSize` as the row limit, so the result is marked truncated exactly when another page follows.
2. **The SELECT.** `SELECT * FROM db.t WHERE (filters) AND (condition) ORDER BY keys LIMIT n OFFSET m`. Filters are joined with `AND`, or with `OR` when the user asks for any; the filters and the condition are each in parentheses, joined with `AND`. Each column is a quoted identifier, each value a literal of the dialect.
3. **Operators.** Equal, not equal, less, at most, greater, at least; contains, does not contain, starts with, ends with (`LIKE` with escaped text); is NULL, is not NULL. `<>` and `NOT LIKE` do not match NULL, as in SQL. The webview offers what suits the column: patterns for text, comparisons for numbers and dates, equality for binary values, only the NULL checks for geometry.
4. **Literals in MySQL and MariaDB** (`MySqlDialect`): strings as above; bytes as `X'…'`; pagination as `LIMIT n OFFSET m`. A string with the introducer is a utf8mb4 string, like a quoted one under `SET NAMES utf8mb4`, and is compared in the column's collation.
5. **The raw condition.** `check_condition` refuses a semicolon and a backslash anywhere, and, outside strings and quoted names, `#`, `--` and `/*` (which also starts MySQL's and MariaDB's executable comments), a closing parenthesis without an opening one, an unclosed parenthesis and an unclosed quote. Without backslashes, quotes inside strings are doubled in every mode, so strings are told apart exactly. A condition that passes cannot end the statement, hide its rest, or leave its parentheses, so the statement stays one SELECT of the table. It can still call functions or hold subqueries, as a SELECT can, and it may name columns that do not exist: the server says so.
6. **The row key.** `TableDescription::row_key`: the primary key's columns, or the first unique key whose parts are whole NOT NULL columns (the rule of §7.5, which T3.4 reuses for editing). Its columns follow the sort keys that are not already among them, so the order is total and each row is on exactly one page. Without a sort, the rows come in the key's order. A view, or a table without such a key, is browsed without them; a failure to read the key that does not end the session is logged at debug level and browsed without it.
7. **The UI.** The tab's heading has a Filter button ("Filter (n)" when filters apply) that opens a panel with the sort, the filters, "Rows match all filters / any filter", the SQL condition and Apply and Clear all. A header click sorts; the header draws an arrow, screen readers hear "name, sorted ascending", and the status line says "Sorted by name, ascending". The footer has the page's rows ("Rows 1,001–2,000", or "8 rows" on a single page), the page size and First, Previous and Next. Other filters, another sort and another page size start at the first page; the grid keeps its widths and order.

## Consequences

- The data tab never holds more than one page: at most 5,000 rows (§7.3).
- Each page reads the table's key first, one more round trip; T3.7 measures whether it needs a cache (KI-58).
- A condition with a backslash is refused even inside a string; such text can be searched with a filter, whose literal is always safe (KI-57).
- Pages of a view, or of a table without a key, may repeat or miss rows that tie on the sort (KI-56).
- `loadMore` and `skipRows` stay for the SQL editor's SELECTs that the app may run again (ADR-0029); no UI uses them now (KI-48).

## What was verified, and what was not

See docs/PROGRESS.md, T3.3. Not verified here: Linux and macOS, other display scales, Narrator, and how pages feel on a table of 1,000,000 rows (T3.7).
