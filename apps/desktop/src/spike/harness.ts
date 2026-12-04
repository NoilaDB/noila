// Spike T1.6b: the measurements run against each grid. Throwaway code on the spike branch.

export interface VisibleRows {
  readonly first: number;
  readonly last: number;
}

/** What a grid gives the harness once it has mounted and painted. */
export interface GridHandle {
  /** The element that scrolls vertically. */
  readonly scroller: HTMLElement;
  /** The element that holds the whole grid. */
  readonly container: HTMLElement;
  /** The rows the grid shows now, as 0-based data row indexes. */
  visibleRows(): VisibleRows | null;
  /** Scrolls with the grid's own API so that the row is visible. */
  scrollToRow(row: number): void;
}

export interface FrameStats {
  readonly frames: number;
  readonly fps: number;
  readonly p50: number;
  readonly p95: number;
  readonly p99: number;
  readonly max: number;
  readonly over33: number;
  readonly over50: number;
  readonly longTasks: number;
  readonly longTaskMs: number;
}

interface MemoryInfo {
  readonly usedJSHeapSize: number;
}

export function heapMb(): number | null {
  const memory = (performance as Performance & { memory?: MemoryInfo }).memory;
  return memory === undefined ? null : round(memory.usedJSHeapSize / 1_048_576, 1);
}

export function round(value: number, digits = 2): number {
  const f = 10 ** digits;
  return Math.round(value * f) / f;
}

export function nextFrame(): Promise<number> {
  return new Promise((resolve) => requestAnimationFrame(resolve));
}

export async function frames(count: number): Promise<void> {
  for (let i = 0; i < count; i++) {
    await nextFrame();
  }
}

function percentile(sorted: readonly number[], p: number): number {
  if (sorted.length === 0) return 0;
  const index = Math.min(sorted.length - 1, Math.floor((p / 100) * sorted.length));
  return sorted[index] ?? 0;
}

function observeLongTasks(): { stop(): { count: number; ms: number } } {
  let count = 0;
  let ms = 0;
  let observer: PerformanceObserver | null = null;
  try {
    observer = new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) {
        count += 1;
        ms += entry.duration;
      }
    });
    observer.observe({ type: "longtask", buffered: false });
  } catch {
    observer = null;
  }
  return {
    stop() {
      observer?.disconnect();
      return { count, ms: round(ms, 0) };
    },
  };
}

/** Calls `step` once per animation frame for `durationMs` and records the frame times. */
export async function measureFrames(durationMs: number, step: () => void): Promise<FrameStats> {
  const times: number[] = [];
  const longTasks = observeLongTasks();
  let last = await nextFrame();
  const start = last;
  for (;;) {
    step();
    const now = await nextFrame();
    times.push(now - last);
    last = now;
    if (now - start >= durationMs) break;
  }
  const tasks = longTasks.stop();
  const sorted = [...times].sort((a, b) => a - b);
  const total = last - start;
  return {
    frames: times.length,
    fps: round((times.length * 1000) / total, 1),
    p50: round(percentile(sorted, 50), 1),
    p95: round(percentile(sorted, 95), 1),
    p99: round(percentile(sorted, 99), 1),
    max: round(sorted[sorted.length - 1] ?? 0, 1),
    over33: times.filter((t) => t > 33.4).length,
    over50: times.filter((t) => t > 50).length,
    longTasks: tasks.count,
    longTaskMs: tasks.ms,
  };
}

export interface JumpStats {
  readonly jumps: number;
  readonly avgMs: number;
  readonly maxMs: number;
  readonly wrongRows: number;
}

/**
 * Sets scrollTop to random positions and waits two frames each time. A jump counts as wrong when the
 * first visible row is more than 2 rows away from the row the scroll fraction points to.
 */
export async function measureJumps(
  handle: GridHandle,
  rowCount: number,
  count: number,
): Promise<JumpStats> {
  const durations: number[] = [];
  let wrongRows = 0;
  let seed = 12345;
  for (let i = 0; i < count; i++) {
    seed = (Math.imul(seed, 1103515245) + 12345) >>> 0;
    const fraction = (seed % 10_000) / 10_000;
    const el = handle.scroller;
    const max = el.scrollHeight - el.clientHeight;
    const t0 = performance.now();
    el.scrollTop = Math.round(max * fraction);
    await frames(2);
    durations.push(performance.now() - t0);
    const visible = handle.visibleRows();
    const shown = visible === null ? 0 : visible.last - visible.first + 1;
    const expected = Math.round((rowCount - shown) * fraction);
    if (visible === null || Math.abs(visible.first - expected) > 2) wrongRows += 1;
  }
  return {
    jumps: count,
    avgMs: round(durations.reduce((a, b) => a + b, 0) / durations.length, 1),
    maxMs: round(Math.max(...durations), 1),
    wrongRows,
  };
}

export interface A11yStats {
  readonly gridRole: number;
  readonly ariaRowCount: string | null;
  readonly ariaColCount: string | null;
  readonly rowsInDom: number;
  readonly cellsInDom: number;
  readonly domNodes: number;
}

export function a11yStats(container: HTMLElement): A11yStats {
  const grid = container.querySelector('[role="grid"]');
  return {
    gridRole: container.querySelectorAll('[role="grid"]').length,
    ariaRowCount: grid?.getAttribute("aria-rowcount") ?? null,
    ariaColCount: grid?.getAttribute("aria-colcount") ?? null,
    rowsInDom: container.querySelectorAll('[role="row"]').length,
    cellsInDom: container.querySelectorAll('[role="gridcell"]').length,
    domNodes: container.getElementsByTagName("*").length,
  };
}

/** Rows whose element overlaps the scroller's visible area, read from aria-rowindex (header = 1). */
export function visibleRowsFromDom(
  scroller: HTMLElement,
  headerHeight: number,
): VisibleRows | null {
  const box = scroller.getBoundingClientRect();
  const top = box.top + headerHeight;
  let first = Number.POSITIVE_INFINITY;
  let last = Number.NEGATIVE_INFINITY;
  for (const row of scroller.querySelectorAll<HTMLElement>('[role="row"][aria-rowindex]')) {
    const index = Number(row.getAttribute("aria-rowindex")) - 2;
    if (index < 0) continue;
    const r = row.getBoundingClientRect();
    if (r.bottom > top + 1 && r.top < box.bottom - 1) {
      first = Math.min(first, index);
      last = Math.max(last, index);
    }
  }
  return Number.isFinite(first) ? { first, last } : null;
}
