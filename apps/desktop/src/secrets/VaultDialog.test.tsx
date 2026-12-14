import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { argsOf, commandError, respond } from "../test/ipc";
import { withSecrets } from "./vault-actions";
import { VaultDialog } from "./VaultDialog";
import { requestVault, useVaultStore } from "./vault-store";

function vault(): HTMLElement {
  return screen.getByRole("dialog");
}

function type(label: string, value: string) {
  fireEvent.change(within(vault()).getByLabelText(label), { target: { value } });
}

async function click(name: string) {
  await act(async () => {
    fireEvent.click(within(vault()).getByRole("button", { name }));
    await Promise.resolve();
  });
}

describe("the vault dialog", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("is closed until a command needs the vault", () => {
    render(<VaultDialog />);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("creates the vault with a repeated master password of at least eight characters", async () => {
    respond(invoke, { create_vault: () => null });
    render(<VaultDialog />);
    let unlocked: boolean | undefined;
    act(() => {
      void requestVault("create").then((result) => {
        unlocked = result;
      });
    });

    expect(screen.getByRole("dialog", { name: "Create a master password" })).toBeTruthy();
    expect(vault().textContent).toContain(
      "If you forget the master password, the saved passwords cannot be recovered.",
    );
    type("Master password", "seven77");
    type("Repeat the master password", "seven77");
    await click("Create");
    expect(within(vault()).getByText("Use at least 8 characters.")).toBeTruthy();

    type("Master password", "correct horse");
    type("Repeat the master password", "correct hose");
    await click("Create");
    expect(within(vault()).getByText("The passwords do not match.")).toBeTruthy();
    expect(invoke).not.toHaveBeenCalled();

    type("Repeat the master password", "correct horse");
    await click("Create");

    expect(argsOf(invoke, "create_vault")).toEqual([{ masterPassword: "correct horse" }]);
    expect(unlocked).toBe(true);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(useVaultStore.getState().request).toBeNull();
  });

  it("stays open after a wrong master password, and unlocks with the right one", async () => {
    respond(invoke, {
      unlock_vault: ({ masterPassword }) => {
        if (masterPassword !== "correct horse") {
          throw commandError(
            "SECRETS_WRONG_MASTER_PASSWORD",
            "the master password is wrong, or the vault secrets.vault is damaged",
          );
        }
        return null;
      },
    });
    render(<VaultDialog />);
    let unlocked: boolean | undefined;
    act(() => {
      void requestVault("unlock").then((result) => {
        unlocked = result;
      });
    });

    expect(screen.getByRole("dialog", { name: "Unlock saved passwords" })).toBeTruthy();
    expect(within(vault()).queryByLabelText("Repeat the master password")).toBeNull();
    type("Master password", "wrong horse");
    await click("Unlock");
    expect((await within(vault()).findByRole("alert")).textContent).toContain(
      "The master password is wrong.",
    );
    expect(unlocked).toBeUndefined();

    type("Master password", "correct horse");
    await click("Unlock");
    expect(unlocked).toBe(true);
  });

  it("resolves to false when cancelled", async () => {
    render(<VaultDialog />);
    let unlocked: boolean | undefined;
    act(() => {
      void requestVault("unlock").then((result) => {
        unlocked = result;
      });
    });
    await click("Cancel");
    expect(unlocked).toBe(false);
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("withSecrets", () => {
  it("passes results and other errors through without a prompt", async () => {
    await expect(withSecrets(() => Promise.resolve(7))).resolves.toBe(7);
    const other = commandError("DB_UNREACHABLE", "could not reach the server");
    await expect(withSecrets(() => Promise.reject(other))).rejects.toBe(other);
    expect(useVaultStore.getState().request).toBeNull();
  });

  it("asks to unlock a locked vault and runs the call once more", async () => {
    let calls = 0;
    const result = withSecrets(() => {
      calls += 1;
      return calls === 1
        ? Promise.reject(commandError("SECRETS_VAULT_LOCKED", "locked"))
        : Promise.resolve("done");
    });
    await vi.waitFor(() => {
      expect(useVaultStore.getState().request?.mode).toBe("unlock");
    });
    useVaultStore.getState().request?.resolve(true);
    useVaultStore.setState({ request: null });
    await expect(result).resolves.toBe("done");
    expect(calls).toBe(2);
  });
});
