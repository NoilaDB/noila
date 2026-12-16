import { describe, expect, it } from "vitest";
import type { Cell, EditColumn, ResultColumnItem } from "../ipc/bindings";
import { editText } from "../results/cell-model";
import {
  addRow,
  columnEditable,
  draftValue,
  editCount,
  editRequest,
  markOf,
  NO_EDITS,
  readValue,
  rowFindable,
  setCell,
  shownRow,
  toggleDeleted,
} from "./edit-model";

const COLUMNS: ResultColumnItem[] = [
  { name: "id", typeName: "BIGINT UNSIGNED" },
  { name: "label", typeName: "VARCHAR(40)" },
  { name: "price", typeName: "DECIMAL(10,2)" },
  { name: "note", typeName: "TEXT" },
];
const INFO: EditColumn[] = [
  { name: "id", nullable: false, generated: false, required: false },
  { name: "label", nullable: false, generated: false, required: true },
  { name: "price", nullable: true, generated: false, required: false },
  { name: "note", nullable: true, generated: false, required: false },
];
const ROWS: Cell[][] = [
  ["18446744073709551615", "first", "1.50", null],
  [2, "second", null, "a\nb"],
  [3, "third", "0.00", "x"],
];
const KEY = ["id"];

describe("the staged edits", () => {
  it("give each kind of cell the text that its editor starts with", () => {
    expect(editText(null)).toBe("");
    expect(editText(12.5)).toBe("12.5");
    expect(editText(-0)).toBe("-0");
    expect(editText("a\nb")).toBe("a\nb");
    expect(editText(["red", "blue"])).toBe("red,blue");
    expect(editText({ byteLength: 2, preview: "dead" })).toBeNull();
    expect(editText({ srid: 0, byteLength: 21, preview: "01" })).toBeNull();
  });

  it("edit only columns that are not generated and not bytes, BIT or geometry", () => {
    const column = (typeName: string): ResultColumnItem => ({ name: "c", typeName });
    const info: EditColumn = { name: "c", nullable: true, generated: false, required: false };
    expect(columnEditable(column("VARCHAR(10)"), info)).toBe(true);
    expect(columnEditable(column("INT"), info)).toBe(true);
    expect(columnEditable(column("DATETIME"), info)).toBe(true);
    for (const typeName of ["BINARY(4)", "VARBINARY(9)", "BLOB", "BIT(3)", "GEOMETRY", "VECTOR"]) {
      expect(columnEditable(column(typeName), info)).toBe(false);
    }
    expect(columnEditable(column("INT"), { ...info, generated: true })).toBe(false);
    expect(columnEditable(column("INT"), undefined)).toBe(false);
  });

  it("send numbers as number literals and everything else as text", () => {
    expect(draftValue(" 12.5 ", "DECIMAL(4,1)")).toEqual({ kind: "number", text: "12.5" });
    expect(draftValue(" 12.5 ", "VARCHAR(9)")).toEqual({ kind: "text", text: " 12.5 " });
    expect(draftValue(null, "INT")).toEqual({ kind: "null" });
    expect(readValue(-0, "DOUBLE")).toEqual({ kind: "number", text: "-0" });
    expect(readValue("18446744073709551615", "BIGINT UNSIGNED")).toEqual({
      kind: "number",
      text: "18446744073709551615",
    });
    expect(readValue(["a", "b"], "SET('a','b')")).toEqual({ kind: "text", text: "a,b" });
    expect(readValue({ byteLength: 2, preview: "dead" }, "BINARY(2)")).toEqual({
      kind: "hex",
      text: "dead",
    });
    // A preview that is not the whole value, geometry, and BIT cannot find a row.
    expect(readValue({ byteLength: 300, preview: "de" }, "BLOB")).toBeNull();
    expect(readValue({ srid: 0, byteLength: 1, preview: "01" }, "POINT")).toBeNull();
    expect(readValue("101", "BIT(3)")).toBeNull();
  });

  it("keep a change only while it differs from the value as read", () => {
    let edits = setCell(NO_EDITS, ROWS, 1, 1, "changed");
    expect(markOf(edits, ROWS.length, 1, 1)).toBe("changed");
    expect(markOf(edits, ROWS.length, 1, 0)).toBeNull();
    expect(shownRow(edits, ROWS, 4, 1)).toEqual([2, "changed", null, "a\nb"]);
    expect(editCount(edits)).toBe(1);
    edits = setCell(edits, ROWS, 1, 1, "second");
    expect(edits.updates.size).toBe(0);
    // NULL is not the empty text, and the number 2 is the text "2".
    expect(setCell(NO_EDITS, ROWS, 1, 2, "").updates.size).toBe(1);
    expect(setCell(NO_EDITS, ROWS, 1, 2, null).updates.size).toBe(0);
    expect(setCell(NO_EDITS, ROWS, 1, 0, "2").updates.size).toBe(0);
  });

  it("delete rows, drop their changes, restore them, and remove new rows", () => {
    let edits = setCell(NO_EDITS, ROWS, 0, 3, "n");
    edits = addRow(addRow(edits));
    edits = setCell(edits, ROWS, 4, 1, "new");
    expect(markOf(edits, ROWS.length, 3, 1)).toBe("default");
    expect(markOf(edits, ROWS.length, 4, 1)).toBe("inserted");
    expect(shownRow(edits, ROWS, 4, 4)).toEqual([null, "new", null, null]);

    edits = toggleDeleted(edits, ROWS.length, [0, 3]);
    expect([...edits.deletes]).toEqual([0]);
    expect(edits.updates.size).toBe(0);
    expect(edits.inserts).toHaveLength(1);
    expect(markOf(edits, ROWS.length, 0, 2)).toBe("deleted");
    // A deleted row takes no changes.
    expect(setCell(edits, ROWS, 0, 1, "x")).toBe(edits);
    expect(editCount(edits)).toBe(2);

    edits = toggleDeleted(edits, ROWS.length, [0]);
    expect(edits.deletes.size).toBe(0);
  });

  it("build the request: updates with the values as read, deletes by key, and new rows' entered values", () => {
    let edits = setCell(NO_EDITS, ROWS, 2, 3, null);
    edits = setCell(edits, ROWS, 2, 2, " 9.99 ");
    edits = setCell(edits, ROWS, 0, 1, "renamed");
    edits = toggleDeleted(edits, ROWS.length, [1]);
    edits = setCell(addRow(edits), ROWS, 3, 1, "added");
    const prepared = editRequest(edits, ROWS, COLUMNS, KEY, INFO);
    expect(prepared).toEqual({
      kind: "ready",
      rowOfEdit: [0, 2, 1, 3],
      request: {
        edits: [
          {
            kind: "update",
            key: [{ column: "id", value: { kind: "number", text: "18446744073709551615" } }],
            changes: [
              {
                column: "label",
                original: { kind: "text", text: "first" },
                value: { kind: "text", text: "renamed" },
              },
            ],
          },
          {
            kind: "update",
            key: [{ column: "id", value: { kind: "number", text: "3" } }],
            changes: [
              {
                column: "price",
                original: { kind: "number", text: "0.00" },
                value: { kind: "number", text: "9.99" },
              },
              { column: "note", original: { kind: "text", text: "x" }, value: { kind: "null" } },
            ],
          },
          { kind: "delete", key: [{ column: "id", value: { kind: "number", text: "2" } }] },
          {
            kind: "insert",
            values: [{ column: "label", value: { kind: "text", text: "added" } }],
          },
        ],
      },
    });
  });

  it("point at the first value that cannot be sent", () => {
    expect(editRequest(setCell(NO_EDITS, ROWS, 1, 2, "12,5"), ROWS, COLUMNS, KEY, INFO)).toEqual({
      kind: "problem",
      problem: { row: 1, column: "price", problem: "notANumber" },
    });
    expect(editRequest(addRow(NO_EDITS), ROWS, COLUMNS, KEY, INFO)).toEqual({
      kind: "problem",
      problem: { row: 3, column: "label", problem: "required" },
    });
    // A new row that sets nothing is refused even when no column needs a value.
    const optional = INFO.map((column) => ({ ...column, required: false }));
    expect(editRequest(addRow(NO_EDITS), ROWS, COLUMNS, KEY, optional)).toEqual({
      kind: "problem",
      problem: { row: 3, column: "id", problem: "required" },
    });
    const bytes: ResultColumnItem[] = [
      { name: "id", typeName: "BINARY(200)" },
      { name: "label", typeName: "TEXT" },
    ];
    const long: Cell[][] = [[{ byteLength: 200, preview: "ab" }, "x"]];
    expect(rowFindable(long, bytes, KEY, 0)).toBe(false);
    expect(editRequest(setCell(NO_EDITS, long, 0, 1, "y"), long, bytes, KEY, INFO)).toEqual({
      kind: "problem",
      problem: { row: 0, column: "id", problem: "notFindable" },
    });
    expect(editRequest(toggleDeleted(NO_EDITS, 1, [0]), long, bytes, KEY, INFO)).toMatchObject({
      kind: "problem",
      problem: { problem: "notFindable" },
    });
  });
});
