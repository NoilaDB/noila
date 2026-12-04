# ADR-0005: Data grid
- Status: accepted
- Date: 2026-12-04

## Context

MASTER.md §5 proposes Glide Data Grid, with TanStack Table + TanStack Virtual as the fallback, "decided by spike T1.6b". T1.6b compares them "with 1,000,000 synthetic rows and the current React version", and its AC asks this ADR to state what was measured and what was not.

What the grid needs, from the spec:
- smooth scrolling on a 1,000,000-row table while webview memory stays bounded (§11.5);
- rows arrive in windows over a Tauri `Channel`, so the webview never holds an unbounded result (§7.3);
- column resize and reorder, per-type cell renderers, NULL shown apart from an empty string (T3.2);
- copy of a selection in several formats (T3.6);
- keyboard navigation and ARIA labels (§11.5);
- the app's Content Security Policy: no inline styles or scripts from markup, no `eval` (ADR-0008);
- React 19.3.1, the version in the app, and the license policy of ADR-0002 for every production package.

## How it was measured

- Spike code on the branch `spike/T1.6b-data-grid`, pushed to GitHub and not merged:
  - `apps/desktop/src/spike/` holds the spike page, which the branch's `main.tsx` renders instead of the app shell;
  - `spikes/t1-6b-data-grid/` holds the README and the raw results.
- Data: 12 columns. Each cell is computed from the row index:
  - Uzbek Latin, Cyrillic and emoji text, and a long note;
  - NULL and the empty string;
  - DECIMAL and BIGINT UNSIGNED as text, dates and JSON.
  - No grid holds a copy of the rows.
- Grids:
  - **Glide**: `@glideapps/glide-data-grid` 6.0.3 (runs 1 and 2) and 6.0.4-alpha24 (run 3). It uses `DataEditor` with 1,000,000 rows, row height 34, and `getCellContent` reading by index.
  - **TanStack, rows**: `@tanstack/react-table` 9.3.1 and `@tanstack/react-virtual` 3.14.32. Table gets 1,000,000 row objects and builds its row model; Virtual renders the visible rows. This is the usual pattern.
  - **TanStack, columns**: the same packages, but Table models only the columns. Virtual counts 1,000,000 rows, and each visible row is read by index, as with result windows.
- Where: the release build of the spike branch on the maintainer's Windows 11 machine. It was started through File Explorer, so it ran in WebView2 (`Edg/158.0.0.0`) with the app's CSP. Window 1200x800, device pixel ratio 1, 120 Hz display.
- Three runs of three rounds. Each grid was measured after a fresh page load:
  - mount time;
  - JS heap;
  - frame times while scrollTop moved 1 row and 100 rows per animation frame, for 3 s each;
  - 30 jumps to random positions;
  - the rows shown at the bottom, at the last row and at row 500,000 through the grid's own API;
  - ARIA attributes;
  - CSP violations.
- Also measured:
  - the memory of `noila.exe` and its WebView2 processes, per grid, after a restart;
  - keyboard navigation and copy in Glide, by hand;
  - React warnings in the development build;
  - `pnpm peers check`, the JS license check, production packages per grid, and Vite chunk sizes.

## Results

| Check | Glide 6.0.3 / 6.0.4-alpha24 | TanStack, rows | TanStack, columns |
|---|---|---|---|
| Mount, until two frames after the first render | 14 to 38 ms | 287 to 365 ms | 13 to 21 ms |
| JS heap added by mounting | 1.1 to 2.9 MB | 318 to 339 MB | 17 to 21 MB |
| JS heap after the scroll tests, in runs that started clean | 5.7 to 6.5 MB | 419 to 474 MB | 26 to 29 MB |
| Largest WebView2 renderer process, private memory: fresh, mounted, after wheel scrolling | 25, 33, 39 MB | 24, 424, 431 MB | 24, 59, 70 MB |
| Scrolling 1 and 100 rows per frame | 118 to 120 fps, p95 8.4 ms, no long tasks | 115 to 120 fps, p95 8.4 to 8.5 ms, no long tasks | 115 to 120 fps, p95 8.4 ms, no long tasks |
| Frames over 33 ms in one 3 s scroll test | At most 1; the slowest 42 ms | At most 1; the slowest 75 ms | At most 1; the slowest 92 ms |
| 30 jumps to random positions | Each painted within two frames (avg 16.6 to 16.7 ms) | Each painted within two frames (avg 16.1 to 16.4 ms) | The same as rows |
| Bottom of the scroll range | Rows 999,980 to 999,999 | Rows 986,873 to 986,894 | Rows 986,873 to 986,894 |
| The grid's API: scroll to row 500,000 | Shows row 493,360: 6,640 rows short | Shows row 500,000 | Shows row 500,000 |
| ARIA | A hidden `<table role="grid">` inside the canvas, `aria-rowcount` 1,000,001, `aria-colcount` 12. It holds only the visible cells (24 rows, 138 cells) and is rebuilt after a short delay. | Our own markup: `role="grid"`, rows and cells with indexes. 34 rows, 396 cells. | The same |
| Keyboard, selection, copy | Built in. Checked: arrow keys, Ctrl+End to row 999,999, Shift+arrows, and Ctrl+C as TSV with quoting. A NULL cell was copied as its display text "NULL". | None built in. Table v9's `cellSelectionFeature` gives selection state and moves, but it needs the row model. | None built in. Table's selection feature cannot be used without a row model. |
| CSP violations in WebView2 | 0 | 0 | 0 |
| React 19.3.1 | 6.0.3: `pnpm peers check` fails (it declares React 16 to 18), but no errors and no warnings in the development build. 6.0.4-alpha24 declares React 19. | Supported | Supported |
| JS license check | 6.0.3 fails: `caniuse-lite` (CC-BY-4.0) becomes a production package. 6.0.4-alpha24 passes. | Passes | Passes |
| Production packages added | 6.0.3: 81, including 21 `@babel/*` packages. 6.0.4-alpha24: 50, including 5 `@babel/*` packages. | 5 (Table and Virtual together) | 5 |
| Vite chunk, minified / gzip | 286 / 93 kB (6.0.3), 300 / 97 kB (6.0.4-alpha24), plus 8 kB of CSS | 72 / 21 kB with the spike's grid code | The same chunk |

Details on some rows:
- **The browser's height limit.** WebView2 caps an element's height at 33,554,432 px (2^25). At 34 px per row, that is 986,895 rows; 1,000,000 rows need 34,000,000 px.
  - Glide shows every row. Past the limit it maps the scroll position proportionally (`infinite-scroller.js`), so the bottom shows row 999,999.
  - Glide's `scrollTo(col, row)` does not account for that mapping, so it lands short. The error grows with distance: 6,640 rows at row 500,000, in both versions.
  - Setting scrollTop proportionally lands correctly: 29 of the 30 random jumps showed the expected row within 2 rows.
  - TanStack Virtual maps 34 px to a row with no scaling, so rows from 986,895 on cannot be reached by scrolling or by `scrollToIndex`. Its random jumps are "wrong" against a proportional mapping for the same reason, not because it draws the wrong rows.
- **Memory.**
  - TanStack Table's core row model builds a `Row` object for every input row: about 330 bytes per row, the input object included. Each row creates and memoizes its cells when first rendered, so the heap grew by another 71 to 126 MB during the scroll tests.
  - TanStack Virtual keeps two `Float64Array`s and a key array of length `count`: about 20 MB for 1,000,000 rows, with or without Table.
  - Glide keeps no per-row state when rows have one height.
  - In the process measurement, Glide's total private memory grew by 48 MB while scrolling, but the renderer grew by 6 MB. The rest is in another WebView2 process, probably the GPU process drawing the canvas; this was not broken down.
- **The JS heap figures.** The first figure of each run includes garbage from the previous page in the same renderer process. The table uses only runs that followed a run with a small heap; all figures are in `results/`.
- **Why Glide 6.0.3 brings in Babel.** `@linaria/react` 4 depends on Linaria's build-time packages, and those depend on `@babel/core`, `browserslist` and `caniuse-lite`. None of this code is in the built JavaScript.
  - 6.0.4-alpha24 uses `@linaria/react` 6, whose tree has no `browserslist` and no `caniuse-lite`.
  - The license check counts installed production packages, not bundled code. So 6.0.3 would need a production exception for `caniuse-lite`.
- **Release history.**
  - Glide's latest stable release, 6.0.3, is from 2024-02-03.
  - 6.0.4-alpha24, under the npm tag `beta`, is from 2025-10-08, and nothing has been published since.
  - TanStack Table 9.3.1 is from 2026-10-12, and TanStack Virtual 3.14.32 from 2026-12-03.
- **Lint.** `eslint-plugin-react-hooks` reports `react-hooks/incompatible-library` on `useVirtualizer` (React Compiler cannot memoize it). The project lints with `--max-warnings 0`, so TanStack Virtual would need a documented disable comment.
- **pnpm.** pnpm 12 lists `@tanstack/react-table` under "Packages awaiting approval" because the package ships agent skill files (`skills/`). They were not approved; the build does not use them.
- **CSP.**
  - Glide's CSS is a static file.
  - Linaria sets CSS variables through React's `style` prop, which goes through the CSSOM and is allowed by `style-src 'self'`.
  - No `<style>` element was injected at run time.

## Options considered

1. **Glide 6.0.4-alpha24, pinned** (chosen). It reaches every row, keeps memory flat, and has keyboard navigation, selection, copy, column resize and reorder, and an ARIA table built in. It passes the peer and license checks. The costs:
   - it is a pre-release, after almost two years without a stable release;
   - its `scrollTo` must be worked around past the height limit;
   - cells are drawn on a canvas, so per-type renderers are canvas drawing code;
   - the bundle is larger.
2. **TanStack Table + Virtual**, with Table modeling only the columns. It is small, maintained and React 19 ready, and it renders DOM that Tailwind can style. Not chosen, because Noila would have to write a lot itself:
   - a scaled scroller, because rows past 986,894 are unreachable;
   - keyboard navigation, selection and copy;
   - the column resize and reorder UI;
   - ARIA focus handling.
   This makes T3.2 much larger. Table's row model is unusable at this size (more than 300 MB per million rows).
3. **Glide 6.0.3**, the latest stable release. Not chosen. Its peer range excludes React 19, and it needs a production license exception for `caniuse-lite`, a package that is not even shipped.

## Decision

The maintainer chose option 1 in a question dialog on 2026-12-04: "Glide 6.0.4-alpha24 (Recommended)". The option as offered:
- the version is pinned exactly and used only through our own wrapper component, so that it can be replaced;
- the `scrollTo` error is worked around in our code;
- if no stable release comes or a blocking bug is found, the choice is reviewed in T3.2.

1. **Glide Data Grid is the data grid**, as MASTER.md §5 proposes, at exactly `6.0.4-alpha24` (MIT). The dependency is added by T3.2, not now, and recorded in ADR-0001 then.
   - Its peers `lodash`, `marked` and `react-responsive-carousel` are added explicitly with exact versions, so that pnpm does not choose them silently. All three are MIT.
2. **Rules for T3.2 and later grid tasks.** Each rule needs a test or a listed human check in the task named.
   - Only the wrapper component in `apps/desktop/src` imports `@glideapps/glide-data-grid`. The rest of the app uses the wrapper's own props (T3.2).
   - Rows come from result windows (§7.3). `getCellContent` reads a window cache and shows a loading cell for rows not yet loaded; the grid repaints loaded windows (T3.1, T3.2).
   - Going to a row past the height limit sets scrollTop proportionally instead of calling `scrollTo`. The test: going to rows 500,000 and 999,999 of a 1,000,000-row result shows those rows (T3.2, T3.7).
   - NULL is drawn apart from the empty string and from the text "NULL". Copy uses our own formats, so that a NULL is never copied as the text "NULL" (T3.2, T3.6).
   - The grid's theme comes from the app's light and dark tokens (T3.2, human check).
   - The accessibility table is checked with Narrator, as a human check item, because only the ARIA attributes were measured here (T3.2).
   - Glide's CSS stays a static import; the CSP is not loosened for the grid (ADR-0008).
3. **Review.** T3.2 reviews this choice if there is still no stable 6.0.4 release, or earlier if a blocking bug is found. Replacing it means a new ADR. The fallback is option 2, whose costs are listed above.

## Consequences

- ADR-0001's data grid row is decided. ADR-0002 gets an update for the license finding about 6.0.3.
- No dependency changes on `main` now. The spike's packages stay on the spike branch.
- T3.2 carries the rules in point 2. T3.7 measures the real grid, with windows from Rust, against §11.5.
- If T3.2 adds the grid before the scroll workaround or the NULL copy rule is in place, it enters the gap in `KNOWN_ISSUES.md`.

## What was verified, and what was not

Verified on 2026-12-04, with the results above:
- in WebView2 on Windows 11: three runs of three rounds, process memory per grid, and keyboard and copy in both Glide versions;
- in a Chromium browser with the Vite development build: React warnings, with Glide 6.0.3;
- the peer check, the license check and production packages, for both Glide versions.

Not verified:
- a mid-range laptop, a 60 Hz display, and a device pixel ratio above 1: a canvas grid draws more pixels at 150 % or 200 % scale;
- mouse-wheel and touchpad smoothness as numbers: the scroll tests set scrollTop once per frame, and three wheel bursts were only looked at;
- Linux (WebKitGTK) and macOS (WKWebView), where the height limit and canvas speed may differ;
- windows of rows arriving asynchronously from Rust, loading cells, and repainting loaded windows;
- editing and overlay editors, column resize and reorder, custom cell renderers, theming and dark mode;
- screen readers;
- a scaled scroller or keyboard navigation for TanStack: neither was built;
- process memory and React development warnings with 6.0.4-alpha24 (measured with 6.0.3 only);
- memory over a long session.
