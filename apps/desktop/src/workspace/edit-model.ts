// The data tab's staged edits (MASTER.md §7.5, T3.4, ADR-0032): changed cells, deleted rows and new rows of the
// page that the tab shows, until the user applies or discards them. Nothing here talks to Rust: `editRequest` turns
// the edits into the values that `apply_edits` checks and writes as SQL, so the webview writes no SQL.

import type {
  Cell,
  ColumnValueItem,
  EditColumn,
  EditItem,
  EditRequest,
  EditValueItem,
  ResultColumnItem,
} from "../ipc/bindings";
import { baseType, columnLayout, editText, wholePreview } from "../results/cell-model";
import { cleanHex } from "../results/value-view";

/** What the user entered in a cell: text, which for a binary column is its bytes in hex, or SQL NULL. */
export type Draft = string | null;

/** The staged edits of a page. Rows count from the page's first row; new rows follow the page's rows. */
export interface Edits {
  /** The changed cells of the page's rows: row → column → value. */
  updates: ReadonlyMap<number, ReadonlyMap<number, Draft>>;
  /** The page's rows that are to be deleted. */
  deletes: ReadonlySet<number>;
  /** The new rows: column → value. A column without a value gets its default. */
  inserts: readonly ReadonlyMap<number, Draft>[];
}

export const NO_EDITS: Edits = { updates: new Map(), deletes: new Set(), inserts: [] };

/** How the grid marks a cell. */
export type Mark = "changed" | "inserted" | "default" | "deleted";

/** The number of rows that the edits change, delete or add. */
export function editCount(edits: Edits): number {
  return edits.updates.size + edits.deletes.size + edits.inserts.length;
}

const HEX_TYPES = new Set(["BINARY", "VARBINARY", "BLOB"]);

/**
 * How the values of `column` are edited: as text, in the grid and in the cell viewer; as bytes in hex, in the cell
 * viewer only (T3.6); or not at all, as those of a generated column, geometry and VECTOR (KI-59).
 */
export function columnEditing(
  column: ResultColumnItem,
  info: EditColumn | undefined,
): "text" | "hex" | null {
  if (info === undefined || info.generated) {
    return null;
  }
  const base = baseType(column.typeName);
  if (HEX_TYPES.has(base)) {
    return "hex";
  }
  // BIT is laid out as bytes are, and edited as its bits.
  return columnLayout(column.typeName) !== "binary" || base === "BIT" ? "text" : null;
}

/** A decimal number as SQL reads it. */
export const DECIMAL = /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/;

/** The bits of a BIT value as the number that they are, which the server compares and stores as the bits. */
function bitsNumber(bits: string): EditValueItem {
  return { kind: "number", text: BigInt(`0b${bits}`).toString() };
}

const BITS = /^[01]{1,64}$/;

/** What is wrong with `draft` for a column of `typeName`, or `null`. The server checks the rest, such as lengths. */
function draftProblem(draft: Draft, typeName: string): EditProblem["problem"] | null {
  if (draft === null) {
    return null;
  }
  const base = baseType(typeName);
  if (base === "BIT") {
    return BITS.test(draft.trim()) ? null : "notBits";
  }
  if (HEX_TYPES.has(base)) {
    return cleanHex(draft) === null ? "notHex" : null;
  }
  return columnLayout(typeName) === "number" && !DECIMAL.test(draft.trim()) ? "notANumber" : null;
}

/**
 * The value of a `draft` that has no {@link draftProblem}, for a column of `typeName`: a number literal for a number
 * or BIT column, bytes for a binary one, else text.
 */
export function draftValue(draft: Draft, typeName: string): EditValueItem {
  if (draft === null) {
    return { kind: "null" };
  }
  const base = baseType(typeName);
  if (base === "BIT") {
    return bitsNumber(draft.trim());
  }
  if (HEX_TYPES.has(base)) {
    return { kind: "hex", text: cleanHex(draft) ?? draft };
  }
  return columnLayout(typeName) === "number"
    ? { kind: "number", text: draft.trim() }
    : { kind: "text", text: draft };
}

/**
 * The value that `cell`, as read, is sent as: to find its row by its key, and to compare a changed column with what
 * the user saw. `whole` is a binary value's hex, if the cell viewer has read it. `null` if the value cannot be sent
 * exactly: geometry, and bytes of which the grid has only the first.
 */
export function readValue(cell: Cell, typeName: string, whole?: string): EditValueItem | null {
  if (cell === null) {
    return { kind: "null" };
  }
  if (baseType(typeName) === "BIT") {
    // BIT comes as its bits in text, which the server would not compare as the value.
    return typeof cell === "string" && BITS.test(cell) ? bitsNumber(cell) : null;
  }
  if (typeof cell === "number") {
    return { kind: "number", text: Object.is(cell, -0) ? "-0" : String(cell) };
  }
  if (typeof cell === "string") {
    // DECIMAL values and integers beyond 2^53 are strings.
    return columnLayout(typeName) === "number"
      ? { kind: "number", text: cell }
      : { kind: "text", text: cell };
  }
  if (Array.isArray(cell)) {
    return { kind: "text", text: cell.join(",") };
  }
  if ("srid" in cell) {
    return null;
  }
  const hex = whole ?? wholePreview(cell);
  return hex === null ? null : { kind: "hex", text: hex };
}

/** The whole binary values of the page that the cell viewer has read, by {@link cellId}, as hex. */
export type WholeValues = ReadonlyMap<string, string>;

const NONE: WholeValues = new Map();

/** The key of a cell of the page in {@link WholeValues}. */
export function cellId(row: number, column: number): string {
  return `${String(row)},${String(column)}`;
}

/** Whether `draft` equals what `cell` holds, so that entering it changes nothing. */
function unchanged(cell: Cell | undefined, draft: Draft, whole: string | undefined): boolean {
  if (cell === undefined) {
    return false;
  }
  if (draft === null || cell === null) {
    return draft === null && cell === null;
  }
  if (typeof cell === "object" && !Array.isArray(cell)) {
    return !("srid" in cell) && cleanHex(draft) === (whole ?? wholePreview(cell));
  }
  return editText(cell) === draft;
}

/**
 * The edits with the cell at `row` and `column` set to `draft`. `rows` are the page's rows as read, and `whole` the
 * cell's whole bytes, if they were read.
 */
export function setCell(
  edits: Edits,
  rows: readonly (readonly Cell[])[],
  row: number,
  column: number,
  draft: Draft,
  whole?: string,
): Edits {
  if (row >= rows.length) {
    const at = row - rows.length;
    const inserted = edits.inserts[at];
    if (inserted === undefined) {
      return edits;
    }
    const next = new Map(inserted).set(column, draft);
    return {
      ...edits,
      inserts: edits.inserts.map((values, index) => (index === at ? next : values)),
    };
  }
  if (edits.deletes.has(row)) {
    return edits;
  }
  const updates = new Map(edits.updates);
  const changes = new Map(updates.get(row) ?? []);
  if (unchanged(rows[row]?.[column], draft, whole)) {
    changes.delete(column);
  } else {
    changes.set(column, draft);
  }
  if (changes.size === 0) {
    updates.delete(row);
  } else {
    updates.set(row, changes);
  }
  return { ...edits, updates };
}

/** The edits without the change of the cell at `row` and `column`; a new row's cell gets its default again. */
export function clearCell(edits: Edits, pageRows: number, row: number, column: number): Edits {
  const without = (values: ReadonlyMap<number, Draft>) =>
    new Map([...values].filter(([index]) => index !== column));
  if (row >= pageRows) {
    return {
      ...edits,
      inserts: edits.inserts.map((values, at) =>
        at === row - pageRows ? without(values) : values,
      ),
    };
  }
  const updates = new Map(edits.updates);
  const changes = without(updates.get(row) ?? new Map<number, Draft>());
  if (changes.size === 0) {
    updates.delete(row);
  } else {
    updates.set(row, changes);
  }
  return { ...edits, updates };
}

/** What the user entered in the cell at `row` and `column`, or `undefined` if nothing. */
export function draftOf(
  edits: Edits,
  pageRows: number,
  row: number,
  column: number,
): Draft | undefined {
  const values = row >= pageRows ? edits.inserts[row - pageRows] : edits.updates.get(row);
  return values?.get(column);
}

/** The edits with a new, empty row after the others. */
export function addRow(edits: Edits): Edits {
  return { ...edits, inserts: [...edits.inserts, new Map()] };
}

/**
 * The edits with `selected` rows deleted: a page's row is marked, and its changes dropped; a new row goes. If every
 * selected row is marked already, they are restored instead.
 */
export function toggleDeleted(edits: Edits, pageRows: number, selected: readonly number[]): Edits {
  const own = selected.filter((row) => row < pageRows);
  if (own.length > 0 && own.every((row) => edits.deletes.has(row))) {
    const deletes = new Set(edits.deletes);
    for (const row of own) {
      deletes.delete(row);
    }
    return { ...edits, deletes };
  }
  const deletes = new Set(edits.deletes);
  const updates = new Map(edits.updates);
  for (const row of own) {
    deletes.add(row);
    updates.delete(row);
  }
  const dropped = new Set(selected.filter((row) => row >= pageRows).map((row) => row - pageRows));
  return {
    updates,
    deletes,
    inserts: edits.inserts.filter((_, index) => !dropped.has(index)),
  };
}

/** The cell of `draft` in a column of `typeName`: bytes for a binary column, whole, however many they are. */
function draftCell(draft: Draft, typeName: string | undefined): Cell {
  if (draft === null || typeName === undefined || !HEX_TYPES.has(baseType(typeName))) {
    return draft;
  }
  const hex = cleanHex(draft);
  return hex === null ? draft : { byteLength: hex.length / 2, preview: hex };
}

/** The cells that the grid shows for `row`: the row as read with its changes, or a new row's values. */
export function shownRow(
  edits: Edits,
  rows: readonly (readonly Cell[])[],
  columns: readonly ResultColumnItem[],
  row: number,
): readonly Cell[] | undefined {
  if (row >= rows.length) {
    const inserted = edits.inserts[row - rows.length];
    if (inserted === undefined) {
      return undefined;
    }
    return columns.map((column, index) => draftCell(inserted.get(index) ?? null, column.typeName));
  }
  const read = rows[row];
  const changes = edits.updates.get(row);
  if (read === undefined || changes === undefined) {
    return read;
  }
  return read.map((cell, column) =>
    changes.has(column) ? draftCell(changes.get(column) ?? null, columns[column]?.typeName) : cell,
  );
}

/** How the grid marks the cell at `row` and `column`, or `null` for a cell as read. */
export function markOf(edits: Edits, pageRows: number, row: number, column: number): Mark | null {
  if (row >= pageRows) {
    return edits.inserts[row - pageRows]?.has(column) === true ? "inserted" : "default";
  }
  if (edits.deletes.has(row)) {
    return "deleted";
  }
  return edits.updates.get(row)?.has(column) === true ? "changed" : null;
}

/** Whether the page's row `row` can be found by its key: each key value can be sent exactly. */
export function rowFindable(
  rows: readonly (readonly Cell[])[],
  columns: readonly ResultColumnItem[],
  key: readonly string[],
  row: number,
): boolean {
  return key.every((name) => {
    const index = columns.findIndex((column) => column.name === name);
    const cell = rows[row]?.[index];
    const column = columns[index];
    return (
      cell !== undefined &&
      column !== undefined &&
      cell !== null &&
      readValue(cell, column.typeName) !== null
    );
  });
}

/** The key of the page's row `row`, as it was read, or `null` if the row cannot be found by it. */
export function rowKey(
  rows: readonly (readonly Cell[])[],
  columns: readonly ResultColumnItem[],
  key: readonly string[],
  row: number,
): ColumnValueItem[] | null {
  if (!rowFindable(rows, columns, key, row)) {
    return null;
  }
  return key.map((name) => {
    const index = columns.findIndex((column) => column.name === name);
    const value = readValue(rows[row]?.[index] ?? null, columns[index]?.typeName ?? "");
    return { column: name, value: value ?? { kind: "null" } };
  });
}

/** What is wrong with a staged value, at its row and column of the grid. */
export interface EditProblem {
  row: number;
  column: string;
  problem: "notANumber" | "notBits" | "notHex" | "required" | "notFindable";
}

/** The request of `edits`, and the grid row of each edit for the report; or the first problem found. */
export type Prepared =
  | { kind: "ready"; request: EditRequest; rowOfEdit: number[] }
  | { kind: "problem"; problem: EditProblem };

/**
 * Turns `edits` of the page's `rows`, with `columns` as the page read them, into the request of `apply_edits`:
 * updates, deletes, then new rows, each in grid order. `key` names the row key's columns; `info` says what the
 * table's columns allow, and `whole` holds the binary values that the cell viewer has read.
 */
export function editRequest(
  edits: Edits,
  rows: readonly (readonly Cell[])[],
  columns: readonly ResultColumnItem[],
  key: readonly string[],
  info: readonly EditColumn[],
  whole: WholeValues = NONE,
): Prepared {
  const items: EditItem[] = [];
  const rowOfEdit: number[] = [];
  const problem = (row: number, column: string, kind: EditProblem["problem"]): Prepared => ({
    kind: "problem",
    problem: { row, column, problem: kind },
  });

  for (const [row, changes] of [...edits.updates].sort(([a], [b]) => a - b)) {
    const found = rowKey(rows, columns, key, row);
    if (found === null) {
      return problem(row, key[0] ?? "", "notFindable");
    }
    const list = [];
    for (const [index, draft] of [...changes].sort(([a], [b]) => a - b)) {
      const column = columns[index];
      if (column === undefined) {
        continue;
      }
      const wrong = draftProblem(draft, column.typeName);
      if (wrong !== null) {
        return problem(row, column.name, wrong);
      }
      const original = readValue(
        rows[row]?.[index] ?? null,
        column.typeName,
        whole.get(cellId(row, index)),
      );
      if (original === null) {
        // Bytes of which the grid has only the first are edited once the cell viewer has read them all.
        return problem(row, column.name, "notFindable");
      }
      list.push({ column: column.name, original, value: draftValue(draft, column.typeName) });
    }
    items.push({ kind: "update", key: found, changes: list });
    rowOfEdit.push(row);
  }
  for (const row of [...edits.deletes].sort((a, b) => a - b)) {
    const found = rowKey(rows, columns, key, row);
    if (found === null) {
      return problem(row, key[0] ?? "", "notFindable");
    }
    items.push({ kind: "delete", key: found });
    rowOfEdit.push(row);
  }
  for (const [at, inserted] of edits.inserts.entries()) {
    const row = rows.length + at;
    for (const required of info.filter((column) => column.required)) {
      const index = columns.findIndex((column) => column.name === required.name);
      const draft = inserted.get(index);
      if (draft === undefined || draft === null) {
        return problem(row, required.name, "required");
      }
    }
    const values = [];
    for (const [index, draft] of [...inserted].sort(([a], [b]) => a - b)) {
      const column = columns[index];
      if (column === undefined) {
        continue;
      }
      const wrong = draftProblem(draft, column.typeName);
      if (wrong !== null) {
        return problem(row, column.name, wrong);
      }
      values.push({ column: column.name, value: draftValue(draft, column.typeName) });
    }
    if (values.length === 0) {
      const first = info.find((column) => !column.generated);
      return problem(row, first?.name ?? "", "required");
    }
    items.push({ kind: "insert", values });
    rowOfEdit.push(row);
  }
  return { kind: "ready", request: { edits: items }, rowOfEdit };
}
