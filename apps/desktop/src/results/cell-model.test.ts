import { describe, expect, it } from "vitest";
import {
  baseType,
  binaryText,
  type CellView,
  cellView,
  columnLayout,
  drawnText,
  geometryText,
  geometryType,
  LINE_BREAK,
  MAX_DRAWN_CHARACTERS,
  typeLabel,
} from "./cell-model";

function view(cell: Parameters<typeof cellView>[0], typeName: string): CellView {
  return cellView(cell, { name: "c", typeName });
}

function shown(cell: Parameters<typeof cellView>[0], typeName: string) {
  const result = view(cell, typeName);
  return result.kind === "null" ? "NULL" : { text: result.text, align: result.align };
}

describe("the cell renderers", () => {
  it("tells NULL apart from an empty string and from the text NULL", () => {
    expect(view(null, "VARCHAR")).toEqual({ kind: "null" });
    expect(view("", "VARCHAR")).toEqual({
      kind: "text",
      text: "",
      accessibleText: "",
      align: "left",
    });
    expect(view("NULL", "VARCHAR")).toEqual({
      kind: "text",
      text: "NULL",
      accessibleText: "NULL",
      align: "left",
    });
    expect(view(null, "INT")).toEqual({ kind: "null" });
    expect(view(null, "BLOB")).toEqual({ kind: "null" });
  });

  it("aligns numbers on the right, also those that travel as text", () => {
    expect(shown(42, "INT")).toEqual({ text: "42", align: "right" });
    expect(shown(-128, "TINYINT")).toEqual({ text: "-128", align: "right" });
    expect(shown(4_000_000_000, "INT UNSIGNED")).toEqual({ text: "4000000000", align: "right" });
    // Integers beyond 2^53 and every DECIMAL come as their text (ADR-0029).
    expect(shown("18000000000000000000", "BIGINT UNSIGNED")).toEqual({
      text: "18000000000000000000",
      align: "right",
    });
    expect(shown("-12345.678901234567890123456789012345", "DECIMAL")).toEqual({
      text: "-12345.678901234567890123456789012345",
      align: "right",
    });
    expect(shown(3.25, "FLOAT")).toEqual({ text: "3.25", align: "right" });
    expect(shown(1e300, "DOUBLE")).toEqual({ text: "1e+300", align: "right" });
    expect(shown(-0, "DOUBLE")).toEqual({ text: "-0", align: "right" });
    // A FLOAT or DOUBLE that is not a finite number comes as text.
    expect(shown("NaN", "DOUBLE")).toEqual({ text: "NaN", align: "right" });
    expect(shown(2026, "YEAR")).toEqual({ text: "2026", align: "right" });
  });

  it("shows text on one line, with its line breaks marked, and cuts long text", () => {
    expect(shown("Oʻzbekiston, Ўзбекистон, 😀", "VARCHAR")).toEqual({
      text: "Oʻzbekiston, Ўзбекистон, 😀",
      align: "left",
    });
    expect(drawnText("one\ntwo\r\nthree\rfour")).toBe(
      `one${LINE_BREAK}two${LINE_BREAK}three${LINE_BREAK}four`,
    );
    const long = "x".repeat(MAX_DRAWN_CHARACTERS + 10);
    const cut = view(long, "LONGTEXT");
    expect(cut).toEqual({
      kind: "text",
      text: `${"x".repeat(MAX_DRAWN_CHARACTERS)}…`,
      accessibleText: `${"x".repeat(MAX_DRAWN_CHARACTERS)}…`,
      align: "left",
    });
    // A screen reader gets the line breaks themselves.
    expect(view("a\nb", "TEXT")).toMatchObject({ text: `a${LINE_BREAK}b`, accessibleText: "a\nb" });
  });

  it("shows dates and times, zero dates and JSON as the server writes them", () => {
    expect(shown("0000-00-00", "DATE")).toEqual({ text: "0000-00-00", align: "left" });
    expect(shown("-838:59:59", "TIME")).toEqual({ text: "-838:59:59", align: "left" });
    expect(shown("2026-12-16 13:45:30.123456", "DATETIME")).toEqual({
      text: "2026-12-16 13:45:30.123456",
      align: "left",
    });
    expect(shown('{"a": [1, 2]}', "JSON")).toEqual({ text: '{"a": [1, 2]}', align: "left" });
    expect(shown("blocked", "ENUM")).toEqual({ text: "blocked", align: "left" });
  });

  it("shows BIT as its digits and SET as its members", () => {
    expect(shown("00000101", "BIT")).toEqual({ text: "00000101", align: "left" });
    expect(shown(["red", "blue"], "SET")).toEqual({ text: "red,blue", align: "left" });
    expect(shown([], "SET")).toEqual({ text: "", align: "left" });
  });

  it("shows binary values in hex, with their length when only a preview came", () => {
    expect(binaryText({ byteLength: 0, preview: "" })).toBe("0x");
    expect(binaryText({ byteLength: 3, preview: "00ff10" })).toBe("0x00ff10");
    expect(binaryText({ byteLength: 1, preview: "ab" })).toBe("0xab");
    const preview = "ab".repeat(64);
    expect(binaryText({ byteLength: 70_000, preview })).toBe(`0x${preview}… (70,000 bytes)`);
    expect(shown({ byteLength: 2, preview: "cafe" }, "VARBINARY")).toEqual({
      text: "0xcafe",
      align: "left",
    });
  });

  it("shows a spatial value's type, SRID and WKB", () => {
    // POINT(1 2), little-endian WKB.
    const point = "0101000000000000000000f03f0000000000000040";
    expect(geometryType(point)).toBe("POINT");
    expect(geometryText({ srid: 0, byteLength: 21, preview: point })).toBe(
      `POINT SRID 0 0x${point}`,
    );
    // A big-endian POLYGON, and a LINESTRING Z (1002).
    expect(geometryType("0000000003")).toBe("POLYGON");
    expect(geometryType("01ea030000")).toBe("LINESTRING");
    expect(geometryType("0107000000")).toBe("GEOMETRYCOLLECTION");
    expect(geometryType("02010000")).toBeNull();
    expect(geometryType("0109000000")).toBeNull();
    expect(shown({ srid: 4326, byteLength: 21, preview: "01ff00000000" }, "GEOMETRY")).toEqual({
      text: "GEOMETRY SRID 4326 0x01ff00000000… (21 bytes)",
      align: "left",
    });
  });

  it("lays out columns by their type and labels TIMESTAMP with the session's time zone", () => {
    expect(baseType("BIGINT UNSIGNED")).toBe("BIGINT");
    expect(baseType("varchar(20)")).toBe("VARCHAR");
    expect(columnLayout("BIGINT UNSIGNED")).toBe("number");
    expect(columnLayout("DECIMAL")).toBe("number");
    expect(columnLayout("BLOB")).toBe("binary");
    expect(columnLayout("GEOMETRY")).toBe("binary");
    expect(columnLayout("BIT")).toBe("binary");
    expect(columnLayout("TIMESTAMP")).toBe("temporal");
    expect(columnLayout("VARCHAR")).toBe("text");
    expect(columnLayout("JSON")).toBe("text");
    expect(columnLayout("UNKNOWN")).toBe("text");
    expect(typeLabel("TIMESTAMP", "+05:00")).toBe("TIMESTAMP · +05:00");
    expect(typeLabel("TIMESTAMP", null)).toBe("TIMESTAMP");
    expect(typeLabel("DATETIME", "+05:00")).toBe("DATETIME");
  });
});
