import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { useConnectionsStore } from "../connections/connection-store";
import { ANALYTICS, LOCAL, ORDERS, REPORTS, STAGING } from "../connections/test-data";
import { Sidebar } from "../shell/Sidebar";
import { argsOf, commandError, commandsCalled, respond } from "../test/ipc";

const FULL_LIST = { groups: [ANALYTICS, STAGING], connections: [LOCAL, ORDERS, REPORTS] };

function tree() {
  return screen.getByRole("tree", { name: "Connections and their objects" });
}

async function renderSidebar() {
  render(<Sidebar />);
  await screen.findByRole("tree", { name: "Connections and their objects" });
}

function row(name: string): HTMLElement {
  return screen.getByRole("treeitem", { name: new RegExp(`^${name}`) });
}

/** Each row's level and text. */
function rows(): string[] {
  return within(tree())
    .getAllByRole("treeitem")
    .map((item) => `${item.getAttribute("aria-level") ?? "?"} ${item.textContent}`);
}

async function openMenu(target: HTMLElement) {
  fireEvent.contextMenu(target);
  await screen.findByRole("menu");
}

async function choose(item: string) {
  await act(async () => {
    fireEvent.click(screen.getByRole("menuitem", { name: item }));
    await Promise.resolve();
  });
}

describe("the saved connections in the tree", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("shows groups with their connections, then the others, with color and production marks", async () => {
    respond(invoke, { list_connections: () => FULL_LIST });
    await renderSidebar();

    expect(rows()).toEqual([
      "1 Analytics",
      "1 Staging",
      "2 OrdersPRODProduction connection",
      "2 Reports",
      "1 Local",
    ]);
    expect(row("Staging").getAttribute("aria-setsize")).toBe("3");
    expect(row("Orders").getAttribute("aria-posinset")).toBe("1");
    expect(row("Orders").getAttribute("aria-setsize")).toBe("2");
    expect(row("Orders").querySelector("[data-color]")?.getAttribute("data-color")).toBe("red");
    expect(row("Reports").querySelector("[data-color]")?.getAttribute("data-color")).toBe("teal");
    expect(row("Local").querySelector("[data-color]")).toBeNull();
    expect(within(row("Orders")).getByText("Production connection")).toBeTruthy();
    expect(within(row("Reports")).queryByText("Production connection")).toBeNull();
    // Groups and closed connections can be expanded.
    expect(row("Analytics").getAttribute("aria-expanded")).toBe("true");
    expect(row("Local").getAttribute("aria-expanded")).toBe("false");
  });

  it("collapses and expands a group", async () => {
    respond(invoke, { list_connections: () => FULL_LIST });
    await renderSidebar();
    const header = row("Staging");
    expect(header.getAttribute("aria-expanded")).toBe("true");

    fireEvent.click(header);
    expect(header.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByRole("treeitem", { name: /^Orders/ })).toBeNull();

    fireEvent.click(header);
    expect(row("Orders")).toBeTruthy();
  });

  it("selects a connection when it gets the focus and edits it with F2 or its menu", async () => {
    respond(invoke, { list_connections: () => FULL_LIST });
    await renderSidebar();

    fireEvent.focus(row("Local"));
    expect(row("Local").getAttribute("aria-selected")).toBe("true");
    expect(row("Local").tabIndex).toBe(0);
    expect(row("Orders").getAttribute("aria-selected")).toBe("false");
    expect(row("Orders").tabIndex).toBe(-1);
    expect(useConnectionsStore.getState().selectedId).toBe(LOCAL.id);

    fireEvent.keyDown(row("Local"), { key: "F2" });
    expect(await screen.findByRole("dialog", { name: "Edit connection" })).toBeTruthy();
    expect(useConnectionsStore.getState().editor).toEqual({ kind: "edit", connection: LOCAL });
    act(() => {
      useConnectionsStore.setState({ editor: null });
    });
    await openMenu(row("Orders"));
    await choose("Edit…");
    expect(useConnectionsStore.getState().editor).toEqual({ kind: "edit", connection: ORDERS });
  });

  it("shows the empty state with a button for the first connection", async () => {
    respond(invoke, { list_connections: () => ({ groups: [], connections: [] }) });
    render(<Sidebar />);

    expect(await screen.findByText("No connections yet")).toBeTruthy();
    const buttons = screen.getAllByRole("button", { name: "New connection" });
    expect(buttons).toHaveLength(2);
    fireEvent.click(buttons[1] as HTMLElement);
    expect(screen.getByRole("dialog", { name: "New connection" })).toBeTruthy();
  });

  it("shows a failed load and tries again", async () => {
    let calls = 0;
    respond(invoke, {
      list_connections: () => {
        calls += 1;
        if (calls === 1) {
          throw commandError("STORAGE_FAILED", "The app database could not be used.", {
            detail: "disk I/O error",
          });
        }
        return FULL_LIST;
      },
    });
    render(<Sidebar />);

    const alerts = await screen.findAllByRole("alert");
    expect(alerts[0]?.textContent).toBe("The connections could not be loaded.");
    expect(alerts[1]?.textContent).toContain("The app database could not be used.");

    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByRole("tree", { name: "Connections and their objects" })).toBeTruthy();
  });

  it("clones a connection from its menu, under a name for the copy, and selects the copy", async () => {
    const copy = {
      ...ORDERS,
      id: "c".repeat(32),
      settings: { ...ORDERS.settings, name: "Orders (copy)" },
    };
    let cloned = false;
    respond(invoke, {
      list_connections: () =>
        cloned ? { ...FULL_LIST, connections: [...FULL_LIST.connections, copy] } : FULL_LIST,
      clone_connection: () => {
        cloned = true;
        return copy;
      },
    });
    await renderSidebar();

    await openMenu(row("Orders"));
    await choose("Clone");

    expect(argsOf(invoke, "clone_connection")).toEqual([{ id: ORDERS.id, name: "Orders (copy)" }]);
    await waitFor(() => {
      expect(row("Orders \\(copy\\)").getAttribute("aria-selected")).toBe("true");
    });
  });

  it("shows a failed clone under the list until it is dismissed", async () => {
    respond(invoke, {
      list_connections: () => FULL_LIST,
      clone_connection: () => {
        throw commandError("SECRETS_STORE_LOCKED", "the credential store refused access: locked");
      },
    });
    await renderSidebar();

    await openMenu(row("Local"));
    await choose("Clone");

    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain(
      "The system's credential store is locked. Unlock it and try again.",
    );
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("asks before deleting a connection, then deletes it", async () => {
    let deleted = false;
    respond(invoke, {
      list_connections: () =>
        deleted ? { ...FULL_LIST, connections: [LOCAL, REPORTS] } : FULL_LIST,
      delete_connection: () => {
        deleted = true;
        return null;
      },
    });
    await renderSidebar();

    fireEvent.keyDown(row("Orders"), { key: "Delete" });
    const dialog = screen.getByRole("dialog", { name: "Delete connection" });
    expect(dialog.textContent).toContain(
      "Delete “Orders”? Its saved password and client key are removed too.",
    );
    expect(commandsCalled(invoke)).not.toContain("delete_connection");

    await act(async () => {
      fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
      await Promise.resolve();
    });

    expect(argsOf(invoke, "delete_connection")).toEqual([{ id: ORDERS.id }]);
    await waitFor(() => {
      expect(screen.queryByRole("treeitem", { name: /^Orders/ })).toBeNull();
    });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("keeps the delete dialog open with the error when deleting fails", async () => {
    respond(invoke, {
      list_connections: () => FULL_LIST,
      delete_connection: () => {
        throw commandError("SECRETS_FAILED", "the credential store failed: timeout");
      },
    });
    await renderSidebar();

    await openMenu(row("Local"));
    await choose("Delete…");
    const dialog = screen.getByRole("dialog", { name: "Delete connection" });
    await act(async () => {
      fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
      await Promise.resolve();
    });

    expect((await within(dialog).findByRole("alert")).textContent).toBe(
      "The credential store could not be used. the credential store failed: timeout",
    );
    expect(row("Local")).toBeTruthy();
  });

  it("creates, renames and deletes groups", async () => {
    const groups = [STAGING];
    respond(invoke, {
      list_connections: () => ({ groups: [...groups], connections: [ORDERS] }),
      create_connection_group: ({ name }) => {
        if (name === "staging") {
          throw commandError("GROUP_NAME_TAKEN", 'A group named "staging" already exists.');
        }
        const group = { id: "d".repeat(32), name: name as string };
        groups.push(group);
        return group;
      },
      rename_connection_group: ({ id, name }) => ({ id, name }),
      delete_connection_group: () => null,
    });
    await renderSidebar();

    // New group: a taken name is refused with the message.
    fireEvent.click(screen.getByRole("button", { name: "New group" }));
    const createDialog = screen.getByRole("dialog", { name: "New group" });
    const nameInput = within(createDialog).getByLabelText("Name");
    fireEvent.change(nameInput, { target: { value: " staging " } });
    await act(async () => {
      fireEvent.click(within(createDialog).getByRole("button", { name: "Create" }));
      await Promise.resolve();
    });
    expect((await within(createDialog).findByRole("alert")).textContent).toContain(
      "A group with this name already exists.",
    );
    fireEvent.change(nameInput, { target: { value: "Production" } });
    await act(async () => {
      fireEvent.click(within(createDialog).getByRole("button", { name: "Create" }));
      await Promise.resolve();
    });
    expect(argsOf(invoke, "create_connection_group")).toEqual([
      { name: "staging" },
      { name: "Production" },
    ]);
    expect(await screen.findByRole("treeitem", { name: "Production" })).toBeTruthy();

    // Rename.
    await openMenu(row("Staging"));
    await choose("Rename group…");
    const renameDialog = screen.getByRole("dialog", { name: "Rename group" });
    expect(within(renameDialog).getByLabelText<HTMLInputElement>("Name").value).toBe("Staging");
    fireEvent.change(within(renameDialog).getByLabelText("Name"), { target: { value: "Test" } });
    await act(async () => {
      fireEvent.click(within(renameDialog).getByRole("button", { name: "Rename" }));
      await Promise.resolve();
    });
    expect(argsOf(invoke, "rename_connection_group")).toEqual([{ id: STAGING.id, name: "Test" }]);

    // Delete: asks first, and says the connections stay.
    await openMenu(row("Staging"));
    await choose("Delete group…");
    const deleteDialog = screen.getByRole("dialog", { name: "Delete group" });
    expect(deleteDialog.textContent).toContain("Its connections are kept, outside any group.");
    await act(async () => {
      fireEvent.click(within(deleteDialog).getByRole("button", { name: "Delete group" }));
      await Promise.resolve();
    });
    expect(argsOf(invoke, "delete_connection_group")).toEqual([{ id: STAGING.id }]);
  });

  it("opens the dialog for a new connection in a group from the group's menu", async () => {
    respond(invoke, { list_connections: () => FULL_LIST });
    await renderSidebar();

    await openMenu(row("Staging"));
    await choose("New connection in this group");

    const dialog = screen.getByRole("dialog", { name: "New connection" });
    expect(within(dialog).getByLabelText<HTMLSelectElement>("Group").value).toBe(STAGING.id);
  });
});
