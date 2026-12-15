// The rows that the object tree shows, in order, computed from the saved connections and the tree's state
// (ADR-0025). The tree is flat in the DOM: each row is a treeitem with its level, so that a row's name is its own
// text and the rows can be windowed later.

import type { ConnectionGroup, SavedConnection } from "../connections/connection-store";
import type { Failure } from "../ipc/failure";
import {
  type ConnectionState,
  connectionKey,
  type DatabaseItem,
  databaseKey,
  folderKey,
  groupKey,
  isExpanded,
  OBJECT_KINDS,
  type ObjectKindName,
  objectKey,
  statusKey,
  type TreeState,
} from "./tree-store";

interface RowBase {
  key: string;
  /** 1 for the top level. */
  level: number;
  /** The key of the row this one is under, or `null` at the top level. */
  parent: string | null;
}

export type Row = RowBase &
  (
    | { kind: "group"; group: ConnectionGroup; expanded: boolean }
    | {
        kind: "connection";
        connection: SavedConnection;
        state: ConnectionState | undefined;
        expanded: boolean;
      }
    | { kind: "database"; connectionId: string; database: DatabaseItem; expanded: boolean }
    | {
        kind: "folder";
        connectionId: string;
        database: string;
        objectKind: ObjectKindName;
        expanded: boolean;
        /** The number of objects shown, once they are loaded. */
        count: number | null;
      }
    | {
        kind: "object";
        connectionId: string;
        database: string;
        objectKind: ObjectKindName;
        name: string;
      }
    | {
        kind: "status";
        status: "connecting" | "loading" | "empty" | "noMatches" | "failed" | "lost";
        failure: Failure | null;
      }
  );

export type RowOf<K extends Row["kind"]> = Extract<Row, { kind: K }>;

/** Whether `name` contains the filter, ignoring case. An empty filter matches every name. */
export function matches(name: string, filter: string): boolean {
  const needle = filter.trim().toLocaleLowerCase();
  return needle === "" || name.toLocaleLowerCase().includes(needle);
}

interface Input {
  groups: ConnectionGroup[];
  connections: SavedConnection[];
  collapsedGroups: string[];
  tree: TreeState;
}

/** The loaded object names of a folder that match the filter, or `null` if the folder has nothing loaded. */
function loadedMatches(tree: TreeState, key: string, filter: string): string[] | null {
  const load = tree.objects[key];
  return load?.kind === "ready" ? load.value.filter((name) => matches(name, filter)) : null;
}

/**
 * The rows, in order. The filter keeps every group and connection; it keeps a database whose name matches, with all
 * of its content, and a database with loaded objects that match, with only those objects and their folders. It
 * expands and loads nothing.
 */
export function visibleRows({ groups, connections, collapsedGroups, tree }: Input): Row[] {
  const rows: Row[] = [];
  const filter = tree.filter;
  const filtering = filter.trim() !== "";

  const status = (
    parent: string,
    level: number,
    kind: RowOf<"status">["status"],
    failure: Failure | null = null,
  ) => {
    rows.push({ kind: "status", key: statusKey(parent), level, parent, status: kind, failure });
  };

  const pushObjects = (
    connectionId: string,
    database: string,
    objectKind: ObjectKindName,
    parent: string,
    level: number,
    names: string[],
  ) => {
    for (const name of names) {
      rows.push({
        kind: "object",
        key: objectKey(connectionId, database, objectKind, name),
        level,
        parent,
        connectionId,
        database,
        objectKind,
        name,
      });
    }
  };

  const pushDatabase = (
    connectionId: string,
    database: DatabaseItem,
    parent: string,
    level: number,
  ) => {
    const key = databaseKey(connectionId, database.name);
    const whole = !filtering || matches(database.name, filter);
    const folders = OBJECT_KINDS.map((objectKind) => {
      const folder = folderKey(connectionId, database.name, objectKind);
      return { objectKind, folder, shown: loadedMatches(tree, folder, filter) };
    });
    if (!whole && folders.every(({ shown }) => shown === null || shown.length === 0)) {
      return;
    }
    const expanded = isExpanded(tree, key);
    rows.push({ kind: "database", key, level, parent, connectionId, database, expanded });
    if (!expanded) {
      return;
    }
    for (const { objectKind, folder, shown } of folders) {
      if (!whole && (shown === null || shown.length === 0)) {
        continue;
      }
      const load = tree.objects[folder];
      const names = load?.kind === "ready" ? (whole ? load.value : (shown ?? [])) : null;
      const folderExpanded = isExpanded(tree, folder);
      rows.push({
        kind: "folder",
        key: folder,
        level: level + 1,
        parent: key,
        connectionId,
        database: database.name,
        objectKind,
        expanded: folderExpanded,
        count: names === null ? null : names.length,
      });
      if (!folderExpanded) {
        continue;
      }
      if (load === undefined || load.kind === "loading") {
        status(folder, level + 2, "loading");
      } else if (load.kind === "failed") {
        status(folder, level + 2, "failed", load.failure);
      } else if (names !== null && names.length === 0) {
        status(folder, level + 2, "empty");
      } else if (names !== null) {
        pushObjects(connectionId, database.name, objectKind, folder, level + 2, names);
      }
    }
  };

  const pushConnection = (connection: SavedConnection, parent: string | null, level: number) => {
    const key = connectionKey(connection.id);
    const state = tree.connections[connection.id];
    const expanded = isExpanded(tree, key);
    rows.push({ kind: "connection", key, level, parent, connection, state, expanded });
    if (!expanded) {
      return;
    }
    if (state === undefined || state.kind === "opening") {
      status(key, level + 1, "connecting");
      return;
    }
    if (state.kind === "failed" || state.kind === "lost") {
      status(key, level + 1, state.kind, state.failure);
      return;
    }
    const load = tree.databases[connection.id];
    if (load === undefined || load.kind === "loading") {
      status(key, level + 1, "loading");
      return;
    }
    if (load.kind === "failed") {
      status(key, level + 1, "failed", load.failure);
      return;
    }
    const before = rows.length;
    // The user's databases first, then the server's own.
    const ordered = [
      ...load.value.filter((database) => !database.system),
      ...load.value.filter((database) => database.system),
    ];
    for (const database of ordered) {
      pushDatabase(connection.id, database, key, level + 1);
    }
    if (rows.length === before) {
      status(key, level + 1, filtering && load.value.length > 0 ? "noMatches" : "empty");
    }
  };

  for (const group of groups) {
    const key = groupKey(group.id);
    const expanded = !collapsedGroups.includes(group.id);
    rows.push({ kind: "group", key, level: 1, parent: null, group, expanded });
    if (expanded) {
      for (const connection of connections) {
        if (connection.settings.groupId === group.id) {
          pushConnection(connection, key, 2);
        }
      }
    }
  }
  for (const connection of connections) {
    if (connection.settings.groupId === null) {
      pushConnection(connection, null, 1);
    }
  }
  return rows;
}

/** Whether a row has children that it can show or hide. */
export function isExpandable(
  row: Row,
): row is RowOf<"group" | "connection" | "database" | "folder"> {
  return (
    row.kind === "group" ||
    row.kind === "connection" ||
    row.kind === "database" ||
    row.kind === "folder"
  );
}

/** The position of each row among the rows with the same parent, and their number (aria-posinset, aria-setsize). */
export function positions(rows: Row[]): Map<string, { position: number; size: number }> {
  const byParent = new Map<string | null, string[]>();
  for (const row of rows) {
    const siblings = byParent.get(row.parent) ?? [];
    siblings.push(row.key);
    byParent.set(row.parent, siblings);
  }
  const result = new Map<string, { position: number; size: number }>();
  for (const siblings of byParent.values()) {
    siblings.forEach((key, index) => {
      result.set(key, { position: index + 1, size: siblings.length });
    });
  }
  return result;
}
