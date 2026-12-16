# ADR-0030: The data grid component and the data tab
- Status: accepted
- Date: 2026-12-16

## Context

T3.2 (MASTER.md §13) is the grid component: "Virtualized grid (ADR-0005), column resize and reorder, per-type cell renderers, distinct NULL. AC: component tests for renderers; visual items listed for human check." It builds on `execute`, `loadMore` and the transport rules of ADR-0029.

What shaped the decisions:

- **ADR-0005.** Glide Data Grid at exactly `6.0.4-alpha24`, with its peers declared explicitly, imported only by a wrapper component. Rows come from result windows, and `getCellContent` shows a loading cell for a row that is not loaded. Going to a row past the grid's height limit must set scrollTop proportionally, because Glide's `scrollTo` lands short. Copy must not turn NULL into the text "NULL". The accessibility table gets a Narrator check. T3.2 reviews the choice if there is still no stable 6.0.4.
- **The review of the library.** On 2026-12-16 npm's dist-tags for `@glideapps/glide-data-grid` were `latest` 6.0.3 and `beta` 6.0.4-alpha24 (published 2025-10-08), and there was no newer version. 6.0.3 still fails the React 19 peer range and the license check (ADR-0005), and the reasons of ADR-0005 for Glide over TanStack hold.
- **Glide's peers.** 6.0.4-alpha24 declares `lodash`, `marked` (^16.0.10) and `react-responsive-carousel` as peers. The app already has `marked` 18 for its own Markdown (release notes, T1.9). In Glide, `marked` is used only by Markdown cells and their overlay editor (`markdown-div.js`, which writes HTML with `innerHTML`); Noila never creates a Markdown cell.
- **Glide's colors.** Glide reads its theme's colors with its own parser, which understands only `rgb()`, `rgba()` and hex. The app's tokens are OKLCH (`src/index.css`).
- **§7.1.** The app layer builds SQL only through the engine's `SqlDialect`, never by writing engine syntax itself.
- **§7.5.** NULL is shown apart from the empty string; TIMESTAMP is shown in the session time zone with a label; DECIMAL and unsigned BIGINT are text; BLOB is shown in hex and geometry as WKB hex.
- **Tabs.** The workspace keeps every tab mounted and hides the others (T2.8). Tab sessions exist since T2.9 (`open_tab_session`, `reconnect_tab_session`, `close_tab_session`), and no UI used them yet. React's StrictMode runs effects twice in development.
- **Canvas.** Glide draws cells on a canvas, where a line break is drawn as a space and very long text costs time to measure.

## Options considered

| Question | Options | Chosen |
|---|---|---|
| The library | keep 6.0.4-alpha24; go back to 6.0.3; switch to TanStack Table + Virtual | keep 6.0.4-alpha24: nothing changed since ADR-0005 |
| Glide's `marked` peer | install `marked` 16 for Glide next to the app's 18; allow 18 for Glide's peer | allow 18 (`peerDependencyRules` in `pnpm-workspace.yaml`): Glide's only use of it is code that Noila never runs |
| Where a table's SELECT is built | in the webview, with backticks; in Rust, through the dialect | in Rust: the `browse_table` command |
| How NULL looks | an empty cell; the word NULL in the normal style; a sign such as ∅; the word NULL in a style of its own | "NULL" in italic, in the muted text color, drawn by a custom cell renderer; screen readers hear "NULL, no value" |
| The theme | Glide's default; the app's tokens, converted to sRGB | the app's tokens, converted from OKLCH to `rgb()` and read again when the theme changes |
| Long and multi-line text | draw it whole; draw the first 500 characters, with line breaks marked | the first 500 characters, then "…"; each line break drawn as "↵". Screen readers get the line breaks |
| A number wider than its cell | Glide's right alignment, which cuts it on the left; drawn on the left | drawn on the left by a renderer of its own, so that its sign and first digits show; found in the visual check, where a negative DECIMAL looked positive |
| First column widths | fixed by the column's kind; measured from the first rows | measured from the drawn text of the first 100 rows, and the header, between 60 and 320 px |
| Copying | Glide's own copy; none until T3.6 | none until T3.6 (KI-49): Glide copies a custom cell's `copyData`, which is the screen reader's text, not the value |
| The session of the data tab | the tree's metadata session; a tab session of its own | a tab session of its own, opened when the tab opens and closed with it |
| What "Open" shows for a table or view | its structure, as since T2.8; its rows | its rows; the structure moves to "Show structure" in the menu |

## Decision

1. **The library.** `@glideapps/glide-data-grid` 6.0.4-alpha24, `lodash` 4.18.1 and `react-responsive-carousel` 3.2.23 are exact dependencies of the app; `marked` stays at the app's 18.4.0, which `pnpm-workspace.yaml` allows for Glide's peer. `pnpm peers check` finds no peer problem. Glide's CSS is a static import, so the CSP stays `style-src 'self'` (ADR-0008).
2. **The wrapper.** Only `src/results/DataGrid.tsx` imports Glide; an ESLint `no-restricted-imports` rule enforces it, with an exception for the test stand-in (point 9). Its props are the columns (name and type), the row count, `getRow(index)`, the session time zone and an accessible name, so the rest of the app knows nothing of Glide. A row that `getRow` does not have shows loading cells.
3. **Cells.** `src/results/cell-model.ts` turns a cell of the wire format of ADR-0029 into what the grid draws, and the text that screen readers get:

   | Value | Drawn | Aligned |
   |---|---|---|
   | NULL | "NULL", italic, muted | left |
   | A number, or the text of a number column (DECIMAL, a BIGINT beyond 2^53, a non-finite FLOAT) | as it came; `-0` stays `-0` | right, or left when it is wider than its cell |
   | Text, JSON, ENUM, dates and times | as it came, line breaks as "↵", cut after 500 characters | left |
   | SET | its members joined with "," | left |
   | Binary, BIT | `0x` and the hex; a value longer than its preview adds "… (N bytes)" | left, monospaced |
   | Geometry | its type from the WKB header, its SRID and `0x` with the hex | left, monospaced |

   The number columns are TINYINT to BIGINT, DECIMAL, FLOAT, DOUBLE and YEAR, with or without UNSIGNED.
4. **The header.** Each column header shows the name and, under it, the type. A TIMESTAMP column's type reads "TIMESTAMP · " and the session time zone, which `ServerSummary` now carries as `sessionTimeZone`.
5. **Resizing and moving.** Columns are resized by their header's edge, between 60 and 600 px, and moved by dragging their header. The first width fits the header and the longest drawn value of the first 100 rows, between 60 and 320 px; without rows, it suits the kind of values (DATETIME and TIMESTAMP 210 px, enough for six fraction digits). Widths and order belong to the grid and start again when the columns change; they are not kept across runs (KI-51).
6. **Read-only, and no copying yet.** Cells have no overlay editor and are read-only; Glide's keybindings for copy, cut, paste and delete are off until T3.6 adds Noila's own formats (KI-49).
7. **The data tab.** "Open", a double click or Enter on a table or view opens a "data" tab with its rows; the structure opens from "Show structure" (tab title "<name> structure"), and the DDL as before.
   - The tab opens a tab session through the tree's `withOpen`, so a connection that Rust does not have open is opened first. The vault and an unknown SSH host key are asked about as in the tree.
   - It runs `browse_table(sessionId, database, name, options, onEvent)`: Rust writes ``SELECT * FROM `db`.`name` `` with the dialect's `quote_identifier` and runs it as `execute` does. There is no ORDER BY until sorting comes (T3.3, KI-48).
   - It shows the first 1,000 rows, and "Load more" adds 1,000 with `loadMore` (ADR-0029). The tab's status line shows the count, whether more rows follow, and the session time zone. Refresh runs the SELECT again on the same session and shows the old rows until the new ones come, so that the grid keeps its column widths and its scroll.
   - A session that Rust closed with its connection is replaced once without asking, because nothing ran on it. A session that was lost offers "Reconnect", or "Reconnect and load more", which calls `reconnect_tab_session`; nothing runs again by itself (ADR-0026).
   - The session closes when the tab closes. A session that opens after its tab was closed is closed at once. Under StrictMode the tab opens one session and runs the SELECT once.
8. **The theme.** `src/results/grid-theme.ts` maps the app's tokens to Glide's theme (background, header, borders, text, accent, selection), converted from OKLCH by `src/results/grid-colors.ts` (CSS Color 4's OKLab matrices, gamut-clamped), and reads them again when `<html>`'s `class` or `data-theme` changes.
9. **Tests without a canvas.** jsdom has no canvas, so Glide's `DataEditor` draws nothing there. The Vitest setup replaces only `DataEditor` with a stand-in (`src/test/fake-data-editor.tsx`) that renders the wrapper's cells as a table and keeps its props. Glide itself is tested by the WebDriver smoke test, which reads its accessibility table, and by the human check.

## Consequences

- T3.3 adds sorting, filters and paging to the data tab, through the dialect; T3.4 adds editing and T3.6 copying and the cell viewer, each into the wrapper.
- Going to a row is not offered yet, so the proportional scrollTop of ADR-0005 is not needed yet; the first feature that goes to a row adds it, with the test at rows 500,000 and 999,999 of 1,000,000 (KI-50). Scrolling uses Glide's own scrollbar, which reaches the last row.
- The status bar does not show the session time zone yet; the data tab's own status line does (KI-52).
- Glide is a pre-release, and its `marked` peer is overridden (KI-53).
- The fractional digits of TIME, DATETIME and TIMESTAMP are still the value's, not the column's (KI-45): the formatting is in Rust's transport, and the fixture has no TIME(3) column to test it with, so it moves to T3.6, whose copy formats need the server's text.
- `ServerSummary` gains `sessionTimeZone`; the tree's connection row does not show it.

## What was verified, and what was not

Verified, on Windows 11 with WebView2 159.0.4402.55, in debug builds:

- **Vitest** (33 files, 348 tests in all; the grid's own):
  - `cell-model.test.ts` (8 tests): NULL apart from "" and "NULL"; numbers and their alignment, with BIGINT UNSIGNED and DECIMAL as text, `-0`, `NaN` and `1e+300`; Uzbek, Cyrillic and emoji text; line breaks; cutting at 500; zero dates, `-838:59:59`, JSON and ENUM; BIT and SET; binary whole and cut, with its length; the geometry types from little- and big-endian WKB headers; column layouts and the TIMESTAMP label;
  - `grid-theme.test.tsx` (4 tests): OKLCH white, black, red, green and blue to sRGB, alpha and percent values, text that is not OKLCH, the theme's colors, and reading them again when the theme changes;
  - `DataGrid.test.tsx` (10 tests): every kind of cell with its accessible text; read-only cells; copy, cut, paste and delete off; loading cells for 2,000,000 rows of which one is loaded; the monospaced font for binary columns; the header's two lines with the TIMESTAMP label; widths measured from the first rows; resizing and moving columns with their widths; a new set of columns; the number renderer on the right and, when the number does not fit, on the left; and the NULL renderer's italic muted text, both on a fake canvas;
  - `DataView.test.tsx` (11 tests): the tab session opened, used and closed; the rows, the count and the time zone; "Load more" with its options; Refresh on the same session, showing the old rows and keeping a resized width; a server error with its code and "Try again"; a failed run while loading more, which keeps the rows; a session closed by Rust, replaced once; a lost session, reconnected only on request; "Reconnect and load more"; an untrusted SSH host key, which runs nothing; StrictMode, with one session and one SELECT; and a session that opens after its tab was closed;
  - the tree's and the workspace's tests for "Open", "Show structure" and the tab titles, and `execute.test.ts` for `browse_table`.
- **Rust unit test**: the SELECT is built with the dialect, also for names with backticks and SQL in them.
- **End to end** (`int_smoke` in `pnpm check:int`, MySQL 8.4): a double click on `texts` opens its data tab; Glide's accessibility table holds the Uzbek text, "NULL, no value" for the NULL row and an empty cell for the empty string; the status reads "8 rows"; the server sees the tree's session and the tab's; "Show structure" and "Show DDL" open their tabs; closing the data tab closes its session on the server.
- **Visual check by the agent**: the smoke build, driven through `tauri-driver` against the MySQL 8.4 container of `pnpm manual:servers`, with screenshots of `all_types`, `texts` and `zero_dates` in the light and the dark theme. NULL showed in muted italic, apart from the empty string and the empty binary `0x`; numbers on the right; binary and geometry in the monospaced font, geometry with its type and SRID; TIMESTAMP labeled "TIMESTAMP · SYSTEM"; the dark theme followed the switch without a reload. It found two faults, fixed before the commit: DATETIME(6) values were cut at 170 px, and a number wider than its cell lost its sign.
- **Mutations**, each restored afterwards: drawing NULL as a text cell, turning Glide's copy on, running the SELECT although StrictMode had unmounted the first effect, and dropping the old rows on Refresh each failed their tests.

Not verified here (the human check lists them): how the grid feels with a mouse and the keyboard (resizing, moving, selecting, scrolling), other display scales, Narrator; Linux and macOS; performance with 1,000,000 rows, which T3.7 measures.
