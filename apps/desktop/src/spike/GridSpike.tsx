// Spike T1.6b: the page that mounts one grid at a time and measures it. Throwaway code on the spike branch.
//
// "Run all" queues every variant for three rounds and reloads the page before each run, so that one
// grid's memory does not count against the next. Results stay in sessionStorage until "Clear".
import "./spike.css";
import {
  useCallback,
  useEffect,
  useState,
  version as reactVersion,
  type ComponentType,
} from "react";
import { COLUMNS, ROW_COUNT, ROW_HEIGHT } from "./data";
import { cspViolations } from "./csp-watch";
import {
  a11yStats,
  frames,
  heapMb,
  measureFrames,
  measureJumps,
  round,
  type GridHandle,
  type VisibleRows,
} from "./harness";

type Variant = "glide" | "tanstack-rows" | "tanstack-columns";
// tanstack-columns runs after glide, so that its "before" heap is not the garbage of tanstack-rows.
const VARIANTS: readonly Variant[] = ["glide", "tanstack-columns", "tanstack-rows"];
const ROUNDS = 3;
const QUEUE_KEY = "spike.queue";
const RESULTS_KEY = "spike.results";

type GridComponent = ComponentType<{ onReady: (handle: GridHandle) => void }>;

interface Active {
  readonly variant: Variant;
  readonly Grid: GridComponent;
  readonly benchmark: boolean;
  readonly importMs: number;
  readonly heapBefore: number | null;
  readonly t0: number;
}

type Result = Record<string, unknown> & { variant: Variant };

async function loadGrid(variant: Variant): Promise<GridComponent> {
  if (variant === "glide") {
    const m = await import("./GlideGrid");
    return m.GlideGrid;
  }
  const m = await import("./TanStackGrid");
  const mode = variant === "tanstack-rows" ? "rows" : "columns";
  const Grid: GridComponent = ({ onReady }) => <m.TanStackGrid mode={mode} onReady={onReady} />;
  return Grid;
}

function readList<T>(key: string): T[] {
  const raw = sessionStorage.getItem(key);
  return raw === null ? [] : (JSON.parse(raw) as T[]);
}

function writeList(key: string, list: readonly unknown[]): void {
  sessionStorage.setItem(key, JSON.stringify(list));
}

// Taken once per page load, outside React, so that StrictMode's second effect run cannot advance it.
const queuedVariant: Variant | undefined = (() => {
  const queue = readList<Variant>(QUEUE_KEY);
  const next = queue.shift();
  if (next !== undefined) writeList(QUEUE_KEY, queue);
  return next;
})();

async function prepare(variant: Variant, benchmark: boolean): Promise<Active> {
  const heapBefore = heapMb();
  const ti = performance.now();
  const Grid = await loadGrid(variant);
  const importMs = performance.now() - ti;
  return { variant, Grid, benchmark, importMs, heapBefore, t0: performance.now() };
}

function rows(v: VisibleRows | null): string {
  return v === null ? "none" : `${String(v.first)}-${String(v.last)}`;
}

async function runBenchmark(handle: GridHandle, active: Active, mountMs: number): Promise<Result> {
  await frames(10);
  const heapAfterMount = heapMb();
  // Glide builds its accessibility table in a debounced memo, so wait before counting.
  await new Promise((resolve) => setTimeout(resolve, 700));
  const a11yAtMount = a11yStats(handle.container);
  const scroller = handle.scroller;
  const idle = await measureFrames(1000, () => undefined);
  const slow = await measureFrames(3000, () => {
    scroller.scrollTop += ROW_HEIGHT;
  });
  scroller.scrollTop = 0;
  await frames(5);
  const fast = await measureFrames(3000, () => {
    scroller.scrollTop += ROW_HEIGHT * 100;
  });
  const jumps = await measureJumps(handle, ROW_COUNT, 30);

  scroller.scrollTop = scroller.scrollHeight;
  await frames(3);
  const bottom = {
    scrollHeight: scroller.scrollHeight,
    scrollTop: Math.round(scroller.scrollTop),
    clientHeight: scroller.clientHeight,
    visible: rows(handle.visibleRows()),
  };
  handle.scrollToRow(ROW_COUNT - 1);
  await frames(3);
  const apiLast = rows(handle.visibleRows());
  handle.scrollToRow(500_000);
  await frames(3);
  const apiMiddle = rows(handle.visibleRows());
  handle.scrollToRow(0);
  await frames(3);

  return {
    variant: active.variant,
    react: reactVersion,
    userAgent: navigator.userAgent,
    dpr: window.devicePixelRatio,
    viewport: `${String(window.innerWidth)}x${String(window.innerHeight)}`,
    importMs: round(active.importMs, 0),
    mountMs: round(mountMs, 0),
    heapMb: { before: active.heapBefore, afterMount: heapAfterMount, end: heapMb() },
    a11yAtMount,
    idle,
    slow,
    fast,
    jumps,
    bottom,
    apiLast,
    apiMiddle,
    cspViolations: cspViolations(),
  };
}

function summary(r: Result): string {
  const f = (key: string): string => {
    const s = r[key] as
      { fps: number; p95: number; max: number; over33: number; longTasks: number } | undefined;
    return s === undefined
      ? "-"
      : `fps ${String(s.fps)} p95 ${String(s.p95)} max ${String(s.max)} >33ms ${String(s.over33)} long ${String(s.longTasks)}`;
  };
  const heap = r.heapMb as { before: number | null; afterMount: number | null; end: number | null };
  const a = r.a11yAtMount as {
    gridRole: number;
    ariaRowCount: string | null;
    rowsInDom: number;
    domNodes: number;
  };
  const j = r.jumps as { avgMs: number; maxMs: number; wrongRows: number };
  const b = r.bottom as { scrollHeight: number; visible: string };
  return [
    `${r.variant}: import ${String(r.importMs)} ms, mount ${String(r.mountMs)} ms`,
    `  heap MB ${String(heap.before)} -> ${String(heap.afterMount)} -> ${String(heap.end)}`,
    `  idle ${f("idle")}`,
    `  slow ${f("slow")}`,
    `  fast ${f("fast")}`,
    `  jumps avg ${String(j.avgMs)} max ${String(j.maxMs)} wrong ${String(j.wrongRows)}`,
    `  bottom ${b.visible} (scrollHeight ${String(b.scrollHeight)})`,
    `  api last ${String(r.apiLast)}, middle ${String(r.apiMiddle)}`,
    `  a11y grid ${String(a.gridRole)} rowcount ${String(a.ariaRowCount)} rows ${String(a.rowsInDom)} dom ${String(a.domNodes)}`,
    `  csp ${String((r.cspViolations as unknown[]).length)}`,
  ].join("\n");
}

function handleReady(
  handle: GridHandle,
  current: Active | null,
  setStatus: (status: string) => void,
  setResults: (results: Result[]) => void,
): void {
  if (current === null) return;
  const mountMs = performance.now() - current.t0;
  if (!current.benchmark) {
    setStatus(`${current.variant} mounted in ${String(round(mountMs, 0))} ms`);
    return;
  }
  setStatus(`measuring ${current.variant}`);
  void runBenchmark(handle, current, mountMs).then((result) => {
    const all = [...readList<Result>(RESULTS_KEY), result];
    writeList(RESULTS_KEY, all);
    setResults(all);
    const remaining = readList<Variant>(QUEUE_KEY).length;
    setStatus(remaining > 0 ? `next run, ${String(remaining)} left` : "done");
    if (remaining > 0) window.location.reload();
  });
}

export function GridSpike() {
  const [active, setActive] = useState<Active | null>(null);
  const [results, setResults] = useState<Result[]>(() => readList<Result>(RESULTS_KEY));
  const [status, setStatus] = useState("idle");

  const show = (variant: Variant) => {
    setActive(null);
    setStatus(`loading ${variant}`);
    void prepare(variant, false).then((next) => {
      setActive(next);
    });
  };

  useEffect(() => {
    if (queuedVariant === undefined) return;
    let cancelled = false;
    void prepare(queuedVariant, true).then((ready) => {
      if (cancelled) return;
      setActive(ready);
    });
    return () => {
      cancelled = true;
    };
  }, []);

  const onReady = useCallback(
    (handle: GridHandle) => {
      handleReady(handle, active, setStatus, setResults);
    },
    [active],
  );

  const runAll = () => {
    const queue: Variant[] = [];
    for (let i = 0; i < ROUNDS; i++) queue.push(...VARIANTS);
    writeList(RESULTS_KEY, []);
    writeList(QUEUE_KEY, queue);
    window.location.reload();
  };

  const clear = () => {
    writeList(RESULTS_KEY, []);
    writeList(QUEUE_KEY, []);
    setResults([]);
  };

  const copy = () => {
    void navigator.clipboard.writeText(JSON.stringify(results, null, 2));
  };

  const Grid = active?.Grid;
  return (
    <div className="spike-page">
      <div className="spike-bar">
        <strong>T1.6b</strong>
        <span>
          {ROW_COUNT.toLocaleString("en")} rows x {COLUMNS.length} columns, React {reactVersion}
        </span>
        {VARIANTS.map((v) => (
          <button
            key={v}
            type="button"
            onClick={() => {
              show(v);
            }}
          >
            Show {v}
          </button>
        ))}
        <button type="button" onClick={runAll}>
          Run all ({ROUNDS} rounds)
        </button>
        <button type="button" onClick={copy}>
          Copy JSON
        </button>
        <button type="button" onClick={clear}>
          Clear
        </button>
        <span id="spike-status">{status}</span>
      </div>
      <div className="spike-main">
        {Grid === undefined ? (
          <div className="spike-grid" />
        ) : (
          <Grid key={active?.t0} onReady={onReady} />
        )}
        <div id="spike-results" className="spike-results">
          {results.map(summary).join("\n\n")}
        </div>
      </div>
    </div>
  );
}
