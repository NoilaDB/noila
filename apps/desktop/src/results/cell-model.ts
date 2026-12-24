// How the data grid shows each value (MASTER.md §7.5, T3.2, ADR-0030): the text of a cell, its alignment and font,
// and what a screen reader hears. The values come as the transport rules make them (src-tauri/src/execute/cells.rs,
// ADR-0029); the column's type says what a string or a number means. This module knows nothing of the grid library,
// so that the rules are tested on their own (`cell-model.test.ts`).

import type { BinaryCell, Cell, GeometryCell, ResultColumnItem } from "../ipc/bindings";

/** The longest text that a cell draws. Longer values are cut, with "…"; the cell viewer shows them whole (T3.6). */
export const MAX_DRAWN_CHARACTERS = 500;

/** What a line break in text is drawn as, so that text with several lines can be told from text with spaces. */
export const LINE_BREAK = "↵";

/** How a column's values are laid out. */
export type ColumnLayout = "number" | "binary" | "temporal" | "text";

/** What a cell shows. */
export type CellView =
  /** SQL NULL, drawn apart from an empty string and from the text "NULL". */
  | { kind: "null" }
  | {
      kind: "text";
      /** What the cell draws. */
      text: string;
      /** What a screen reader hears: the value with its line breaks, cut as the drawn text is. */
      accessibleText: string;
      align: "left" | "right";
    };

const NUMBER_TYPES = new Set([
  "TINYINT",
  "SMALLINT",
  "MEDIUMINT",
  "INT",
  "BIGINT",
  "DECIMAL",
  "FLOAT",
  "DOUBLE",
  "YEAR",
]);
const BINARY_TYPES = new Set(["BINARY", "VARBINARY", "BLOB", "GEOMETRY", "BIT", "VECTOR"]);
const TEMPORAL_TYPES = new Set(["DATE", "TIME", "DATETIME", "TIMESTAMP"]);

/** The type's name without `UNSIGNED` and without a length, such as `BIGINT` for `BIGINT UNSIGNED`. */
export function baseType(typeName: string): string {
  return (typeName.trim().split(/[\s(]/)[0] ?? "").toUpperCase();
}

/** How the values of a column of type `typeName` are laid out. Binary columns are drawn in a monospaced font. */
export function columnLayout(typeName: string): ColumnLayout {
  const base = baseType(typeName);
  if (NUMBER_TYPES.has(base)) {
    return "number";
  }
  if (BINARY_TYPES.has(base)) {
    return "binary";
  }
  if (TEMPORAL_TYPES.has(base)) {
    return "temporal";
  }
  return "text";
}

/** The text that the grid shows for a column's type: TIMESTAMP is labeled with the session's time zone (§7.5). */
export function typeLabel(typeName: string, sessionTimeZone: string | null): string {
  if (baseType(typeName) === "TIMESTAMP" && sessionTimeZone !== null) {
    return `${typeName} · ${sessionTimeZone}`;
  }
  return typeName;
}

/** `text` cut to {@link MAX_DRAWN_CHARACTERS}, with "…" if it was longer. */
function cut(text: string): string {
  return text.length > MAX_DRAWN_CHARACTERS ? `${text.slice(0, MAX_DRAWN_CHARACTERS)}…` : text;
}

/** Text on one line, with each line break drawn as {@link LINE_BREAK}, and cut to {@link MAX_DRAWN_CHARACTERS}. */
export function drawnText(text: string): string {
  return cut(text.replace(/\r\n|\r|\n/g, LINE_BREAK));
}

/** Whether the webview holds only the first bytes of `cell`; Rust reads the whole value on demand (ADR-0034). */
export function isCut(cell: Cell | undefined): cell is BinaryCell | GeometryCell {
  return (
    typeof cell === "object" &&
    cell !== null &&
    !Array.isArray(cell) &&
    cell.preview.length !== cell.byteLength * 2
  );
}

/** The bytes of `cell` in hex, or `null` if the webview holds only the first of them. */
export function wholePreview(cell: BinaryCell | GeometryCell): string | null {
  return cell.preview.length === cell.byteLength * 2 ? cell.preview : null;
}

function bytes(count: number): string {
  return count === 1 ? "1 byte" : `${count.toLocaleString("en-US")} bytes`;
}

/** A binary value as `0x` and its hex digits; a cut preview ends with "…" and the value's length. */
export function binaryText(value: BinaryCell): string {
  const whole = value.preview.length === value.byteLength * 2;
  return whole ? `0x${value.preview}` : `0x${value.preview}… (${bytes(value.byteLength)})`;
}

const GEOMETRY_TYPES: Record<number, string> = {
  1: "POINT",
  2: "LINESTRING",
  3: "POLYGON",
  4: "MULTIPOINT",
  5: "MULTILINESTRING",
  6: "MULTIPOLYGON",
  7: "GEOMETRYCOLLECTION",
};

/** The geometry's type, read from the start of its WKB: a byte order byte, then the type as a 32-bit integer. */
export function geometryType(preview: string): string | null {
  if (preview.length < 10) {
    return null;
  }
  const order = preview.slice(0, 2);
  const word = preview.slice(2, 10);
  const pairs = word.match(/../g) ?? [];
  const littleEndian = order === "01";
  if (!littleEndian && order !== "00") {
    return null;
  }
  const hex = (littleEndian ? [...pairs].reverse() : pairs).join("");
  // Types with Z, M or both add 1000, 2000 or 3000 in ISO WKB.
  const code = Number.parseInt(hex, 16) % 1000;
  return GEOMETRY_TYPES[code] ?? null;
}

/** A spatial value as its type, its SRID and its WKB in hex. */
export function geometryText(value: GeometryCell): string {
  const type = geometryType(value.preview) ?? "GEOMETRY";
  const wkb = binaryText({ byteLength: value.byteLength, preview: value.preview });
  return `${type} SRID ${String(value.srid)} ${wkb}`;
}

/** A number as JavaScript writes it, keeping the sign of a negative zero. */
function numberText(value: number): string {
  return Object.is(value, -0) ? "-0" : String(value);
}

function text(value: string, align: "left" | "right"): CellView {
  return { kind: "text", text: drawnText(value), accessibleText: cut(value), align };
}

/** What the grid shows for `cell` in a column of type `column.typeName`. */
export function cellView(cell: Cell, column: ResultColumnItem): CellView {
  const align = columnLayout(column.typeName) === "number" ? "right" : "left";
  if (cell === null) {
    return { kind: "null" };
  }
  if (typeof cell === "number") {
    return text(numberText(cell), "right");
  }
  if (typeof cell === "string") {
    // DECIMAL values and integers beyond 2^53 are strings, aligned as numbers.
    return text(cell, align);
  }
  if (Array.isArray(cell)) {
    // A SET's members, written as the server writes them.
    return text(cell.join(","), "left");
  }
  if ("srid" in cell) {
    return text(geometryText(cell), "left");
  }
  return text(binaryText(cell), "left");
}

/** The text that the cell editor starts with, or `null` if the value cannot be edited as text, as bytes. */
export function editText(cell: Cell): string | null {
  if (cell === null) {
    return "";
  }
  if (typeof cell === "number") {
    return Object.is(cell, -0) ? "-0" : String(cell);
  }
  if (typeof cell === "string") {
    return cell;
  }
  if (Array.isArray(cell)) {
    return cell.join(",");
  }
  return null;
}
