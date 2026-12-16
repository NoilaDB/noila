// What the data tab asks for (T3.3, ADR-0031): the filter builder's conditions, the user's own SQL condition, the
// sort and the page. The webview checks each value before it asks, so that a mistake is shown at its field in the
// user's language; Rust checks again and builds the SQL through the engine's dialect.

import type {
  BrowseRequest_Deserialize,
  FilterOperatorItem,
  FilterValueItem,
  ResultColumnItem,
} from "../ipc/bindings";
import { DEFAULT_ROW_LIMIT } from "../results/execute";
import { baseType, columnLayout } from "../results/cell-model";

/** The page sizes that the user can choose; the first page holds {@link DEFAULT_ROW_LIMIT} rows (MASTER.md §7.3). */
export const PAGE_SIZES = [100, 500, DEFAULT_ROW_LIMIT, 5_000] as const;

/** One row of the filter builder, as the user edits it. */
export interface FilterDraft {
  /** Tells the rows apart while they are added and removed. */
  id: number;
  column: string;
  operator: FilterOperatorItem;
  value: string;
}

/** A sort by one column. */
export interface Sort {
  column: string;
  descending: boolean;
}

/** What the rows are filtered and sorted by. */
export interface Query {
  filters: FilterDraft[];
  /** Whether a row matches when any filter matches, rather than all. */
  matchAny: boolean;
  /** The user's own SQL condition, or "". */
  condition: string;
  sort: Sort | null;
}

export const EMPTY_QUERY: Query = { filters: [], matchAny: false, condition: "", sort: null };

/** A page of rows: how many, and how many come before it. */
export interface Page {
  size: number;
  offset: number;
}

export const FIRST_PAGE: Page = { size: DEFAULT_ROW_LIMIT, offset: 0 };

const COMPARISONS: readonly FilterOperatorItem[] = [
  "equal",
  "notEqual",
  "less",
  "lessOrEqual",
  "greater",
  "greaterOrEqual",
];
const PATTERNS: readonly FilterOperatorItem[] = [
  "contains",
  "notContains",
  "startsWith",
  "endsWith",
];
const NULLS: readonly FilterOperatorItem[] = ["isNull", "isNotNull"];

/**
 * The operators that make sense for a column of `typeName`: patterns for text, comparisons for numbers, dates and
 * text, equality for bytes, and only NULL checks for geometry.
 */
export function operatorsFor(typeName: string): readonly FilterOperatorItem[] {
  if (baseType(typeName) === "GEOMETRY") {
    return NULLS;
  }
  switch (columnLayout(typeName)) {
    case "number":
    case "temporal":
      return [...COMPARISONS, ...NULLS];
    case "binary":
      return ["equal", "notEqual", ...NULLS];
    case "text":
      return [...COMPARISONS, ...PATTERNS, ...NULLS];
  }
}

/** Whether the operator compares with a value. */
export function needsValue(operator: FilterOperatorItem): boolean {
  return !NULLS.includes(operator);
}

/** A new filter on `column`, with the first operator that suits it. */
export function newFilter(id: number, column: ResultColumnItem): FilterDraft {
  return {
    id,
    column: column.name,
    operator: operatorsFor(column.typeName)[0] ?? "isNull",
    value: "",
  };
}

/** Why a filter's value cannot be used, for its field. */
export type ValueProblem = "missing" | "notANumber" | "notHex";

const DECIMAL = /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/;
const HEX = /^(0[xX])?([0-9a-fA-F]{2})*$/;

/** The literal that a filter's value becomes: a number for a number column, bytes for a binary one, else text. */
function valueOf(filter: FilterDraft, typeName: string): FilterValueItem {
  if (PATTERNS.includes(filter.operator)) {
    return { kind: "text", text: filter.value };
  }
  switch (columnLayout(typeName)) {
    case "number":
      return { kind: "number", text: filter.value.trim() };
    case "binary":
      return { kind: "hex", text: filter.value.trim() };
    default:
      return { kind: "text", text: filter.value };
  }
}

/** What is wrong with the filter's value, or `null`. Text may be empty: it then matches empty values. */
export function valueProblem(filter: FilterDraft, typeName: string): ValueProblem | null {
  if (!needsValue(filter.operator)) {
    return null;
  }
  const value = valueOf(filter, typeName);
  switch (value.kind) {
    case "number":
      return value.text === "" ? "missing" : DECIMAL.test(value.text) ? null : "notANumber";
    case "hex":
      return HEX.test(value.text) ? null : "notHex";
    case "text":
      return null;
  }
}

/** The request of `query`'s rows on `page`, for `columns`, the columns that the table showed. */
export function browseRequest(
  query: Query,
  page: Page,
  columns: readonly ResultColumnItem[],
): BrowseRequest_Deserialize {
  const typeOf = (name: string) => columns.find((column) => column.name === name)?.typeName ?? "";
  const condition = query.condition.trim();
  return {
    filters: query.filters.map((filter) => ({
      column: filter.column,
      operator: filter.operator,
      value: needsValue(filter.operator) ? valueOf(filter, typeOf(filter.column)) : null,
    })),
    matchAny: query.matchAny,
    condition: condition === "" ? null : condition,
    order:
      query.sort === null ? [] : [{ column: query.sort.column, descending: query.sort.descending }],
    pageSize: page.size,
    offset: page.offset,
  };
}

/** The next sort when the user clicks `column`'s header: ascending, then descending, then none. */
export function nextSort(sort: Sort | null, column: string): Sort | null {
  if (sort?.column !== column) {
    return { column, descending: false };
  }
  return sort.descending ? null : { column, descending: true };
}

/** How many filters and conditions apply, for the Filter button. */
export function activeCount(query: Query): number {
  return query.filters.length + (query.condition.trim() === "" ? 0 : 1);
}
