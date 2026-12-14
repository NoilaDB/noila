// Saved connections in the sidebar (MASTER.md §4.1, T2.5): the list from the Rust side, and which dialog is open.
// Nothing secret is kept here: a connection says whether a password is stored, never what it is (R6). The actions
// that change it are in connection-actions.ts; this module loads no IPC code, so that the test setup can reset it.

import { create } from "zustand";
import type { ConnectionGroup, SavedConnection_Serialize } from "../ipc/bindings";
import type { Failure } from "../ipc/failure";

export type SavedConnection = SavedConnection_Serialize;
export type { ConnectionGroup };

export type LoadStatus =
  { kind: "loading" } | { kind: "ready" } | { kind: "failed"; failure: Failure };

/** The connection dialog: a new connection, optionally in a group, or an existing one. */
export type EditorTarget =
  { kind: "create"; groupId: string | null } | { kind: "edit"; connection: SavedConnection };

export type GroupEditorTarget = { kind: "create" } | { kind: "rename"; group: ConnectionGroup };

export type DeleteTarget =
  { kind: "connection"; connection: SavedConnection } | { kind: "group"; group: ConnectionGroup };

export interface ConnectionsState {
  status: LoadStatus;
  groups: ConnectionGroup[];
  connections: SavedConnection[];
  selectedId: string | null;
  /** The IDs of the groups whose connections are hidden. */
  collapsedGroups: string[];
  editor: EditorTarget | null;
  groupEditor: GroupEditorTarget | null;
  pendingDelete: DeleteTarget | null;
  /** A failed action from the list itself, such as a clone; shown under the list until dismissed. */
  actionFailure: Failure | null;
  /** The tokens of the key files chosen in the open dialog and not saved yet, the client key and the SSH key: Rust
   * keeps each key until it is used or discarded. The tokens are random and not secret. */
  pendingKeyTokens: PendingKeyTokens;
}

export type KeySlot = "clientKey" | "sshKey";

export type PendingKeyTokens = Record<KeySlot, string | null>;

export const NO_PENDING_KEYS: PendingKeyTokens = { clientKey: null, sshKey: null };

export const INITIAL_CONNECTIONS_STATE: ConnectionsState = {
  status: { kind: "loading" },
  groups: [],
  connections: [],
  selectedId: null,
  collapsedGroups: [],
  editor: null,
  groupEditor: null,
  pendingDelete: null,
  actionFailure: null,
  pendingKeyTokens: NO_PENDING_KEYS,
};

export const useConnectionsStore = create<ConnectionsState>()(() => INITIAL_CONNECTIONS_STATE);

export function openEditor(target: EditorTarget): void {
  useConnectionsStore.setState({ editor: target });
}

export function closeEditor(): void {
  useConnectionsStore.setState({ editor: null });
}

export function openGroupEditor(target: GroupEditorTarget): void {
  useConnectionsStore.setState({ groupEditor: target });
}

export function closeGroupEditor(): void {
  useConnectionsStore.setState({ groupEditor: null });
}

export function askToDelete(target: DeleteTarget): void {
  useConnectionsStore.setState({ pendingDelete: target });
}

export function closeDeleteDialog(): void {
  useConnectionsStore.setState({ pendingDelete: null });
}

export function select(id: string): void {
  useConnectionsStore.setState({ selectedId: id });
}

export function toggleGroup(id: string): void {
  useConnectionsStore.setState(({ collapsedGroups }) => ({
    collapsedGroups: collapsedGroups.includes(id)
      ? collapsedGroups.filter((collapsed) => collapsed !== id)
      : [...collapsedGroups, id],
  }));
}

export function dismissActionFailure(): void {
  useConnectionsStore.setState({ actionFailure: null });
}
