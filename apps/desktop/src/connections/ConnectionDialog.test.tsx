import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { VaultDialog } from "../secrets/VaultDialog";
import { argsOf, commandError, commandsCalled, type Handler, respond } from "../test/ipc";
import { ConnectionDialog } from "./ConnectionDialog";
import { openEditor, type SavedConnection, useConnectionsStore } from "./connection-store";
import { savedConnection, STAGING } from "./test-data";

const EMPTY_LIST = { groups: [STAGING], connections: [] };
const REPORT = {
  server: "MySQL",
  version: "8.4.3",
  tlsVersion: "TLSv1.3",
  tlsCipher: "TLS_AES_256_GCM_SHA384",
  elapsedMs: 42,
};

function dialog(): HTMLElement {
  return screen.getByRole("dialog");
}

function field(label: string): HTMLInputElement {
  return within(dialog()).getByLabelText<HTMLInputElement>(label);
}

function type(label: string, value: string) {
  fireEvent.change(field(label), { target: { value } });
}

function button(name: string): HTMLButtonElement {
  return within(dialog()).getByRole<HTMLButtonElement>("button", { name });
}

async function click(name: string) {
  await act(async () => {
    fireEvent.click(button(name));
    await Promise.resolve();
  });
}

function openNew(groupId: string | null = null) {
  useConnectionsStore.setState({ groups: [STAGING], status: { kind: "ready" } });
  render(
    <>
      <ConnectionDialog />
      <VaultDialog />
    </>,
  );
  act(() => {
    openEditor({ kind: "create", groupId });
  });
}

function openExisting(connection: SavedConnection) {
  useConnectionsStore.setState({
    groups: [STAGING],
    connections: [connection],
    status: { kind: "ready" },
  });
  render(<ConnectionDialog />);
  act(() => {
    openEditor({ kind: "edit", connection });
  });
}

/** Saved connections answer with what was sent. */
function saving(extra: Record<string, Handler> = {}) {
  respond(invoke, {
    list_connections: () => EMPTY_LIST,
    create_connection: ({ draft }) => ({
      ...savedConnection("9", "saved"),
      settings: (draft as { settings: SavedConnection["settings"] }).settings,
    }),
    update_connection: ({ id, draft }) => ({
      ...savedConnection("9", "saved"),
      id,
      settings: (draft as { settings: SavedConnection["settings"] }).settings,
    }),
    discard_client_key: () => null,
    ...extra,
  });
}

function fillRequired() {
  type("Name", "Orders");
  type("Host", "db.example.test");
  type("User", "app");
}

describe("the connection dialog", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("saves a new connection with every setting and its password", async () => {
    saving({
      choose_certificate_file: () => "C:\\certs\\ca.pem",
    });
    openNew();

    expect(screen.getByRole("dialog", { name: "New connection" })).toBeTruthy();
    expect(field("Port").value).toBe("3306");
    type("Name", "  Orders  ");
    fireEvent.change(field("Group"), { target: { value: STAGING.id } });
    fireEvent.click(field("Purple"));
    fireEvent.click(within(dialog()).getByRole("checkbox"));
    type("Host", " db.example.test ");
    type("Port", "3307");
    type("User", "app");
    type("Password", "N0ila-test-pass");
    type("Default database", "shop");
    fireEvent.change(field("TLS mode"), { target: { value: "verifyIdentity" } });
    await click("Choose… CA certificate");
    expect(within(dialog()).getByText("C:\\certs\\ca.pem")).toBeTruthy();

    await click("Save");

    expect(argsOf(invoke, "create_connection")).toEqual([
      {
        draft: {
          settings: {
            name: "Orders",
            groupId: STAGING.id,
            color: "purple",
            production: true,
            host: "db.example.test",
            port: 3307,
            user: "app",
            database: "shop",
            tlsMode: "verifyIdentity",
            tlsCaFile: "C:\\certs\\ca.pem",
            tlsClientCertFile: null,
          },
          password: { kind: "set", value: "N0ila-test-pass" },
          clientKey: { kind: "keep" },
        },
      },
    ]);
    expect(argsOf(invoke, "choose_certificate_file")).toEqual([
      { title: "Choose a CA certificate", filterName: "PEM files" },
    ]);
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });
    expect(useConnectionsStore.getState().editor).toBeNull();
    expect(commandsCalled(invoke)).toContain("list_connections");
  });

  it("starts in the group it was opened from, and keeps no password when none is typed", async () => {
    saving();
    openNew(STAGING.id);
    expect(field("Group").value).toBe(STAGING.id);
    fillRequired();

    await click("Save");

    const [call] = argsOf(invoke, "create_connection");
    expect(call?.draft).toMatchObject({
      settings: { groupId: STAGING.id, color: null, production: false, database: null },
      password: { kind: "keep" },
    });
  });

  it("shows what is missing and sends nothing", async () => {
    saving();
    openNew();
    type("Host", "  ");
    type("Port", "70000");

    await click("Save");

    expect(within(dialog()).getByText("Enter a name.")).toBeTruthy();
    expect(within(dialog()).getByText("Enter the host.")).toBeTruthy();
    expect(within(dialog()).getByText("Enter a port from 1 to 65535.")).toBeTruthy();
    expect(within(dialog()).getByText("Enter the user name.")).toBeTruthy();
    expect(field("Name").getAttribute("aria-invalid")).toBe("true");
    expect(document.activeElement).toBe(field("Name"));
    expect(invoke).not.toHaveBeenCalled();

    // With the fields fixed, the next try saves.
    fillRequired();
    type("Port", "3306");
    await click("Save");
    expect(argsOf(invoke, "create_connection")).toHaveLength(1);
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });
  });

  it("keeps, removes or changes a saved password, and never shows it", async () => {
    const saved = savedConnection("5", "Orders", {}, { hasPassword: true });
    saving();
    openExisting(saved);

    expect(screen.getByRole("dialog", { name: "Edit connection" })).toBeTruthy();
    expect(within(dialog()).getByText("A password is saved.")).toBeTruthy();
    expect(within(dialog()).queryByLabelText("Password")).not.toBeInstanceOf(HTMLInputElement);
    await click("Save");
    expect(argsOf(invoke, "update_connection")[0]).toMatchObject({
      id: saved.id,
      draft: { password: { kind: "keep" } },
    });
  });

  it("removes a saved password on save, and the removal can be undone", async () => {
    const saved = savedConnection("5", "Orders", {}, { hasPassword: true });
    saving();
    openExisting(saved);

    await click("Remove");
    expect(within(dialog()).getByText("The saved password is removed when you save.")).toBeTruthy();
    await click("Undo");
    expect(within(dialog()).getByText("A password is saved.")).toBeTruthy();
    await click("Remove");
    await click("Save");

    expect(argsOf(invoke, "update_connection")[0]).toMatchObject({
      draft: { password: { kind: "clear" } },
    });
  });

  it("changes a saved password", async () => {
    const saved = savedConnection("5", "Orders", {}, { hasPassword: true });
    saving();
    openExisting(saved);

    await click("Change");
    type("Password", "N0ila-new-pass");
    await click("Save");

    expect(argsOf(invoke, "update_connection")[0]).toMatchObject({
      draft: { password: { kind: "set", value: "N0ila-new-pass" } },
    });
  });

  it("reports a successful test with the server and its TLS", async () => {
    saving({ test_connection: () => REPORT });
    openNew();
    fillRequired();
    type("Password", "N0ila-test-pass");

    await click("Test connection");

    const status = await within(dialog()).findByRole("status");
    expect(status.textContent).toBe(
      "Connected to MySQL 8.4.3 in 42 ms.Encrypted with TLSv1.3 (TLS_AES_256_GCM_SHA384).",
    );
    const [call] = argsOf(invoke, "test_connection");
    expect(call?.existing).toBeNull();
    expect(call?.draft).toMatchObject({ password: { kind: "set", value: "N0ila-test-pass" } });
    expect(commandsCalled(invoke)).not.toContain("create_connection");
  });

  it("says when a tested connection is not encrypted, and tests a saved one with its kept secrets", async () => {
    const saved = savedConnection("5", "Orders", { tlsMode: "disabled" }, { hasPassword: true });
    saving({ test_connection: () => ({ ...REPORT, tlsVersion: null, tlsCipher: null }) });
    openExisting(saved);

    await click("Test connection");

    expect((await within(dialog()).findByRole("status")).textContent).toContain(
      "The connection is not encrypted.",
    );
    expect(argsOf(invoke, "test_connection")[0]).toMatchObject({
      existing: saved.id,
      draft: { password: { kind: "keep" } },
    });
  });

  it("shows a failed test with its translated message, the server's words and its code", async () => {
    saving({
      test_connection: () => {
        throw commandError(
          "DB_AUTHENTICATION_FAILED",
          "authentication failed: Access denied for user 'app'@'10.0.0.5' (using password: YES)",
          { serverCode: "1045" },
        );
      },
    });
    openNew();
    fillRequired();

    await click("Test connection");

    const alert = await within(dialog()).findByRole("alert");
    expect(alert.textContent).toContain("The server refused the user name or the password.");
    expect(alert.textContent).toContain("Access denied for user 'app'@'10.0.0.5'");
    expect(alert.textContent).toContain("Server error 1045");
    // A change to the form clears the old result.
    type("User", "other");
    expect(within(dialog()).queryByRole("alert")).toBeNull();
  });

  it("sends a chosen client key only as its token, and discards it on cancel", async () => {
    saving({
      choose_certificate_file: () => "/home/me/client.pem",
      choose_client_key: () => ({ token: "f".repeat(32), fileName: "client.key" }),
    });
    openNew();
    fillRequired();

    await click("Choose… Client certificate");
    await click("Choose… Client key");
    expect(within(dialog()).getByText("client.key")).toBeTruthy();
    expect(useConnectionsStore.getState().pendingKeyToken).toBe("f".repeat(32));
    expect(argsOf(invoke, "choose_client_key")).toEqual([
      { title: "Choose the private key of the client certificate", filterName: "PEM files" },
    ]);

    await click("Cancel");

    expect(argsOf(invoke, "discard_client_key")).toEqual([{ token: "f".repeat(32) }]);
    expect(useConnectionsStore.getState().pendingKeyToken).toBeNull();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("saves a chosen client key with its certificate and does not discard it", async () => {
    saving({
      choose_certificate_file: () => "/home/me/client.pem",
      choose_client_key: () => ({ token: "f".repeat(32), fileName: "client.key" }),
    });
    openNew();
    fillRequired();

    // A key without its certificate is refused before anything is sent.
    await click("Choose… Client key");
    await click("Save");
    expect(within(dialog()).getByText("A client key needs its certificate.")).toBeTruthy();
    expect(commandsCalled(invoke)).not.toContain("create_connection");

    await click("Choose… Client certificate");
    await click("Save");

    expect(argsOf(invoke, "create_connection")[0]).toMatchObject({
      draft: {
        settings: { tlsClientCertFile: "/home/me/client.pem" },
        clientKey: { kind: "set", token: "f".repeat(32) },
      },
    });
    expect(commandsCalled(invoke)).not.toContain("discard_client_key");
    expect(useConnectionsStore.getState().pendingKeyToken).toBeNull();
  });

  it("refuses a client certificate without its key", async () => {
    saving({ choose_certificate_file: () => "/home/me/client.pem" });
    openNew();
    fillRequired();
    await click("Choose… Client certificate");

    await click("Save");

    expect(within(dialog()).getByText("A client certificate needs its private key.")).toBeTruthy();
    expect(commandsCalled(invoke)).not.toContain("create_connection");
  });

  it("removes a saved client key together with its certificate", async () => {
    const saved = savedConnection(
      "5",
      "Orders",
      { tlsClientCertFile: "/home/me/client.pem", tlsMode: "verifyIdentity" },
      { hasClientKey: true },
    );
    saving();
    openExisting(saved);
    expect(within(dialog()).getByText("A key is saved.")).toBeTruthy();

    await click("Remove Client key");
    await click("Clear Client certificate");
    await click("Save");

    expect(argsOf(invoke, "update_connection")[0]).toMatchObject({
      draft: { settings: { tlsClientCertFile: null }, clientKey: { kind: "clear" } },
    });
  });

  it("shows a failed save and stays open", async () => {
    saving({
      create_connection: () => {
        throw commandError("GROUP_NOT_FOUND", "The group does not exist any more.");
      },
    });
    openNew();
    fillRequired();

    await click("Save");

    expect((await within(dialog()).findByRole("alert")).textContent).toContain(
      "The group does not exist any more.",
    );
    expect(button("Save").disabled).toBe(false);
  });

  it("asks for a master password when the vault is missing, then saves", async () => {
    let vaultCreated = false;
    saving({
      create_connection: ({ draft }) => {
        if (!vaultCreated) {
          throw commandError("SECRETS_VAULT_MISSING", "This system has no credential store.");
        }
        return {
          ...savedConnection("9", "saved", {}, { hasPassword: true }),
          settings: (draft as { settings: SavedConnection["settings"] }).settings,
        };
      },
      create_vault: () => {
        vaultCreated = true;
        return null;
      },
    });
    openNew();
    fillRequired();
    type("Password", "N0ila-test-pass");

    await click("Save");

    const vault = await screen.findByRole("dialog", { name: "Create a master password" });
    fireEvent.change(within(vault).getByLabelText("Master password"), {
      target: { value: "correct horse" },
    });
    fireEvent.change(within(vault).getByLabelText("Repeat the master password"), {
      target: { value: "correct horse" },
    });
    await act(async () => {
      fireEvent.click(within(vault).getByRole("button", { name: "Create" }));
      await Promise.resolve();
    });

    await waitFor(() => {
      expect(argsOf(invoke, "create_connection")).toHaveLength(2);
    });
    expect(argsOf(invoke, "create_vault")).toEqual([{ masterPassword: "correct horse" }]);
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });
  });

  it("shows the vault error when the master password prompt is cancelled", async () => {
    saving({
      test_connection: () => {
        throw commandError("SECRETS_VAULT_LOCKED", "The vault is locked.");
      },
    });
    openNew();
    fillRequired();

    await click("Test connection");
    const vault = await screen.findByRole("dialog", { name: "Unlock saved passwords" });
    await act(async () => {
      fireEvent.click(within(vault).getByRole("button", { name: "Cancel" }));
      await Promise.resolve();
    });

    expect((await screen.findByRole("alert")).textContent).toContain(
      "The vault with the saved passwords is locked.",
    );
    expect(argsOf(invoke, "test_connection")).toHaveLength(1);
  });
});
