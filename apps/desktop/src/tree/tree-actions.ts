// The actions behind the object tree (T2.8, ADR-0025): opening and closing connections, loading what a node shows,
// refreshing it, and the menu commands of objects. Rust keeps the metadata session of each open connection
// (src-tauri/src/sessions.rs); these functions call its commands, ask for the vault and for unknown SSH host keys as
// the connection test does, and keep the answers in the tree store.

import { requestHostKeyDecision } from "../connections/host-key-store";
import { useConnectionsStore } from "../connections/connection-store";
import { commands } from "../ipc/bindings";
import { isCommandError } from "../ipc/command-error";
import { failureOf } from "../ipc/failure";
import { withSecrets } from "../secrets/vault-actions";
import { openTab, type TabTarget } from "../workspace/tabs-store";
import type { Row, RowOf } from "./tree-model";
import {
  type ConnectionState,
  connectionKey,
  folderKey,
  forgetConnection,
  type Load,
  type ObjectKindName,
  setExpanded,
  useTreeStore,
  without,
} from "./tree-store";

// The latest request for each key. An answer to an earlier one, such as a load that a refresh replaced, is dropped.
const latest = new Map<string, number>();
let requests = 0;

function begin(key: string): number {
  requests += 1;
  latest.set(key, requests);
  return requests;
}

function isLatest(key: string, request: number): boolean {
  return latest.get(key) === request;
}

/** Opens the connection, asking for the vault and for an unknown SSH host key when needed. Resolves to whether it
 * is open. A failure is kept for the tree to show. */
export async function openConnection(connectionId: string): Promise<boolean> {
  if (useTreeStore.getState().connections[connectionId]?.kind === "open") {
    return true;
  }
  const key = connectionKey(connectionId);
  const request = begin(key);
  const set = (state: ConnectionState) => {
    if (isLatest(key, request)) {
      useTreeStore.setState(({ connections }) => ({
        connections: { ...connections, [connectionId]: state },
      }));
    }
  };
  set({ kind: "opening" });
  try {
    for (;;) {
      const outcome = await withSecrets(() => commands.openConnection(connectionId));
      if (outcome.kind === "opened") {
        set({ kind: "open", server: outcome.server });
        return isLatest(key, request);
      }
      // Each round needs the user's click; a server whose key changes in between is asked about again.
      if (!(await requestHostKeyDecision(outcome.prompt))) {
        if (isLatest(key, request)) {
          forgetConnection(connectionId);
        }
        return false;
      }
    }
  } catch (error: unknown) {
    set({ kind: "failed", failure: failureOf(error) });
    return false;
  }
}

/**
 * Runs `call` on the open connection. If Rust has no session for it, as after the connection was edited, opens it and
 * runs `call` once more.
 */
export async function withOpen<T>(connectionId: string, call: () => Promise<T>): Promise<T> {
  try {
    return await call();
  } catch (error: unknown) {
    if (isCommandError(error) && error.code === "CONNECTION_NOT_OPEN") {
      useTreeStore.setState(({ connections }) => ({
        connections: without(connections, connectionId),
      }));
      if (await openConnection(connectionId)) {
        return await call();
      }
    }
    throw error;
  }
}

/** Loads something into one of the tree store's maps, unless a later request for the same key replaced this one. */
async function load<T>(
  key: string,
  write: (load: Load<T>) => void,
  call: () => Promise<T>,
): Promise<void> {
  const request = begin(key);
  write({ kind: "loading" });
  try {
    const value = await call();
    if (isLatest(key, request)) {
      write({ kind: "ready", value });
    }
  } catch (error: unknown) {
    if (isLatest(key, request)) {
      write({ kind: "failed", failure: failureOf(error) });
    }
  }
}

export async function loadDatabases(connectionId: string): Promise<void> {
  await load(
    `databases:${connectionKey(connectionId)}`,
    (value) => {
      useTreeStore.setState(({ databases }) => ({
        databases: { ...databases, [connectionId]: value },
      }));
    },
    () => withOpen(connectionId, () => commands.listDatabases(connectionId)),
  );
}

export async function loadObjects(
  connectionId: string,
  database: string,
  kind: ObjectKindName,
): Promise<void> {
  const key = folderKey(connectionId, database, kind);
  await load(
    key,
    (value) => {
      useTreeStore.setState(({ objects }) => ({ objects: { ...objects, [key]: value } }));
    },
    () => withOpen(connectionId, () => commands.listObjects(connectionId, database, kind)),
  );
}

/** Opens the connection if needed, then lists its databases. */
async function openAndList(connectionId: string): Promise<void> {
  if (await openConnection(connectionId)) {
    await loadDatabases(connectionId);
  }
}

/** Shows a row's children, loading them the first time. */
export async function expandRow(row: Row): Promise<void> {
  switch (row.kind) {
    case "group":
      useConnectionsStore.setState(({ collapsedGroups }) => ({
        collapsedGroups: collapsedGroups.filter((id) => id !== row.group.id),
      }));
      return;
    case "connection": {
      setExpanded(row.key, true);
      const { connections, databases } = useTreeStore.getState();
      const state = connections[row.connection.id];
      if (state?.kind !== "open") {
        await openAndList(row.connection.id);
      } else if (databases[row.connection.id] === undefined) {
        await loadDatabases(row.connection.id);
      }
      return;
    }
    case "database":
      setExpanded(row.key, true);
      return;
    case "folder":
      setExpanded(row.key, true);
      if (useTreeStore.getState().objects[row.key] === undefined) {
        await loadObjects(row.connectionId, row.database, row.objectKind);
      }
      return;
    default:
      return;
  }
}

export function collapseRow(row: Row): void {
  if (row.kind === "group") {
    useConnectionsStore.setState(({ collapsedGroups }) => ({
      collapsedGroups: collapsedGroups.includes(row.group.id)
        ? collapsedGroups
        : [...collapsedGroups, row.group.id],
    }));
  } else {
    setExpanded(row.key, false);
  }
}

export async function toggleRow(row: Row): Promise<void> {
  if ("expanded" in row && row.expanded) {
    collapseRow(row);
  } else {
    await expandRow(row);
  }
}

/** The expanded folders under a connection, or under one of its databases, as [database, kind] pairs. */
function expandedFolders(
  connectionId: string,
  database: string | null,
): [string, ObjectKindName][] {
  return useTreeStore
    .getState()
    .expanded.map((key): unknown => JSON.parse(key))
    .filter(
      (parsed): parsed is ["folder", string, string, ObjectKindName] =>
        Array.isArray(parsed) &&
        parsed[0] === "folder" &&
        parsed[1] === connectionId &&
        (database === null || parsed[2] === database),
    )
    .map(([, , name, kind]) => [name, kind]);
}

/** Loads a row's children again: a connection's databases, and the expanded folders under the row. */
export async function refreshRow(row: Row): Promise<void> {
  switch (row.kind) {
    case "connection": {
      const connectionId = row.connection.id;
      if (useTreeStore.getState().connections[connectionId]?.kind !== "open") {
        if (row.expanded) {
          await openAndList(connectionId);
        }
        return;
      }
      // Folders that are not expanded load again when they are.
      useTreeStore.setState(({ objects }) => ({
        objects: Object.fromEntries(
          Object.entries(objects).filter(([key]) => {
            const parsed: unknown = JSON.parse(key);
            return !(Array.isArray(parsed) && parsed[1] === connectionId);
          }),
        ),
      }));
      await loadDatabases(connectionId);
      const databases = useTreeStore.getState().databases[connectionId];
      const names =
        databases?.kind === "ready" ? databases.value.map((database) => database.name) : [];
      await Promise.all(
        expandedFolders(connectionId, null)
          .filter(([database]) => names.includes(database))
          .map(([database, kind]) => loadObjects(connectionId, database, kind)),
      );
      return;
    }
    case "database":
      await Promise.all(
        expandedFolders(row.connectionId, row.database.name).map(([database, kind]) =>
          loadObjects(row.connectionId, database, kind),
        ),
      );
      return;
    case "folder":
      await loadObjects(row.connectionId, row.database, row.objectKind);
      return;
    default:
      return;
  }
}

/** Tries again what a failed status row stands for: opening its connection, or loading its parent. */
export async function retryRow(row: RowOf<"status">, rows: Row[]): Promise<void> {
  const parent = rows.find((candidate) => candidate.key === row.parent);
  if (parent === undefined) {
    return;
  }
  if (
    parent.kind === "connection" &&
    useTreeStore.getState().connections[parent.connection.id]?.kind !== "open"
  ) {
    await openAndList(parent.connection.id);
  } else {
    await refreshRow(parent);
  }
}

/** Closes the connection's session in Rust and forgets what the tree loaded for it. */
export async function closeConnection(connectionId: string): Promise<void> {
  forgetConnection(connectionId);
  try {
    await commands.closeConnection(connectionId);
  } catch (error: unknown) {
    useConnectionsStore.setState({ actionFailure: failureOf(error) });
  }
}

function targetOf(row: RowOf<"object">): TabTarget {
  return {
    connectionId: row.connectionId,
    database: row.database,
    kind: row.objectKind,
    name: row.name,
  };
}

/** Whether "Open" shows an object's structure: tables and views have columns. */
export function hasStructure(kind: ObjectKindName): boolean {
  return kind === "table" || kind === "view";
}

/** Opens an object: the structure of a table or view, the DDL of anything else. */
export function openObject(row: RowOf<"object">): void {
  openTab(hasStructure(row.objectKind) ? "structure" : "ddl", targetOf(row));
}

export function showDdl(row: RowOf<"object">): void {
  openTab("ddl", targetOf(row));
}

/** Copies text to the clipboard; a failure is shown under the tree. */
export async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
  } catch (error: unknown) {
    useConnectionsStore.setState({ actionFailure: failureOf(error) });
  }
}
