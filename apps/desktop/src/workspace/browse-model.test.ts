import { describe, expect, it } from "vitest";
import {
  activeCount,
  browseRequest,
  EMPTY_QUERY,
  type FilterDraft,
  FIRST_PAGE,
  needsValue,
  newFilter,
  nextSort,
  operatorsFor,
  valueProblem,
} from "./browse-model";

const COLUMNS = [
  { name: "id", typeName: "BIGINT UNSIGNED" },
  { name: "label", typeName: "VARCHAR" },
  { name: "payload", typeName: "VARBINARY" },
  { name: "created", typeName: "DATETIME" },
  { name: "place", typeName: "GEOMETRY" },
];

function draft(column: string, operator: FilterDraft["operator"], value: string): FilterDraft {
  return { id: 1, column, operator, value };
}

describe("the data tab's query", () => {
  it("offers the operators that suit each kind of column", () => {
    expect(operatorsFor("VARCHAR")).toEqual([
      "equal",
      "notEqual",
      "less",
      "lessOrEqual",
      "greater",
      "greaterOrEqual",
      "contains",
      "notContains",
      "startsWith",
      "endsWith",
      "isNull",
      "isNotNull",
    ]);
    expect(operatorsFor("DECIMAL")).not.toContain("contains");
    expect(operatorsFor("DATETIME")).toContain("lessOrEqual");
    expect(operatorsFor("VARBINARY")).toEqual(["equal", "notEqual", "isNull", "isNotNull"]);
    expect(operatorsFor("GEOMETRY")).toEqual(["isNull", "isNotNull"]);
    expect(newFilter(4, { name: "place", typeName: "GEOMETRY" })).toEqual({
      id: 4,
      column: "place",
      operator: "isNull",
      value: "",
    });
    expect(needsValue("isNotNull")).toBe(false);
    expect(needsValue("startsWith")).toBe(true);
  });

  it("finds a value that is not what its column needs before anything is asked", () => {
    expect(valueProblem(draft("id", "equal", ""), "BIGINT UNSIGNED")).toBe("missing");
    expect(valueProblem(draft("id", "equal", "1 OR 1=1"), "BIGINT UNSIGNED")).toBe("notANumber");
    expect(valueProblem(draft("id", "equal", "0x10"), "BIGINT UNSIGNED")).toBe("notANumber");
    for (const number of ["18446744073709551615", " -12.5 ", "1e6", ".5", "1.", "+3E-2"]) {
      expect(valueProblem(draft("id", "equal", number), "BIGINT UNSIGNED"), number).toBeNull();
    }
    // A pattern on a number column is text.
    expect(valueProblem(draft("id", "contains", "1 OR"), "BIGINT UNSIGNED")).toBeNull();
    expect(valueProblem(draft("payload", "equal", "0xDEADbeef"), "VARBINARY")).toBeNull();
    expect(valueProblem(draft("payload", "equal", ""), "VARBINARY")).toBeNull();
    expect(valueProblem(draft("payload", "equal", "abc"), "VARBINARY")).toBe("notHex");
    expect(valueProblem(draft("payload", "equal", "zz"), "VARBINARY")).toBe("notHex");
    // Empty text is a value: it matches empty strings.
    expect(valueProblem(draft("label", "equal", ""), "VARCHAR")).toBeNull();
    expect(valueProblem(draft("label", "isNull", ""), "VARCHAR")).toBeNull();
  });

  it("asks Rust with the literal kind that each column needs", () => {
    const request = browseRequest(
      {
        filters: [
          draft("id", "greaterOrEqual", " 9007199254740993 "),
          draft("id", "contains", "12"),
          draft("label", "startsWith", " O'z "),
          draft("payload", "equal", " 0x00FF "),
          draft("created", "less", "2026-12-16"),
          draft("place", "isNotNull", "ignored"),
        ],
        matchAny: true,
        condition: "  label <> ''  ",
        sort: { column: "created", descending: true },
      },
      { size: 500, offset: 1_500 },
      COLUMNS,
    );
    expect(request).toEqual({
      filters: [
        {
          column: "id",
          operator: "greaterOrEqual",
          value: { kind: "number", text: "9007199254740993" },
        },
        { column: "id", operator: "contains", value: { kind: "text", text: "12" } },
        // Text is sent as typed, with its blanks.
        { column: "label", operator: "startsWith", value: { kind: "text", text: " O'z " } },
        { column: "payload", operator: "equal", value: { kind: "hex", text: "0x00FF" } },
        { column: "created", operator: "less", value: { kind: "text", text: "2026-12-16" } },
        { column: "place", operator: "isNotNull", value: null },
      ],
      matchAny: true,
      condition: "label <> ''",
      order: [{ column: "created", descending: true }],
      pageSize: 500,
      offset: 1_500,
    });
    expect(browseRequest({ ...EMPTY_QUERY, condition: "   " }, FIRST_PAGE, COLUMNS)).toEqual({
      filters: [],
      matchAny: false,
      condition: null,
      order: [],
      pageSize: 1_000,
      offset: 0,
    });
  });

  it("sorts ascending, then descending, then not, and counts what filters", () => {
    expect(nextSort(null, "id")).toEqual({ column: "id", descending: false });
    expect(nextSort({ column: "id", descending: false }, "id")).toEqual({
      column: "id",
      descending: true,
    });
    expect(nextSort({ column: "id", descending: true }, "id")).toBeNull();
    expect(nextSort({ column: "id", descending: true }, "label")).toEqual({
      column: "label",
      descending: false,
    });
    expect(activeCount(EMPTY_QUERY)).toBe(0);
    expect(
      activeCount({ ...EMPTY_QUERY, filters: [draft("id", "isNull", "")], condition: " a " }),
    ).toBe(2);
    expect(activeCount({ ...EMPTY_QUERY, condition: "  " })).toBe(0);
  });
});
