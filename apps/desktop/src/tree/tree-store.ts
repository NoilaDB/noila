// The object tree under the saved connections (MASTER.md §4.1, T2.8, ADR-0025): which connections are open, what was
// loaded for them, which nodes are expanded, which row has the focus, and the filter. The actions that change it are
// in tree-actions.ts; this module loads no IPC code, so that the test setup can reset it.

import { create } from "zustand";
import type { DatabaseItem, ObjectKindName, ServerSummary } from "../ipc/bindings";
import type { Failure } from "../ipc/failure";

export type { DatabaseItem, ObjectKindName, ServerSummary };

/** The kinds of objects, in the order of their folders under a database. */
export const OBJECT_KINDS: readonly ObjectKindName[] = [
  "table",
  "view",
  "procedure",
  "function",
  "trigger",
  "event",
];

/** Something loaded from the server for a node. A node that was never expanded has nothing. */
export type Load<T> =
  { kind: "loading" } | { kind: "ready"; value: T } | { kind: "failed"; failure: Failure };

/** A saved connection's metadata session, as the tree knows it. A connection without an entry is closed. A lost one
 * stays lost, with nothing run again, until the user reconnects it (MASTER.md §7.2, ADR-0026). */
export type ConnectionState =
  | { kind: "opening" }
  | { kind: "open"; server: ServerSummary }
  | { kind: "failed"; failure: Failure }
  | { kind: "lost"; failure: Failure };

export interface TreeState {
  /** By connection ID. */
  connections: Record<string, ConnectionState>;
  /** The databases of each open connection, by connection ID. */
  databases: Record<string, Load<DatabaseItem[]>>;
  /** The object names of each folder that was expanded, by the folder's key. */
  objects: Record<string, Load<string[]>>;
  /** The keys of the expanded connections, databases and folders. Groups are expanded unless collapsed in the
   * connections store. */
  expanded: string[];
  /** The key of the row that has the focus, or that gets it when the tree is tabbed into. */
  focused: string | null;
  /** The filter text, as typed. */
  filter: string;
}

export const INITIAL_TREE_STATE: TreeState = {
  connections: {},
  databases: {},
  objects: {},
  expanded: [],
  focused: null,
  filter: "",
};

export const useTreeStore = create<TreeState>()(() => INITIAL_TREE_STATE);

// Node keys. Names may hold any character, so a key is a JSON array, never a joined string.

export function groupKey(groupId: string): string {
  return JSON.stringify(["group", groupId]);
}

export function connectionKey(connectionId: string): string {
  return JSON.stringify(["connection", connectionId]);
}

export function databaseKey(connectionId: string, database: string): string {
  return JSON.stringify(["database", connectionId, database]);
}

export function folderKey(connectionId: string, database: string, kind: ObjectKindName): string {
  return JSON.stringify(["folder", connectionId, database, kind]);
}

export function objectKey(
  connectionId: string,
  database: string,
  kind: ObjectKindName,
  name: string,
): string {
  return JSON.stringify(["object", connectionId, database, kind, name]);
}

/** The key of a row that stands for a node's loading state or failure. */
export function statusKey(parentKey: string): string {
  return JSON.stringify(["status", parentKey]);
}

/** Whether `key` is the key of the connection `connectionId` or of a node under it. */
export function belongsTo(key: string, connectionId: string): boolean {
  const parsed: unknown = JSON.parse(key);
  if (!Array.isArray(parsed)) {
    return false;
  }
  if (parsed[0] === "status" && typeof parsed[1] === "string") {
    return belongsTo(parsed[1], connectionId);
  }
  return parsed[0] !== "group" && parsed[1] === connectionId;
}

export function isExpanded(state: TreeState, key: string): boolean {
  return state.expanded.includes(key);
}

export function setExpanded(key: string, expanded: boolean): void {
  useTreeStore.setState(({ expanded: keys }) => ({
    expanded: expanded
      ? keys.includes(key)
        ? keys
        : [...keys, key]
      : keys.filter((kept) => kept !== key),
  }));
}

export function focusRow(key: string): void {
  useTreeStore.setState({ focused: key });
}

export function setFilter(filter: string): void {
  useTreeStore.setState({ filter });
}

/** `record` without the entry `key`. */
export function without<T>(record: Record<string, T>, key: string): Record<string, T> {
  return Object.fromEntries(Object.entries(record).filter(([kept]) => kept !== key));
}

/** Forgets everything about a connection: it is closed, collapsed and nothing of it stays loaded. */
export function forgetConnection(connectionId: string): void {
  useTreeStore.setState((state) => {
    const connections = without(state.connections, connectionId);
    const databases = without(state.databases, connectionId);
    const objects = Object.fromEntries(
      Object.entries(state.objects).filter(([key]) => !belongsTo(key, connectionId)),
    );
    return {
      connections,
      databases,
      objects,
      expanded: state.expanded.filter((key) => !belongsTo(key, connectionId)),
      focused:
        state.focused !== null && belongsTo(state.focused, connectionId)
          ? connectionKey(connectionId)
          : state.focused,
    };
  });
}
