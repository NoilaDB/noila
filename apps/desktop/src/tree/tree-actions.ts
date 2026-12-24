// The actions behind the object tree (T2.8, T2.9, ADR-0025, ADR-0026): opening, reconnecting and closing connections,
// loading what a node shows, refreshing it, and the menu commands of objects. Rust keeps the metadata session of each
// open connection (src-tauri/src/sessions/manager.rs); these functions call its commands, ask for the vault and for
// unknown SSH host keys as the connection test does, and keep the answers in the tree store. A lost connection is
// reconnected only when the user asks; nothing that failed runs again by itself (MASTER.md §7.2).

import { requestHostKeyDecision } from "../connections/host-key-store";
import { useConnectionsStore } from "../connections/connection-store";
import { commands } from "../ipc/bindings";
import { isCommandError } from "../ipc/command-error";
import { failureOf } from "../ipc/failure";
import { withSecrets } from "../secrets/vault-actions";
import { endTransactionsOf, openTab, type TabTarget } from "../workspace/tabs-store";
import type { OpenOutcome } from "../ipc/bindings";
import type { Failure } from "../ipc/failure";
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

/** How a connection's state ends when connecting fails, or when the user does not trust an SSH host key. */
interface ConnectEnd {
  failed: (failure: Failure) => ConnectionState;
  cancelled: () => void;
}

/** Runs `call`, which opens or reconnects a connection, asking for the vault and for an unknown SSH host key when
 * needed. Resolves to whether the connection is open. */
async function connectWith(
  connectionId: string,
  call: () => Promise<OpenOutcome>,
  end: ConnectEnd,
): Promise<boolean> {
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
      const outcome = await withSecrets(call);
      if (outcome.kind === "opened") {
        set({ kind: "open", server: outcome.server });
        return isLatest(key, request);
      }
      // Each round needs the user's click; a server whose key changes in between is asked about again.
      if (!(await requestHostKeyDecision(outcome.prompt))) {
        if (isLatest(key, request)) {
          end.cancelled();
        }
        return false;
      }
    }
  } catch (error: unknown) {
    set(end.failed(failureOf(error)));
    return false;
  }
}

/** Opens the connection. Resolves to whether it is open. A failure is kept for the tree to show. A lost connection
 * is not opened again here: only `reconnectConnection` replaces its session. */
export async function openConnection(connectionId: string): Promise<boolean> {
  const state = useTreeStore.getState().connections[connectionId];
  if (state?.kind === "open") {
    return true;
  }
  if (state?.kind === "lost") {
    return false;
  }
  return connectWith(connectionId, () => commands.openConnection(connectionId), {
    failed: (failure) => ({ kind: "failed", failure }),
    cancelled: () => {
      forgetConnection(connectionId);
    },
  });
}

/** Marks the open connection lost, after a command on it found its session lost. A connection that the user closed,
 * or that is being opened again, keeps its state. */
function markLost(connectionId: string, failure: Failure): void {
  useTreeStore.setState(({ connections }) =>
    connections[connectionId]?.kind === "open"
      ? { connections: { ...connections, [connectionId]: { kind: "lost", failure } } }
      : {},
  );
}

/**
 * Replaces the lost connection's session with a new one, then loads what the tree shows for it again. Only the user
 * starts this: nothing that failed on the lost session runs again by itself. If reconnecting fails, the connection
 * stays lost, with the new failure.
 */
export async function reconnectConnection(connectionId: string): Promise<boolean> {
  const state = useTreeStore.getState().connections[connectionId];
  const reconnected = await connectWith(
    connectionId,
    () => commands.reconnectConnection(connectionId),
    {
      failed: (failure) => ({ kind: "lost", failure }),
      cancelled: () => {
        if (state !== undefined) {
          useTreeStore.setState(({ connections }) => ({
            connections: { ...connections, [connectionId]: state },
          }));
        }
      },
    },
  );
  if (reconnected) {
    await reloadConnection(connectionId);
  }
  return reconnected;
}

/**
 * Runs `call` on the open connection. If Rust has no session for it, as after the connection was edited, opens it and
 * runs `call` once more. If its session was lost, marks the connection lost and runs nothing again.
 */
export async function withOpen<T>(connectionId: string, call: () => Promise<T>): Promise<T> {
  try {
    return await call();
  } catch (error: unknown) {
    if (isCommandError(error) && error.code === "CONNECTION_LOST") {
      markLost(connectionId, failureOf(error));
    }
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
      if (state?.kind === "lost") {
        // Its status row offers to reconnect.
        return;
      }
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

/** Loads an open connection's databases again, and the folders that are expanded under it. */
async function reloadConnection(connectionId: string): Promise<void> {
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
  const names = databases?.kind === "ready" ? databases.value.map((database) => database.name) : [];
  await Promise.all(
    expandedFolders(connectionId, null)
      .filter(([database]) => names.includes(database))
      .map(([database, kind]) => loadObjects(connectionId, database, kind)),
  );
}

/** Loads a row's children again: a connection's databases, and the expanded folders under the row. A lost connection
 * is reconnected first, because the user asked for it. */
export async function refreshRow(row: Row): Promise<void> {
  switch (row.kind) {
    case "connection": {
      const connectionId = row.connection.id;
      const state = useTreeStore.getState().connections[connectionId];
      if (state?.kind === "lost") {
        await reconnectConnection(connectionId);
        return;
      }
      if (state?.kind !== "open") {
        if (row.expanded) {
          await openAndList(connectionId);
        }
        return;
      }
      await reloadConnection(connectionId);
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

/** Tries again what a failed status row stands for: opening its connection, reconnecting a lost one, or loading its
 * parent. */
export async function retryRow(row: RowOf<"status">, rows: Row[]): Promise<void> {
  const parent = rows.find((candidate) => candidate.key === row.parent);
  if (parent === undefined) {
    return;
  }
  const state =
    parent.kind === "connection"
      ? useTreeStore.getState().connections[parent.connection.id]
      : undefined;
  if (parent.kind === "connection" && state?.kind === "lost") {
    await reconnectConnection(parent.connection.id);
  } else if (parent.kind === "connection" && state?.kind !== "open") {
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
    // The server rolls back the transactions of the sessions that closed.
    endTransactionsOf(connectionId);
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

/** Whether an object has rows and a structure to show: tables and views have columns. */
export function hasStructure(kind: ObjectKindName): boolean {
  return kind === "table" || kind === "view";
}

/** Opens an object: the rows of a table or view (T3.2), the DDL of anything else. */
export function openObject(row: RowOf<"object">): void {
  openTab(hasStructure(row.objectKind) ? "data" : "ddl", targetOf(row));
}

export function showStructure(row: RowOf<"object">): void {
  openTab("structure", targetOf(row));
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
