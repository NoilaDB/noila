// A stand-in for the grid library's DataEditor in tests (src/test-setup.ts). jsdom has no canvas and no layout, so
// the real editor draws nothing there; this one renders the cells that the wrapper gives it as a table, and keeps
// its last props for the tests that call the editor's callbacks. The real editor is tested by the WebDriver smoke
// test and by the visual checks (ADR-0030).

import {
  CompactSelection,
  type DataEditorProps,
  type GridCell,
  GridCellKind,
  type GridKeyEventArgs,
  type GridSelection,
  type TextCell,
} from "@glideapps/glide-data-grid";
import { type KeyboardEvent, useLayoutEffect } from "react";
import { type Mock, vi } from "vitest";

/** The rows that the stand-in renders, like the library's table for screen readers. */
export const FAKE_VISIBLE_ROWS = 50;

export const fakeDataEditor: { props: DataEditorProps | null } = { props: null };

/** A text cell holding `text`, as the grid's cell editor gives it to `onCellEdited`. */
export function editedText(text: string): TextCell {
  return { kind: GridCellKind.Text, data: text, displayData: text, allowOverlay: true };
}

/** A key press in the grid, as the library reports it. */
export function keyPress(
  key: string,
  code: string,
  held: Partial<Record<"ctrlKey" | "metaKey" | "shiftKey" | "altKey", boolean>> = {},
): GridKeyEventArgs & { cancel: Mock<() => void> } {
  return {
    bounds: undefined,
    key,
    keyCode: 0,
    altKey: false,
    shiftKey: false,
    ctrlKey: false,
    metaKey: false,
    ...held,
    cancel: vi.fn<() => void>(),
    stopPropagation: () => undefined,
    preventDefault: () => undefined,
    rawEvent: { code } as KeyboardEvent<HTMLElement>,
    location: undefined,
  };
}

/** A selection of the cell at `col` and `row`, and of the rows `rows`, as the grid reports it. */
export function selectionOf(col: number, row: number, rows: number[] = []): GridSelection {
  return {
    current: { cell: [col, row], range: { x: col, y: row, width: 1, height: 1 }, rangeStack: [] },
    columns: CompactSelection.empty(),
    rows: rows.reduce((selection, index) => selection.add(index), CompactSelection.empty()),
  };
}

/** A selection of `columns`, `rows` and the cells of `range`, as the grid reports it. */
export function areaSelection({
  columns = [],
  rows = [],
  range,
}: {
  columns?: number[];
  rows?: number[];
  range?: { x: number; y: number; width: number; height: number };
}): GridSelection {
  const set = (indexes: number[]) =>
    indexes.reduce((selection, index) => selection.add(index), CompactSelection.empty());
  return {
    ...(range === undefined
      ? {}
      : { current: { cell: [range.x, range.y] as const, range, rangeStack: [] } }),
    columns: set(columns),
    rows: set(rows),
  };
}

function cellText(cell: GridCell): string {
  switch (cell.kind) {
    case GridCellKind.Text:
      // As the library's table for screen readers: a text cell's data, which may differ from what it draws.
      return cell.data;
    case GridCellKind.Custom:
      return cell.copyData;
    default:
      return "";
  }
}

export function FakeDataEditor(props: DataEditorProps) {
  useLayoutEffect(() => {
    fakeDataEditor.props = props;
  });
  const rows = Math.min(props.rows, FAKE_VISIBLE_ROWS);
  return (
    <table role="grid" aria-rowcount={props.rows + 1}>
      <thead>
        <tr>
          {props.columns.map((column) => (
            <th
              key={column.id ?? column.title}
              role="columnheader"
              data-width={"width" in column ? column.width : undefined}
              data-font={column.themeOverride?.fontFamily}
            >
              {column.title}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {Array.from({ length: rows }, (_, row) => (
          <tr key={row}>
            {props.columns.map((column, col) => {
              const cell = props.getCellContent([col, row]);
              return (
                <td
                  key={column.id ?? column.title}
                  role="gridcell"
                  data-kind={cell.kind}
                  data-align={cell.contentAlign}
                >
                  {cellText(cell)}
                </td>
              );
            })}
          </tr>
        ))}
      </tbody>
    </table>
  );
}
