// What the data tab sends to Rust to copy the selected cells (T3.6, ADR-0034). Rust writes the text of each format;
// here each cell gets the kind that says what its text means, and each row its key, by which Rust reads the values of
// which the webview holds only the first bytes.

import type {
  Cell,
  ColumnValueItem,
  CopyCellItem,
  CopyFormatItem,
  CopyRequest_Deserialize,
  ResultColumnItem,
} from "../ipc/bindings";
import type { GridArea } from "../results/DataGrid";
import { baseType, columnLayout, editText, isCut } from "../results/cell-model";
import { DECIMAL } from "./edit-model";

/** The formats of the Copy menu, in its order. Ctrl+C copies `values`. */
export const COPY_FORMATS = [
  "values",
  "csv",
  "tsv",
  "json",
  "sqlInsert",
] as const satisfies readonly CopyFormatItem[];

/** `cell`, of a column of type `typeName`, as it is copied. */
export function copyCell(cell: Cell, typeName: string): CopyCellItem {
  if (cell === null) {
    return { kind: "null" };
  }
  if (typeof cell === "number") {
    return { kind: "number", value: editText(cell) ?? "" };
  }
  if (typeof cell === "string") {
    const base = baseType(typeName);
    if (base === "JSON") {
      return { kind: "json", value: cell };
    }
    if (base === "BIT" && /^[01]+$/.test(cell)) {
      return { kind: "bits", value: cell };
    }
    if (columnLayout(typeName) === "number" && DECIMAL.test(cell)) {
      // A staged value is text: an integer that a number holds is copied as the ones that were read.
      const held = base !== "DECIMAL" && Number.isSafeInteger(Number(cell));
      return held && String(Number(cell)) === cell
        ? { kind: "number", value: cell }
        : { kind: "exact", value: cell };
    }
    return { kind: "text", value: cell };
  }
  if (Array.isArray(cell)) {
    return { kind: "members", value: cell };
  }
  return "srid" in cell ? { kind: "geometry", value: cell } : { kind: "bytes", value: cell };
}

/** The request that copies `area` in `format`, or `null` if it holds no cell. */
export function copyRequest(
  format: CopyFormatItem,
  area: GridArea,
  columns: readonly ResultColumnItem[],
  source: {
    /** The cells of a row as the grid shows them, with their staged edits. */
    getRow: (row: number) => readonly Cell[] | undefined;
    /** Whether a new row's cell has no value yet. */
    isDefault: (row: number, column: number) => boolean;
    /** The row's key, or `null`. */
    keyOf: (row: number) => ColumnValueItem[] | null;
    timeZone: string | null;
  },
): CopyRequest_Deserialize | null {
  const chosen = area.columns.flatMap((index) => {
    const column = columns[index];
    return column === undefined ? [] : [{ index, column }];
  });
  const rows: CopyCellItem[][] = [];
  const keys: (ColumnValueItem[] | null)[] = [];
  for (const row of area.rows) {
    const cells = source.getRow(row);
    if (cells === undefined) {
      continue;
    }
    rows.push(
      chosen.map(({ index, column }) =>
        source.isDefault(row, index)
          ? { kind: "default" }
          : copyCell(cells[index] ?? null, column.typeName),
      ),
    );
    keys.push(chosen.some(({ index }) => isCut(cells[index])) ? source.keyOf(row) : null);
  }
  if (rows.length === 0 || chosen.length === 0) {
    return null;
  }
  return {
    format,
    columns: chosen.map(({ column }) => column.name),
    rows,
    keys,
    timestampZone: chosen.some(({ column }) => baseType(column.typeName) === "TIMESTAMP")
      ? source.timeZone
      : null,
  };
}
