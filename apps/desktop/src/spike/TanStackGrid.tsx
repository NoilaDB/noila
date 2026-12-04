// Spike T1.6b: TanStack Table v9 + TanStack Virtual with 1,000,000 rows. Throwaway code on the spike branch.
//
// mode "rows": the usual pattern. Table gets 1,000,000 row objects ({ i }) and builds its row model.
// mode "columns": Table only models the columns (data = []); Virtual counts 1,000,000 rows and each
// visible row is read from the data source by index, as a grid fed by result windows would do.
import {
  columnSizingFeature,
  createColumnHelper,
  tableFeatures,
  useTable,
} from "@tanstack/react-table";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useEffect, useMemo, useRef, type ReactNode } from "react";
import { COLUMNS, ROW_COUNT, ROW_HEIGHT, cellText } from "./data";
import { frames, visibleRowsFromDom, type GridHandle } from "./harness";

interface SpikeRow {
  readonly i: number;
}

const features = tableFeatures({ columnSizingFeature });
const helper = createColumnHelper<typeof features, SpikeRow>();
const columns = helper.columns(
  COLUMNS.map((c, index) =>
    helper.accessor((row) => cellText(row.i, index), {
      id: c.id,
      header: c.title,
      size: c.width,
      cell: (info) => renderValue(info.getValue()),
    }),
  ),
);
const NO_ROWS: SpikeRow[] = [];
const HEADER_HEIGHT = 36;

function renderValue(value: string | null): ReactNode {
  return value === null ? <span className="spike-null">NULL</span> : value;
}

export type TanStackMode = "rows" | "columns";

export function TanStackGrid({
  mode,
  onReady,
}: {
  mode: TanStackMode;
  onReady: (handle: GridHandle) => void;
}) {
  const containerRef = useRef<HTMLDivElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const data = useMemo(
    () => (mode === "rows" ? Array.from({ length: ROW_COUNT }, (_, i) => ({ i })) : NO_ROWS),
    [mode],
  );
  const table = useTable({ features, columns, data });
  const rows = mode === "rows" ? table.getRowModel().rows : null;
  const count = rows === null ? ROW_COUNT : rows.length;
  const leafColumns = table.getAllLeafColumns();
  const totalWidth = table.getTotalSize();

  // eslint-disable-next-line react-hooks/incompatible-library -- spike finding: React Compiler cannot memoize useVirtualizer; the project does not use the compiler.
  const virtualizer = useVirtualizer({
    count,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 10,
  });

  useEffect(() => {
    let cancelled = false;
    void frames(2).then(() => {
      const container = containerRef.current;
      const scroller = scrollRef.current;
      if (cancelled || container === null || scroller === null) return;
      onReady({
        container,
        scroller,
        visibleRows: () => visibleRowsFromDom(scroller, HEADER_HEIGHT),
        scrollToRow: (row) => {
          virtualizer.scrollToIndex(row, { align: "start" });
        },
      });
    });
    return () => {
      cancelled = true;
    };
  }, [onReady, virtualizer]);

  return (
    <div ref={containerRef} className="spike-grid">
      <div
        ref={scrollRef}
        role="grid"
        aria-label="TanStack spike grid"
        aria-rowcount={ROW_COUNT + 1}
        aria-colcount={COLUMNS.length}
        tabIndex={0}
        className="spike-ts-scroller"
      >
        <div role="rowgroup" className="spike-ts-head" style={{ width: totalWidth }}>
          {table.getHeaderGroups().map((group) => (
            <div
              key={group.id}
              role="row"
              aria-rowindex={1}
              className="spike-ts-row"
              style={{ height: HEADER_HEIGHT }}
            >
              {group.headers.map((header) => (
                <div
                  key={header.id}
                  role="columnheader"
                  className="spike-ts-cell"
                  style={{ width: header.getSize() }}
                >
                  <table.FlexRender header={header} />
                </div>
              ))}
            </div>
          ))}
        </div>
        <div
          role="rowgroup"
          style={{ height: virtualizer.getTotalSize(), width: totalWidth, position: "relative" }}
        >
          {virtualizer.getVirtualItems().map((item) => {
            const row = rows?.[item.index];
            return (
              <div
                key={item.key}
                role="row"
                aria-rowindex={item.index + 2}
                className="spike-ts-row spike-ts-body-row"
                style={{ height: ROW_HEIGHT, transform: `translateY(${String(item.start)}px)` }}
              >
                {row === undefined
                  ? leafColumns.map((column, ci) => (
                      <div
                        key={column.id}
                        role="gridcell"
                        className="spike-ts-cell"
                        style={{ width: column.getSize() }}
                      >
                        {renderValue(cellText(item.index, ci))}
                      </div>
                    ))
                  : row.getAllCells().map((cell) => (
                      <div
                        key={cell.id}
                        role="gridcell"
                        className="spike-ts-cell"
                        style={{ width: cell.column.getSize() }}
                      >
                        <table.FlexRender cell={cell} />
                      </div>
                    ))}
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
