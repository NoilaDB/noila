import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { VaultDialog } from "../secrets/VaultDialog";
import { argsOf, commandError, commandsCalled, type Handler, respond } from "../test/ipc";
import { ConnectionDialog } from "./ConnectionDialog";
import { HostKeyDialog } from "./HostKeyDialog";
import { openEditor, type SavedConnection, useConnectionsStore } from "./connection-store";
import { savedConnection, STAGING } from "./test-data";

const EMPTY_LIST = { groups: [STAGING], connections: [] };
const REPORT = {
  server: "MySQL",
  version: "8.4.3",
  tlsVersion: "TLSv1.3",
  tlsCipher: "TLS_AES_256_GCM_SHA384",
  elapsedMs: 42,
  ssh: null,
};

function connected(report: Record<string, unknown> = {}) {
  return { kind: "connected", report: { ...REPORT, ...report } };
}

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
      <HostKeyDialog />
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
    fireEvent.click(field("Marks the connection as production in the sidebar."));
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
            ssh: null,
          },
          password: { kind: "set", value: "N0ila-test-pass" },
          clientKey: { kind: "keep" },
          sshPassword: { kind: "keep" },
          sshKey: { kind: "keep" },
          sshPassphrase: { kind: "keep" },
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
    saving({ test_connection: () => connected() });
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
    saving({ test_connection: () => connected({ tlsVersion: null, tlsCipher: null }) });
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
    expect(useConnectionsStore.getState().pendingKeyTokens.clientKey).toBe("f".repeat(32));
    expect(argsOf(invoke, "choose_client_key")).toEqual([
      { title: "Choose the private key of the client certificate", filterName: "PEM files" },
    ]);

    await click("Cancel");

    expect(argsOf(invoke, "discard_client_key")).toEqual([{ token: "f".repeat(32) }]);
    expect(useConnectionsStore.getState().pendingKeyTokens.clientKey).toBeNull();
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
    expect(useConnectionsStore.getState().pendingKeyTokens.clientKey).toBeNull();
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

describe("the SSH tunnel", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  const SSH_KEY_TOKEN = "e".repeat(32);
  const HOST_KEY_TOKEN = "d".repeat(32);
  const PROMPT = {
    token: HOST_KEY_TOKEN,
    server: "[bastion.example.test]:2222",
    keyType: "ssh-ed25519",
    fingerprint: "SHA256:gF5dMhxxtZyI2E8nS/wD+kBRuhzD2Nedi/KjswNQU8c",
    knownTypes: [],
  };

  function useTunnel() {
    fireEvent.click(field("Connect through an SSH server."));
  }

  function fillTunnel() {
    type("SSH host", " bastion.example.test ");
    type("SSH port", "2222");
    type("SSH user", "ops");
  }

  function hostKeyDialog(): HTMLElement {
    return screen.getByRole("dialog", { name: "Unknown SSH host key" });
  }

  it("saves a tunnel with a password login", async () => {
    saving();
    openNew();
    fillRequired();
    expect(within(dialog()).queryByLabelText("SSH host")).toBeNull();

    useTunnel();
    expect(field("SSH port").value).toBe("22");
    expect(
      within(dialog()).getByText(
        "Through the tunnel: the host as the SSH server reaches it, such as 127.0.0.1.",
      ),
    ).toBeTruthy();
    fillTunnel();
    type("SSH password", "N0ila-ssh-pass");
    await click("Save");

    expect(argsOf(invoke, "create_connection")[0]).toMatchObject({
      draft: {
        settings: {
          host: "db.example.test",
          ssh: { host: "bastion.example.test", port: 2222, user: "ops", auth: "password" },
        },
        sshPassword: { kind: "set", value: "N0ila-ssh-pass" },
        sshKey: { kind: "keep" },
        sshPassphrase: { kind: "keep" },
      },
    });
  });

  it("shows what the tunnel is missing and sends nothing", async () => {
    saving();
    openNew();
    fillRequired();
    useTunnel();
    type("SSH port", "0");

    await click("Save");

    expect(within(dialog()).getByText("Enter the SSH host.")).toBeTruthy();
    expect(within(dialog()).getByText("Enter a port from 1 to 65535.")).toBeTruthy();
    expect(within(dialog()).getByText("Enter the SSH user name.")).toBeTruthy();
    expect(within(dialog()).getByText("Enter the SSH password.")).toBeTruthy();
    expect(document.activeElement).toBe(field("SSH host"));

    fillTunnel();
    fireEvent.change(field("Log in with"), { target: { value: "privateKey" } });
    await click("Save");
    expect(within(dialog()).getByText("Choose the private key.")).toBeTruthy();
    expect(commandsCalled(invoke)).not.toContain("create_connection");
  });

  it("sends a chosen key only as its token, with the passphrase of an encrypted key", async () => {
    saving({
      choose_ssh_key: () => ({ token: SSH_KEY_TOKEN, fileName: "id_ed25519", encrypted: true }),
    });
    openNew();
    fillRequired();
    useTunnel();
    fillTunnel();
    // A password typed before switching to a key is not sent: Rust would refuse a secret that the login does not use.
    type("SSH password", "N0ila-ssh-pass");
    fireEvent.change(field("Log in with"), { target: { value: "privateKey" } });
    expect(within(dialog()).getByText("Only for an encrypted key.")).toBeTruthy();

    await click("Choose… Private key");
    expect(argsOf(invoke, "choose_ssh_key")).toEqual([
      { title: "Choose the private key for the SSH server" },
    ]);
    expect(within(dialog()).getByText("id_ed25519")).toBeTruthy();
    expect(within(dialog()).getByText("This key is encrypted: enter its passphrase.")).toBeTruthy();
    expect(useConnectionsStore.getState().pendingKeyTokens.sshKey).toBe(SSH_KEY_TOKEN);
    type("Passphrase", "N0ila-ssh-phrase");
    await click("Save");

    expect(argsOf(invoke, "create_connection")[0]).toMatchObject({
      draft: {
        settings: { ssh: { auth: "privateKey" } },
        sshPassword: { kind: "keep" },
        sshKey: { kind: "set", token: SSH_KEY_TOKEN },
        sshPassphrase: { kind: "set", value: "N0ila-ssh-phrase" },
      },
    });
    expect(commandsCalled(invoke)).not.toContain("discard_client_key");
    expect(useConnectionsStore.getState().pendingKeyTokens.sshKey).toBeNull();
  });

  it("removes a saved passphrase when a key without one replaces the key", async () => {
    const saved = savedConnection(
      "5",
      "Orders",
      { ssh: { host: "bastion.example.test", port: 22, user: "ops", auth: "privateKey" } },
      { hasSshKey: true, hasSshPassphrase: true },
    );
    saving({
      choose_ssh_key: () => ({ token: SSH_KEY_TOKEN, fileName: "id_rsa", encrypted: false }),
    });
    openExisting(saved);
    expect(within(dialog()).getByText("A key is saved.")).toBeTruthy();
    expect(within(dialog()).getByText("A passphrase is saved.")).toBeTruthy();

    await click("Choose… Private key");
    expect(
      within(dialog()).getByText("This key is not encrypted, so it needs no passphrase."),
    ).toBeTruthy();
    expect(within(dialog()).queryByText("A passphrase is saved.")).toBeNull();
    await click("Save");

    expect(argsOf(invoke, "update_connection")[0]).toMatchObject({
      draft: {
        sshKey: { kind: "set", token: SSH_KEY_TOKEN },
        sshPassphrase: { kind: "clear" },
      },
    });
  });

  const WITH_SSH_PASSWORD = savedConnection(
    "5",
    "Orders",
    { ssh: { host: "bastion.example.test", port: 22, user: "ops", auth: "password" } },
    { hasSshPassword: true },
  );

  it("keeps a saved SSH password, does not offer to remove it, and never shows it", async () => {
    saving();
    openExisting(WITH_SSH_PASSWORD);

    expect(field("Connect through an SSH server.").checked).toBe(true);
    expect(field("SSH host").value).toBe("bastion.example.test");
    expect(within(dialog()).getByText("A password is saved.")).toBeTruthy();
    expect(within(dialog()).queryByRole("button", { name: "Remove SSH password" })).toBeNull();
    await click("Save");

    expect(argsOf(invoke, "update_connection")[0]).toMatchObject({
      draft: { sshPassword: { kind: "keep" } },
    });
  });

  it("changes a saved SSH password", async () => {
    saving();
    openExisting(WITH_SSH_PASSWORD);

    await click("Change SSH password");
    type("SSH password", "N0ila-ssh-new");
    await click("Save");

    expect(argsOf(invoke, "update_connection")[0]).toMatchObject({
      draft: { sshPassword: { kind: "set", value: "N0ila-ssh-new" } },
    });
  });

  it("sends no tunnel and no SSH secret when the tunnel is turned off", async () => {
    saving();
    openExisting(WITH_SSH_PASSWORD);

    useTunnel();
    await click("Save");

    expect(argsOf(invoke, "update_connection")[0]).toMatchObject({
      draft: {
        settings: { ssh: null },
        sshPassword: { kind: "keep" },
        sshKey: { kind: "keep" },
        sshPassphrase: { kind: "keep" },
      },
    });
  });

  it("discards a key that was chosen and then not used, on save and on cancel", async () => {
    saving({
      choose_ssh_key: () => ({ token: SSH_KEY_TOKEN, fileName: "id_ed25519", encrypted: false }),
    });
    openNew();
    fillRequired();
    useTunnel();
    fillTunnel();
    fireEvent.change(field("Log in with"), { target: { value: "privateKey" } });
    await click("Choose… Private key");
    fireEvent.change(field("Log in with"), { target: { value: "password" } });
    type("SSH password", "N0ila-ssh-pass");

    await click("Save");

    expect(argsOf(invoke, "create_connection")[0]).toMatchObject({
      draft: { sshKey: { kind: "keep" }, sshPassword: { kind: "set" } },
    });
    expect(argsOf(invoke, "discard_client_key")).toEqual([{ token: SSH_KEY_TOKEN }]);
    expect(useConnectionsStore.getState().pendingKeyTokens.sshKey).toBeNull();
  });

  it("discards a chosen SSH key when the dialog is cancelled", async () => {
    saving({
      choose_ssh_key: () => ({ token: SSH_KEY_TOKEN, fileName: "id_ed25519", encrypted: false }),
    });
    openNew();
    useTunnel();
    fireEvent.change(field("Log in with"), { target: { value: "privateKey" } });
    await click("Choose… Private key");

    await click("Cancel");

    expect(argsOf(invoke, "discard_client_key")).toEqual([{ token: SSH_KEY_TOKEN }]);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("shows an unknown host key, trusts it, and tests again through the tunnel", async () => {
    let trusted = false;
    saving({
      test_connection: () =>
        trusted
          ? connected({
              ssh: {
                server: "[bastion.example.test]:2222",
                keyType: "ssh-ed25519",
                fingerprint: PROMPT.fingerprint,
              },
            })
          : { kind: "unknownHostKey", prompt: PROMPT },
      trust_ssh_host_key: () => {
        trusted = true;
        return null;
      },
    });
    openNew();
    fillRequired();
    useTunnel();
    fillTunnel();
    type("SSH password", "N0ila-ssh-pass");

    await click("Test connection");

    const prompt = await screen.findByRole("dialog", { name: "Unknown SSH host key" });
    expect(prompt.textContent).toContain("[bastion.example.test]:2222");
    expect(prompt.textContent).toContain("ssh-ed25519");
    expect(prompt.textContent).toContain(PROMPT.fingerprint);
    expect(within(prompt).queryByRole("note")).toBeNull();
    // The safe choice is the first control, which showModal() focuses (jsdom does not model that).
    expect(within(prompt).getAllByRole("button")[0]?.textContent).toBe("Cancel");
    await act(async () => {
      fireEvent.click(within(prompt).getByRole("button", { name: "Trust and connect" }));
      await Promise.resolve();
    });

    const status = await within(dialog()).findByText(/^Through the SSH server/);
    expect(status.textContent).toBe(
      `Through the SSH server [bastion.example.test]:2222, host key ssh-ed25519 ${PROMPT.fingerprint}.`,
    );
    expect(argsOf(invoke, "trust_ssh_host_key")).toEqual([{ token: HOST_KEY_TOKEN }]);
    expect(argsOf(invoke, "test_connection")).toHaveLength(2);
    expect(screen.queryByRole("dialog", { name: "Unknown SSH host key" })).toBeNull();
  });

  it("does not connect when the host key is not trusted", async () => {
    saving({ test_connection: () => ({ kind: "unknownHostKey", prompt: PROMPT }) });
    openNew();
    fillRequired();
    useTunnel();
    fillTunnel();
    type("SSH password", "N0ila-ssh-pass");

    await click("Test connection");
    await act(async () => {
      fireEvent.click(within(hostKeyDialog()).getByRole("button", { name: "Cancel" }));
      await Promise.resolve();
    });

    expect((await within(dialog()).findByRole("status")).textContent).toBe(
      "The SSH server's host key was not trusted, so Noila did not connect.",
    );
    expect(commandsCalled(invoke)).not.toContain("trust_ssh_host_key");
    expect(argsOf(invoke, "test_connection")).toHaveLength(1);
  });

  it("warns when the server is known with another type of key, and shows a failed trust", async () => {
    saving({
      test_connection: () => ({
        kind: "unknownHostKey",
        prompt: { ...PROMPT, knownTypes: ["ssh-rsa"] },
      }),
      trust_ssh_host_key: () => {
        throw commandError(
          "SSH_KNOWN_HOSTS_FAILED",
          "the known_hosts file C:\\app\\known_hosts could not be written: access denied",
        );
      },
    });
    openNew();
    fillRequired();
    useTunnel();
    fillTunnel();
    type("SSH password", "N0ila-ssh-pass");

    await click("Test connection");
    expect(within(hostKeyDialog()).getByRole("note").textContent).toBe(
      "Noila knows another type of key for this server (ssh-rsa). The server may have changed its keys: ask its administrator.",
    );
    await act(async () => {
      fireEvent.click(within(hostKeyDialog()).getByRole("button", { name: "Trust and connect" }));
      await Promise.resolve();
    });

    const alert = await within(hostKeyDialog()).findByRole("alert");
    expect(alert.textContent).toContain("The known_hosts file could not be used.");
    expect(argsOf(invoke, "test_connection")).toHaveLength(1);
  });

  it("warns clearly about a changed host key", async () => {
    saving({
      test_connection: () => {
        throw commandError(
          "SSH_HOST_KEY_CHANGED",
          "the host key of bastion.example.test has changed: it is now ssh-ed25519 SHA256:abc, but /home/me/.ssh/known_hosts:3 records another key of that type",
        );
      },
    });
    openNew();
    fillRequired();
    useTunnel();
    fillTunnel();
    type("SSH password", "N0ila-ssh-pass");

    await click("Test connection");

    const alert = await within(dialog()).findByRole("alert");
    expect(alert.textContent).toContain(
      "Warning: the SSH server's host key has changed. Someone may be intercepting the connection, so Noila did not connect.",
    );
    expect(alert.textContent).toContain("/home/me/.ssh/known_hosts:3");
    expect(screen.queryByRole("dialog", { name: "Unknown SSH host key" })).toBeNull();
  });
});
