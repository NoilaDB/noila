// The actions behind the sidebar's connection list and the connection dialog (T2.5, T2.6b). The Rust side keeps the
// connections and their secrets (src-tauri/src/connections.rs); these functions call its commands, ask for the vault
// when a secret needs it, ask whether to trust an unknown SSH host key, and reload the list after each change.

import {
  type ConnectionDraft_Deserialize,
  commands,
  type SavedConnection_Serialize,
  type TestReport_Serialize,
} from "../ipc/bindings";
import { failureOf } from "../ipc/failure";
import { charCount, takeChars } from "../lib/chars";
import { withSecrets } from "../secrets/vault-actions";
import { connectionKey, focusRow, forgetConnection } from "../tree/tree-store";
import { closeTabsOf } from "../workspace/tabs-store";
import { type KeySlot, NO_PENDING_KEYS, useConnectionsStore } from "./connection-store";
import { requestHostKeyDecision } from "./host-key-store";

export type ConnectionDraft = ConnectionDraft_Deserialize;
export type TestReport = TestReport_Serialize;

/** The longest name of a connection or a group, in characters, as the Rust side checks it. */
export const MAX_NAME_CHARS = 100;

/** Sets the client key or the SSH key chosen in the dialog, and lets Rust forget the one it replaces. */
export function setPendingKey(slot: KeySlot, token: string | null): void {
  const { pendingKeyTokens } = useConnectionsStore.getState();
  const previous = pendingKeyTokens[slot];
  if (previous !== null && previous !== token) {
    void commands.discardClientKey(previous).catch(() => undefined);
  }
  useConnectionsStore.setState({ pendingKeyTokens: { ...pendingKeyTokens, [slot]: token } });
}

/** Closes the connection dialog without saving: the chosen key files are discarded. */
export function cancelEditor(): void {
  setPendingKey("clientKey", null);
  setPendingKey("sshKey", null);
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
  // Saved: Rust has stored the keys that the draft used and forgotten their tokens. A key that was chosen and then
  // not used, such as an SSH key before switching to a password login, is discarded.
  const used = [draft.clientKey, draft.sshKey].flatMap((change) =>
    change.kind === "set" ? [change.token] : [],
  );
  for (const token of Object.values(useConnectionsStore.getState().pendingKeyTokens)) {
    if (token !== null && !used.includes(token)) {
      void commands.discardClientKey(token).catch(() => undefined);
    }
  }
  useConnectionsStore.setState({
    selectedId: saved.id,
    pendingKeyTokens: NO_PENDING_KEYS,
    editor: null,
  });
  if (id !== null) {
    // Rust closed the connection's session, which used the old settings; the tree opens it again when asked.
    forgetConnection(id);
  }
  focusRow(connectionKey(saved.id));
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
    focusRow(connectionKey(copy.id));
    await loadConnections();
  } catch (error: unknown) {
    useConnectionsStore.setState({ actionFailure: failureOf(error) });
  }
}

/** Deletes a connection and its secrets. Rust closes its session first; its rows and tabs go too. */
export async function deleteConnection(id: string): Promise<void> {
  await withSecrets(() => commands.deleteConnection(id));
  forgetConnection(id);
  closeTabsOf(id);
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

/**
 * Connects with the dialog's settings, through its SSH tunnel if it has one. `existing` is the saved connection
 * whose kept secrets the test uses. When the SSH server's host key is unknown, asks the user whether to trust it and,
 * once it is trusted, tests again. Resolves to the report, or to `null` when the user did not trust the key.
 */
export async function testConnection(
  draft: ConnectionDraft,
  existing: string | null,
): Promise<TestReport | null> {
  for (;;) {
    const outcome = await withSecrets(() => commands.testConnection(draft, existing));
    if (outcome.kind === "connected") {
      return outcome.report;
    }
    // Each round needs the user's click; a server whose key changes between tests is asked about again.
    if (!(await requestHostKeyDecision(outcome.prompt))) {
      return null;
    }
  }
}
