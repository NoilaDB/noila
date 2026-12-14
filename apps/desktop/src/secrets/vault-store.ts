// The vault prompt (MASTER.md §7.8, ADR-0021). On a system without a credential store, a command that needs a secret
// fails with SECRETS_VAULT_MISSING or SECRETS_VAULT_LOCKED; the UI then asks for a new or the existing master
// password and runs the command once more. The master password goes only to Rust and is never kept here. This module
// loads no IPC code, so that the test setup can reset it; the actions are in vault-actions.ts.

import { create } from "zustand";

export type VaultMode = "create" | "unlock";

interface VaultRequest {
  mode: VaultMode;
  resolve: (unlocked: boolean) => void;
}

export interface VaultState {
  /** The open prompt, or `null`. */
  request: VaultRequest | null;
}

export const INITIAL_VAULT_STATE: VaultState = { request: null };

export const useVaultStore = create<VaultState>()(() => INITIAL_VAULT_STATE);

/** Opens the prompt. Resolves to whether the vault is unlocked when it closes. */
export function requestVault(mode: VaultMode): Promise<boolean> {
  useVaultStore.getState().request?.resolve(false);
  return new Promise((resolve) => {
    useVaultStore.setState({ request: { mode, resolve } });
  });
}

/** Closes the prompt. */
export function finishVaultRequest(unlocked: boolean): void {
  const { request } = useVaultStore.getState();
  useVaultStore.setState({ request: null });
  request?.resolve(unlocked);
}
