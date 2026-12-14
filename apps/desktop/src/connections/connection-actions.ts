// The actions behind the sidebar's connection list and the connection dialog (T2.5). The Rust side keeps the
// connections and their secrets (src-tauri/src/connections.rs); these functions call its commands, ask for the vault
// when a secret needs it, and reload the list after each change.

import {
  type ConnectionDraft_Deserialize,
  commands,
  type SavedConnection_Serialize,
  type TestReport_Serialize,
} from "../ipc/bindings";
import { failureOf } from "../ipc/failure";
import { charCount, takeChars } from "../lib/chars";
import { withSecrets } from "../secrets/vault-actions";
import { useConnectionsStore } from "./connection-store";

export type ConnectionDraft = ConnectionDraft_Deserialize;
export type TestReport = TestReport_Serialize;

/** The longest name of a connection or a group, in characters, as the Rust side checks it. */
export const MAX_NAME_CHARS = 100;

/** Sets the client key chosen in the dialog, and lets Rust forget the one it replaces. */
export function setPendingKey(token: string | null): void {
  const previous = useConnectionsStore.getState().pendingKeyToken;
  if (previous !== null && previous !== token) {
    void commands.discardClientKey(previous).catch(() => undefined);
  }
  useConnectionsStore.setState({ pendingKeyToken: token });
}

/** Closes the connection dialog without saving: a chosen client key is discarded. */
export function cancelEditor(): void {
  setPendingKey(null);
  useConnectionsStore.setState({ editor: null });
}

/** Reads every group and connection. A failure is kept in the store for the sidebar to show. */
export async function loadConnections(): Promise<void> {
  try {
    const list = await commands.listConnections();
    const { selectedId } = useConnectionsStore.getState();
    useConnectionsStore.setState({
      status: { kind: "ready" },
      groups: list.groups,
      connections: list.connections,
      selectedId: list.connections.some((connection) => connection.id === selectedId)
        ? selectedId
        : null,
    });
  } catch (error: unknown) {
    useConnectionsStore.setState({ status: { kind: "failed", failure: failureOf(error) } });
  }
}

/** Saves a new connection, or the changes to the connection `id`, and selects it. */
export async function saveConnection(
  draft: ConnectionDraft,
  id: string | null,
): Promise<SavedConnection_Serialize> {
  const saved = await withSecrets(() =>
    id === null ? commands.createConnection(draft) : commands.updateConnection(id, draft),
  );
  // Saved: Rust has stored the chosen key and forgotten its token.
  useConnectionsStore.setState({ selectedId: saved.id, pendingKeyToken: null, editor: null });
  await loadConnections();
  return saved;
}

/** The name of a copy, cut so that it stays within the limit. */
export function copyName(name: string, format: (name: string) => string): string {
  const overflow = charCount(format(name)) - MAX_NAME_CHARS;
  if (overflow <= 0) {
    return format(name);
  }
  return format(takeChars(name, Math.max(1, charCount(name) - overflow)).trimEnd());
}

/** Saves a copy of a connection, with copies of its secrets, and selects it. A failure is shown under the list. */
export async function cloneConnection(id: string, name: string): Promise<void> {
  try {
    const copy = await withSecrets(() => commands.cloneConnection(id, name));
    useConnectionsStore.setState({ selectedId: copy.id, actionFailure: null });
    await loadConnections();
  } catch (error: unknown) {
    useConnectionsStore.setState({ actionFailure: failureOf(error) });
  }
}

/** Deletes a connection and its secrets. */
export async function deleteConnection(id: string): Promise<void> {
  await withSecrets(() => commands.deleteConnection(id));
  await loadConnections();
}

export async function createGroup(name: string): Promise<void> {
  await commands.createConnectionGroup(name);
  await loadConnections();
}

export async function renameGroup(id: string, name: string): Promise<void> {
  await commands.renameConnectionGroup(id, name);
  await loadConnections();
}

/** Deletes a group; its connections stay, outside any group. */
export async function deleteGroup(id: string): Promise<void> {
  await commands.deleteConnectionGroup(id);
  useConnectionsStore.setState(({ collapsedGroups }) => ({
    collapsedGroups: collapsedGroups.filter((collapsed) => collapsed !== id),
  }));
  await loadConnections();
}

/** Connects with the dialog's settings. `existing` is the saved connection whose kept secrets the test uses. */
export async function testConnection(
  draft: ConnectionDraft,
  existing: string | null,
): Promise<TestReport> {
  return await withSecrets(() => commands.testConnection(draft, existing));
}
