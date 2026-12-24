import { describe, expect, it } from "vitest";
import type { Cell, ResultColumnItem } from "../ipc/bindings";
import { copyCell, copyRequest } from "./copy-model";

const COLUMNS: ResultColumnItem[] = [
  { name: "id", typeName: "INT" },
  { name: "body", typeName: "BLOB" },
  { name: "at", typeName: "TIMESTAMP(6)" },
];
const LONG = { byteLength: 300, preview: "de".repeat(64) };
const ROWS: Cell[][] = [
  [1, { byteLength: 1, preview: "00" }, "2026-12-24 10:00:00.000000"],
  [2, LONG, null],
];
const KEY = [{ column: "id", value: { kind: "number" as const, text: "2" } }];

function source() {
  return {
    getRow: (row: number) => ROWS[row],
    isDefault: () => false,
    keyOf: () => KEY,
    timeZone: "+05:00",
  };
}

describe("the cells to copy", () => {
  it("say what their text means, by the column's type", () => {
    expect(copyCell(null, "INT")).toEqual({ kind: "null" });
    expect(copyCell(-0, "DOUBLE")).toEqual({ kind: "number", value: "-0" });
    expect(copyCell("18446744073709551615", "BIGINT UNSIGNED")).toEqual({
      kind: "exact",
      value: "18446744073709551615",
    });
    expect(copyCell("1.50", "DECIMAL(10,2)")).toEqual({ kind: "exact", value: "1.50" });
    expect(copyCell("1.50", "VARCHAR(9)")).toEqual({ kind: "text", value: "1.50" });
    expect(copyCell("NULL", "TEXT")).toEqual({ kind: "text", value: "NULL" });
    expect(copyCell('{"a": 1}', "JSON")).toEqual({ kind: "json", value: '{"a": 1}' });
    expect(copyCell("0101", "BIT(4)")).toEqual({ kind: "bits", value: "0101" });
    expect(copyCell(["a", "b,c"], "SET")).toEqual({ kind: "members", value: ["a", "b,c"] });
    expect(copyCell(LONG, "BLOB")).toEqual({ kind: "bytes", value: LONG });
    const point = { srid: 4326, ...LONG };
    expect(copyCell(point, "POINT")).toEqual({ kind: "geometry", value: point });
  });

  it("copy staged text of a number column as the number, and other text there as text", () => {
    expect(copyCell("42", "INT")).toEqual({ kind: "number", value: "42" });
    expect(copyCell("007", "INT")).toEqual({ kind: "exact", value: "007" });
    expect(copyCell("12,5", "INT")).toEqual({ kind: "text", value: "12,5" });
    expect(copyCell("2", "BIT(1)")).toEqual({ kind: "text", value: "2" });
  });
});

describe("the request to copy", () => {
  it("has the chosen cells in the grid's order, and a key only where a value is cut", () => {
    expect(copyRequest("csv", { rows: [0, 1], columns: [1, 0] }, COLUMNS, source())).toEqual({
      format: "csv",
      columns: ["body", "id"],
      rows: [
        [
          { kind: "bytes", value: ROWS[0]?.[1] },
          { kind: "number", value: "1" },
        ],
        [
          { kind: "bytes", value: LONG },
          { kind: "number", value: "2" },
        ],
      ],
      keys: [null, KEY],
      timestampZone: null,
    });
    expect(copyRequest("json", { rows: [1], columns: [0] }, COLUMNS, source())?.keys).toEqual([
      null,
    ]);
  });

  it("names the time zone of a TIMESTAMP, and a new row's defaults", () => {
    const request = copyRequest("sqlInsert", { rows: [0], columns: [0, 2] }, COLUMNS, {
      ...source(),
      isDefault: (_, column) => column === 0,
    });
    expect(request?.timestampZone).toBe("+05:00");
    expect(request?.rows[0]?.[0]).toEqual({ kind: "default" });
  });

  it("is none without a cell", () => {
    expect(copyRequest("tsv", { rows: [], columns: [0] }, COLUMNS, source())).toBeNull();
    expect(copyRequest("tsv", { rows: [9], columns: [0] }, COLUMNS, source())).toBeNull();
    expect(copyRequest("tsv", { rows: [0], columns: [] }, COLUMNS, source())).toBeNull();
  });
});
