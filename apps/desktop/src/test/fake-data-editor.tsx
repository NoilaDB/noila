// A stand-in for the grid library's DataEditor in tests (src/test-setup.ts). jsdom has no canvas and no layout, so
// the real editor draws nothing there; this one renders the cells that the wrapper gives it as a table, and keeps
// its last props for the tests that call the editor's callbacks. The real editor is tested by the WebDriver smoke
// test and by the visual checks (ADR-0030).

import { type DataEditorProps, type GridCell, GridCellKind } from "@glideapps/glide-data-grid";
import { useLayoutEffect } from "react";

/** The rows that the stand-in renders, like the library's table for screen readers. */
export const FAKE_VISIBLE_ROWS = 50;

export const fakeDataEditor: { props: DataEditorProps | null } = { props: null };

function cellText(cell: GridCell): string {
  switch (cell.kind) {
    case GridCellKind.Text:
      return cell.displayData;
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
