# ADR-0034: Copying cells and the cell viewer
- Status: accepted
- Date: 2026-12-24

## Context

T3.6 (MASTER.md §13) is "Copy and cell viewer. Copy selection as CSV, TSV, JSON, SQL INSERT; a viewer and editor panel for long text, JSON, hex and images. AC: unit tests for each format with the fixture's awkward values."

What shaped the decisions:

- **NULL, the empty string and the text "NULL" are three values** (§7.5, ADR-0005). The grid library's own copy writes the text that screen readers hear.
- **The webview holds only the first 64 bytes of a binary value** (§7.3, ADR-0029, KI-44), so it cannot copy or edit such a value by itself.
- **SQL is written only in Rust, through `SqlDialect`** (ADR-0031).
- **JavaScript numbers lose digits** beyond 2^53, and so do most readers of JSON.
- **A webview may refuse the clipboard** once the click or key press that asked for it is over.

## Options considered

| Question | Options | Chosen |
|---|---|---|
| Where the text is written | in the webview; in Rust | Rust (`noila-core`), for all formats: one place for the rules, and the SQL needs the dialect. The webview sends the cells that it shows, with their staged edits |
| Cut values | copy the preview; leave them out; read them | read them by the row's key, on the tab's session, and check that they still have the length and the first bytes that the grid shows. If that is not possible, nothing is copied, and the tab says why |
| Ctrl+C | the last format; CSV; values alone | values alone, separated by tabs, without column names: for one cell, its text as it is |
| NULL in CSV and TSV | an empty field; `\N`; `NULL` | an empty field without quotes. The empty string is `""`, and the word NULL is quoted, so a reader that looks at quotes can tell the three apart |
| DECIMAL and large integers in JSON | numbers; strings | strings, because a reader would round the number. JSON documents go in as the server wrote them |
| A spatial value in SQL | `ST_GeomFromWKB`; the server's own storage format as a hex literal | the storage format (the SRID, then the WKB). `ST_GeomFromWKB` needs an option for the axis order of a geographic SRID on MySQL that MariaDB does not have |
| The viewer | a dialog; a panel | a panel under the grid that follows the selection |
| Formatting JSON | `JSON.parse` and `JSON.stringify`; only the blanks | only the blanks between the tokens: the other rounds numbers and drops repeated names |

## Decision

1. **Formats.** Values, CSV (RFC 4180, CR LF), TSV, JSON (an array, one object per line) and SQL (one `INSERT` per row, with the table's name alone). Fields with a separator, a quote, a line break or blanks at an end are quoted. Bytes are `0x…`, bits are their digits, geometry is `SRID=<n>;<WKB in hex>`. SQL leaves out generated columns, writes `DEFAULT` for a new row's cell without a value, and names the session's time zone in a comment when it has TIMESTAMP values.
2. **The selection.** Selected rows are copied whole, selected columns with every row of the page, otherwise the selected range, in the order that the user put the columns. Ctrl+C (⌘C) is found by the key's place too, for Cyrillic layouts.
3. **Commands.** `copy_rows` returns the text, and the webview puts it on the clipboard, which it asks for at once. `cell_value` returns a whole binary value. Limits: 16 MiB for a value in the viewer, and 64 MiB of cut values in one copy. New errors: `VALUE_CHANGED`, `VALUE_TOO_LARGE`, `COPY_VALUE_CUT`, `COPY_TOO_LARGE` and `COPY_FAILED`.
4. **The cell viewer** shows the selected cell as text, as JSON (for JSON columns, and for text that is an object or an array, which is how MariaDB sends JSON), as a hex dump (the first 64 KiB), or as an image (PNG, JPEG, GIF or WebP, known by its first bytes, from a `data:` URL that the Content Security Policy already allows). SVG is not shown as an image.
5. **Editing in the viewer** stages like the grid does. Text keeps CR LF line breaks, which a text box would turn into LF. BINARY, VARBINARY and BLOB values of up to 64 KiB are edited as hex digits once the whole value was read, which is then the original that Apply compares. BIT is edited as its digits, also in the grid, and sent as a number.
6. **Fractions of seconds.** `ResultColumn` has the digits that the column's type holds, and TIME, DATETIME and TIMESTAMP values are written with them, as the server does (KI-45).

## Consequences

- Copied values are exact, so a text that starts with `=` stays as it is, and a spreadsheet may take it as a formula.
- A cut value in a table without a key can be neither copied nor shown whole (KI-66).
- Spatial and VECTOR values stay read-only (KI-59).
- A SQL copy sends one more metadata query to the server, to find the generated columns.
- The JSON copy of a MariaDB JSON column is a string, because MariaDB sends it as text (KI-43).

## What was verified, and what was not

See docs/PROGRESS.md, T3.6. Not verified here: macOS, Narrator, pasting into other programs, and the system's clipboard on Linux (the smoke test keeps the copied text in the page).
