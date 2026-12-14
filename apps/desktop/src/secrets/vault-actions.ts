// Creating and unlocking the vault, and running commands that may need it (ADR-0021).

import { commands } from "../ipc/bindings";
import { isCommandError } from "../ipc/command-error";
import { requestVault, type VaultMode } from "./vault-store";

/** Creates or unlocks the vault. Rejects with the command error, for example for a wrong master password. */
export async function submitMasterPassword(mode: VaultMode, masterPassword: string): Promise<void> {
  await (mode === "create"
    ? commands.createVault(masterPassword)
    : commands.unlockVault(masterPassword));
}

const VAULT_MODES: Partial<Record<string, VaultMode>> = {
  SECRETS_VAULT_MISSING: "create",
  SECRETS_VAULT_LOCKED: "unlock",
};

/**
 * Runs `call`. If it needs the vault, asks the user to create or unlock it and runs `call` once more; if the user
 * cancels, rejects with the first error.
 */
export async function withSecrets<T>(call: () => Promise<T>): Promise<T> {
  try {
    return await call();
  } catch (error: unknown) {
    const mode = isCommandError(error) ? VAULT_MODES[error.code] : undefined;
    if (mode !== undefined && (await requestVault(mode))) {
      return await call();
    }
    throw error;
  }
}
