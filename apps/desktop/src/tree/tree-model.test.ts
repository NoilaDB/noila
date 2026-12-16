import { describe, expect, it } from "vitest";
import { LOCAL, ORDERS, STAGING, savedConnection } from "../connections/test-data";
import { matches, positions, type Row, visibleRows } from "./tree-model";
import {
  belongsTo,
  connectionKey,
  databaseKey,
  folderKey,
  INITIAL_TREE_STATE,
  objectKey,
  statusKey,
  type TreeState,
} from "./tree-store";

const OTHER = savedConnection("9", "Other");
const OPEN = {
  kind: "open",
  server: { server: "MariaDB", version: "11.8.10", sessionTimeZone: "SYSTEM" },
} as const;

/** LOCAL open with two databases, `shop` expanded with its tables loaded and expanded, `crm` not expanded. */
function openTree(overrides: Partial<TreeState> = {}): TreeState {
  return {
    ...INITIAL_TREE_STATE,
    connections: { [LOCAL.id]: OPEN },
    databases: {
      [LOCAL.id]: {
        kind: "ready",
        value: [
          { name: "mysql", system: true },
          { name: "crm", system: false },
          { name: "shop", system: false },
        ],
      },
    },
    objects: {
      [folderKey(LOCAL.id, "shop", "table")]: { kind: "ready", value: ["customers", "orders"] },
      [folderKey(LOCAL.id, "crm", "view")]: { kind: "ready", value: ["customer_view"] },
    },
    expanded: [
      connectionKey(LOCAL.id),
      databaseKey(LOCAL.id, "shop"),
      folderKey(LOCAL.id, "shop", "table"),
    ],
    ...overrides,
  };
}

function describeRows(rows: Row[]): string[] {
  return rows.map((row) => {
    const pad = " ".repeat((row.level - 1) * 2);
    switch (row.kind) {
      case "group":
        return `${pad}group ${row.group.name}`;
      case "connection":
        return `${pad}connection ${row.connection.settings.name}`;
      case "database":
        return `${pad}database ${row.database.name}${row.expanded ? " (open)" : ""}`;
      case "folder":
        return `${pad}folder ${row.objectKind}${row.count === null ? "" : ` ${String(row.count)}`}`;
      case "object":
        return `${pad}${row.objectKind} ${row.name}`;
      case "status":
        return `${pad}status ${row.status}`;
    }
  });
}

function rowsOf(tree: TreeState, connections = [LOCAL]): string[] {
  return describeRows(visibleRows({ groups: [], connections, collapsedGroups: [], tree }));
}

describe("the rows of the object tree", () => {
  it("lists the user's databases before the server's own, with six folders under an expanded one", () => {
    expect(rowsOf(openTree())).toEqual([
      "connection Local",
      "  database crm",
      "  database shop (open)",
      "    folder table 2",
      "      table customers",
      "      table orders",
      "    folder view",
      "    folder procedure",
      "    folder function",
      "    folder trigger",
      "    folder event",
      "  database mysql",
    ]);
  });

  it("shows what a node is waiting for, or why it failed, as a status row", () => {
    const failure = { code: "DB_UNREACHABLE", message: "refused" };
    expect(rowsOf(openTree({ connections: { [LOCAL.id]: { kind: "opening" } } }))).toEqual([
      "connection Local",
      "  status connecting",
    ]);
    expect(rowsOf(openTree({ connections: { [LOCAL.id]: { kind: "failed", failure } } }))).toEqual([
      "connection Local",
      "  status failed",
    ]);
    expect(rowsOf(openTree({ databases: { [LOCAL.id]: { kind: "loading" } } }))).toEqual([
      "connection Local",
      "  status loading",
    ]);
    expect(rowsOf(openTree({ databases: { [LOCAL.id]: { kind: "ready", value: [] } } }))).toEqual([
      "connection Local",
      "  status empty",
    ]);
    const tree = openTree({
      objects: { [folderKey(LOCAL.id, "shop", "table")]: { kind: "failed", failure } },
    });
    const rows = visibleRows({ groups: [], connections: [LOCAL], collapsedGroups: [], tree });
    const status = rows.find((row) => row.kind === "status");
    expect(status).toMatchObject({
      key: statusKey(folderKey(LOCAL.id, "shop", "table")),
      parent: folderKey(LOCAL.id, "shop", "table"),
      level: 4,
      status: "failed",
      failure,
    });
  });

  it("filters loaded objects, keeps a matching database whole, and expands nothing", () => {
    // `crm` is collapsed: its loaded view matches, so it stays, still collapsed.
    expect(rowsOf(openTree({ filter: " CUSTOMER " }))).toEqual([
      "connection Local",
      "  database crm",
      "  database shop (open)",
      "    folder table 1",
      "      table customers",
    ]);
    expect(rowsOf(openTree({ filter: "shop" }))).toEqual([
      "connection Local",
      "  database shop (open)",
      "    folder table 2",
      "      table customers",
      "      table orders",
      "    folder view",
      "    folder procedure",
      "    folder function",
      "    folder trigger",
      "    folder event",
    ]);
    expect(rowsOf(openTree({ filter: "nothing" }))).toEqual([
      "connection Local",
      "  status noMatches",
    ]);
    // Other connections stay, closed.
    expect(rowsOf(openTree({ filter: "nothing" }), [LOCAL, OTHER])).toEqual([
      "connection Local",
      "  status noMatches",
      "connection Other",
    ]);
  });

  it("puts groups first, each with its connections, and numbers rows among their siblings", () => {
    const rows = visibleRows({
      groups: [STAGING],
      connections: [ORDERS, LOCAL],
      collapsedGroups: [],
      tree: INITIAL_TREE_STATE,
    });
    expect(describeRows(rows)).toEqual([
      "group Staging",
      "  connection Orders",
      "connection Local",
    ]);
    const places = positions(rows);
    expect(places.get(rows[0]?.key ?? "")).toEqual({ position: 1, size: 2 });
    expect(places.get(rows[1]?.key ?? "")).toEqual({ position: 1, size: 1 });
    expect(places.get(rows[2]?.key ?? "")).toEqual({ position: 2, size: 2 });

    const collapsed = visibleRows({
      groups: [STAGING],
      connections: [ORDERS, LOCAL],
      collapsedGroups: [STAGING.id],
      tree: INITIAL_TREE_STATE,
    });
    expect(describeRows(collapsed)).toEqual(["group Staging", "connection Local"]);
  });

  it("matches names without regard to case, and every name for an empty filter", () => {
    expect(matches("Customers", "tom")).toBe(true);
    expect(matches("Oʻquvchi", "OʻQUV")).toBe(true);
    expect(matches("orders", "  ")).toBe(true);
    expect(matches("orders", "x")).toBe(false);
  });

  it("keys names that hold any character, and knows which connection a key belongs to", () => {
    const tricky = 'a"b\\c,["d"]';
    const key = objectKey(LOCAL.id, tricky, "table", tricky);
    expect(JSON.parse(key)).toEqual(["object", LOCAL.id, tricky, "table", tricky]);
    expect(belongsTo(key, LOCAL.id)).toBe(true);
    expect(belongsTo(key, ORDERS.id)).toBe(false);
    expect(belongsTo(statusKey(key), LOCAL.id)).toBe(true);
    expect(belongsTo(connectionKey(LOCAL.id), LOCAL.id)).toBe(true);
  });
});
