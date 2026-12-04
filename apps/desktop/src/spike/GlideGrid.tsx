// Spike T1.6b: Glide Data Grid with 1,000,000 rows. Throwaway code on the spike branch.
import "@glideapps/glide-data-grid/dist/index.css";
import {
  DataEditor,
  GridCellKind,
  type DataEditorRef,
  type GridCell,
  type GridColumn,
  type Item,
  type Rectangle,
} from "@glideapps/glide-data-grid";
import { useCallback, useEffect, useRef } from "react";
import { COLUMNS, ROW_COUNT, ROW_HEIGHT, cellText } from "./data";
import { frames, type GridHandle } from "./harness";

const columns: GridColumn[] = COLUMNS.map((c) => ({ id: c.id, title: c.title, width: c.width }));

function getCellContent([col, row]: Item): GridCell {
  const text = cellText(row, col);
  if (text === null) {
    return {
      kind: GridCellKind.Text,
      data: "",
      displayData: "NULL",
      allowOverlay: false,
      readonly: true,
      themeOverride: { textDark: "#9ca3af" },
    };
  }
  return {
    kind: GridCellKind.Text,
    data: text,
    displayData: text,
    allowOverlay: false,
    readonly: true,
  };
}

export function GlideGrid({ onReady }: { onReady: (handle: GridHandle) => void }) {
  const containerRef = useRef<HTMLDivElement>(null);
  const editorRef = useRef<DataEditorRef>(null);
  const region = useRef<Rectangle | null>(null);

  const onVisibleRegionChanged = useCallback((range: Rectangle) => {
    region.current = range;
  }, []);

  useEffect(() => {
    let cancelled = false;
    void frames(2).then(() => {
      const container = containerRef.current;
      const scroller = container?.querySelector<HTMLElement>(".dvn-scroller");
      if (cancelled || container === null || scroller === null || scroller === undefined) return;
      onReady({
        container,
        scroller,
        visibleRows: () => {
          const r = region.current;
          return r === null
            ? null
            : { first: r.y, last: Math.min(ROW_COUNT - 1, r.y + r.height - 1) };
        },
        scrollToRow: (row) => {
          editorRef.current?.scrollTo(0, row, "vertical", 0, 0, { vAlign: "start" });
        },
      });
    });
    return () => {
      cancelled = true;
    };
  }, [onReady]);

  return (
    <div ref={containerRef} className="spike-grid">
      <DataEditor
        ref={editorRef}
        columns={columns}
        rows={ROW_COUNT}
        rowHeight={ROW_HEIGHT}
        getCellContent={getCellContent}
        getCellsForSelection={true}
        onVisibleRegionChanged={onVisibleRegionChanged}
        width="100%"
        height="100%"
      />
    </div>
  );
}
