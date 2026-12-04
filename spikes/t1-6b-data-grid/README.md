# Spike T1.6b: data grid

Throwaway code for MASTER.md §13 T1.6b: Glide Data Grid against TanStack Table + TanStack Virtual, with 1,000,000 synthetic rows and React 19.3.1. The result is ADR-0005. This branch is kept as evidence and is not merged.

## What is here

- `apps/desktop/src/spike/`: the spike page. `main.tsx` renders it instead of the app shell, so the release build of this branch is the spike.
  - `data.ts`: 12 columns; each cell is computed from the row index (Uzbek Latin, Cyrillic, emoji, long text, NULL, empty string, DECIMAL and BIGINT UNSIGNED as text, dates, JSON). No grid holds a copy of the rows.
  - `GlideGrid.tsx`: `DataEditor` with `rows = 1,000,000`, row height 34 and `getCellContent` reading the data by index.
  - `TanStackGrid.tsx`, two modes:
    - `tanstack-rows`: the usual pattern. Table v9 gets 1,000,000 row objects (`{ i }`) and builds its row model; Virtual renders the visible rows.
    - `tanstack-columns`: Table only models the columns (`data = []`); Virtual counts 1,000,000 rows and each visible row is read by index, as a grid fed by result windows (MASTER.md §7.3) would work.
  - `harness.ts` and `GridSpike.tsx`: the measurements. "Run all" queues the three grids for three rounds and reloads the page before each run.
  - `csp-watch.ts`: records `securitypolicyviolation` events from page load on.
- `apps/desktop/vite.config.ts`: `vite preview` sends the app's CSP from `tauri.conf.json` as a header.
- `results/`: the raw results.

## How it was run

1. `pnpm tauri build`, then `target/release/noila.exe` started through File Explorer, so the page ran in WebView2 with the app's CSP. Window 1200x800 at 100 % scale on a 120 Hz display; WebView2 reports `Edg/158.0.0.0`.
2. "Run all" (3 rounds), then "Copy JSON"; the clipboard was saved to `results/`.
3. Process memory: the app was restarted before each grid, and `noila.exe` with all its WebView2 processes was measured from Windows (`results/webview2-process-memory.txt`).
4. Keyboard and copy in Glide: click a cell, arrow keys, Ctrl+End, Shift+arrows, Ctrl+C, then the clipboard was read.
5. React warnings: the Vite dev server (React development build, StrictMode) in a Chromium browser, each grid shown, scrolled and, for Glide, navigated with the keyboard; the console was read.

What each run measures, per grid, after a fresh page load:
- import time of the lazily loaded grid chunk, and mount time until two animation frames after the first render;
- JS heap (`performance.memory.usedJSHeapSize`) before, after mount and at the end; "before" includes garbage from the previous page in the same renderer process;
- frame times for 1 s idle, 3 s of scrolling 1 row per frame and 3 s of 100 rows per frame (scrollTop set once per animation frame, not the mouse wheel), with long tasks;
- 30 jumps to random scroll positions, the time to two frames after each, and whether the first visible row matches the scroll fraction;
- the rows shown after scrolling to the bottom, after the grid's API scroll to the last row, and to row 500,000;
- ARIA: the `role="grid"` element, `aria-rowcount`, `aria-colcount`, and rows, cells and DOM nodes in the grid;
- CSP violations.

## Files in `results/`

| File | What |
|---|---|
| `webview2-run1.json` | Glide 6.0.3; order glide, tanstack-rows, tanstack-columns |
| `webview2-run2.json` | Glide 6.0.3; order glide, tanstack-columns, tanstack-rows, so that tanstack-columns starts with a clean heap |
| `webview2-run3-glide-6.0.4-alpha24.json` | The same as run 2 with Glide 6.0.4-alpha24, the version on this branch now |
| `webview2-process-memory.txt` | Memory of `noila.exe` and its WebView2 processes per grid (Glide 6.0.3) |
| `glide-6.0.3-package-checks.txt` | Peer and license checks with Glide 6.0.3, production packages per grid, chunk sizes |

Versions: `@glideapps/glide-data-grid` 6.0.3 (runs 1 and 2) and 6.0.4-alpha24 (run 3), `@tanstack/react-table` 9.3.1, `@tanstack/react-virtual` 3.14.32 (`@tanstack/virtual-core` 3.19.17), React 19.3.1, Vite 8.4.1, Tauri 2.13.

The summary and the decision are in `docs/adr/0005-data-grid.md` on `main`.
