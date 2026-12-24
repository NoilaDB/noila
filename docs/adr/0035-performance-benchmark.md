# ADR-0035: How the performance budgets are measured
- Status: accepted
- Date: 2026-12-24

## Context

T3.7 (MASTER.md §13) is "Performance. Benchmark the 1M-row table; record numbers in `docs/perf.md`. AC: numbers recorded; gaps against §11.5 entered in `KNOWN_ISSUES.md`." §11.5 has budgets for the start, scrolling, memory and the installer, and T10.4 measures against them again.

What shaped the decisions:

- **Numbers must come from a release build in its own window.** A hidden or covered webview draws fewer frames, and a debug build is slower.
- **The data tab shows one page of at most 5,000 rows** (ADR-0031), so "scrolling a 1,000,000-row table" means scrolling a page and going through the pages.
- **The app's own configuration has no debugging port**, which WebDriver needs (ADR-0025).

## Options considered

| Question | Options | Chosen |
|---|---|---|
| Who measures | a person with a stopwatch and Task Manager; a script | a script, `pnpm perf`: T10.4 can run the same one again |
| How the app is driven | the page alone; WebDriver | WebDriver, with the helper of the smoke test, on a release build with the smoke test's configuration |
| Where it runs | in `pnpm check:int` and CI; by hand | by hand, on Windows: CI's machines are shared, and their times say nothing about a user's computer |
| What fails it | a missed budget; a wrong behavior | a wrong behavior, such as a page that does not come. A slow computer is not an error; the numbers are read by a person and written into `docs/perf.md` |
| Which memory | the working set; the private working set | both are printed. The private working set adds up over processes, and Task Manager shows it; the working set counts shared memory once for each process |
| Start | until the window is there; until the first content | from the process's start, as Windows records it, to the page's first contentful paint |

## Decision

1. `pnpm perf` builds the app in release with the smoke test's configuration, runs `perf_app` and `int_execute` against it, and builds the installer last, so that `target/release` ends with the app itself. It stops at the first step that fails, and runs only on Windows.
2. `perf_app` is a test target of the app, ignored by `cargo test`. Its name does not start with `int_`, so `pnpm check:int` does not run it; `pnpm check` compiles it on Windows.
3. Before it scrolls, it measures the frames without scrolling, and stops if there are 50 a second or fewer, because the window is then probably covered.
4. The scripts' access to programs and files moved from `scripts/check-int.mjs` to `scripts/lib/repo-io.mjs`, which both commands use.

## Consequences

- The benchmark needs Docker, the tools of `pnpm webdriver:setup` and a few minutes in which nothing else runs.
- Linux and macOS have no benchmark. `perf_app` reads the memory from Windows' own counters.
- The numbers depend on the computer, so each entry in `docs/perf.md` names it. The budget's mid-range laptop was not available (KI-67).

## What was verified, and what was not

See docs/PROGRESS.md, T3.7, and `docs/perf.md`. Two runs on one computer agreed within a tenth, except for the slowest frame, the first load of the table and the highest memory with large texts. Not verified: another computer, a covered window (the check for it was not made to fail), and scrolling with a mouse wheel or a touchpad.
