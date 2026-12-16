import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", async () => ({
  invoke,
  isTauri: () => false,
  Channel: (await import("../test/channel")).FakeChannel,
}));

import { App } from "../App";
import { LOCAL, ORDERS, STAGING } from "../connections/test-data";
import { resultEvents, streams } from "../test/channel";
import { argsOf, commandError, commandsCalled, type Handler, respond } from "../test/ipc";
import { useTabsStore } from "../workspace/tabs-store";
import { useTreeStore } from "./tree-store";

const SERVER = { server: "MySQL", version: "8.4.3", sessionTimeZone: "SYSTEM" };
const DATABASES = [
  { name: "information_schema", system: true },
  { name: "noila_fixture", system: false },
  { name: "shop", system: false },
  { name: "mysql", system: true },
];
const SHOP: Record<string, string[]> = {
  table: ["customers", "orders"],
  view: ["active_customers"],
  procedure: ["customer_count"],
  function: [],
  trigger: [],
  event: [],
};

/** The commands of an app with LOCAL and ORDERS saved, whose servers answer with the lists above. */
function handlers(overrides: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    list_connections: () => ({ groups: [STAGING], connections: [LOCAL, ORDERS] }),
    get_secret_store_status: () => ({ kind: "osStore" }),
    get_update_settings: () => ({ checkAutomatically: false }),
    open_connection: () => ({ kind: "opened", server: SERVER }),
    close_connection: () => null,
    list_databases: () => DATABASES,
    list_objects: ({ database, kind }) => (database === "shop" ? (SHOP[kind as string] ?? []) : []),
    describe_table: () => ({
      columns: [
        {
          name: "id",
          dataType: "int unsigned",
          nullable: false,
          default: null,
          autoIncrement: true,
          generated: false,
        },
      ],
      indexes: [],
      foreignKeys: [],
    }),
    get_ddl: ({ name }) => `CREATE TABLE \`${name as string}\` (\n  \`id\` int\n)`,
    open_tab_session: () => ({ kind: "opened", sessionId: "tab-session-1", server: SERVER }),
    close_tab_session: () => null,
    browse_table: streams(
      resultEvents([{ name: "id", typeName: "INT UNSIGNED" }], [[1], [2]], false),
    ),
    acknowledge_rows: () => null,
    ...overrides,
  };
}

function tree() {
  return screen.getByRole("tree", { name: "Connections and their objects" });
}

function row(name: string | RegExp): HTMLElement {
  return within(tree()).getByRole("treeitem", {
    name: typeof name === "string" ? new RegExp(`^${name}`) : name,
  });
}

function rows(): string[] {
  return within(tree())
    .getAllByRole("treeitem")
    .map((item) => `${item.getAttribute("aria-level") ?? "?"} ${item.textContent}`);
}

async function renderApp(overrides: Record<string, Handler> = {}) {
  respond(invoke, handlers(overrides));
  render(<App />);
  await screen.findByRole("tree", { name: "Connections and their objects" });
}

/** Presses a key on a row, then lets the commands it starts answer. */
async function press(target: HTMLElement, key: string, init: Partial<KeyboardEventInit> = {}) {
  await act(async () => {
    fireEvent.keyDown(target, { key, ...init });
    await Promise.resolve();
  });
}

async function expandLocal() {
  await press(row("Local"), "Enter");
  await screen.findByRole("treeitem", { name: /^shop/ });
}

async function expandShopTables() {
  await expandLocal();
  fireEvent.click(row("shop"));
  fireEvent.click(row("Tables"));
  await screen.findByRole("treeitem", { name: /^customers/ });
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

describe("the object tree", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("opens a connection when it is expanded and lists its databases, the server's own last", async () => {
    await renderApp();
    await expandLocal();

    expect(argsOf(invoke, "open_connection")).toEqual([{ id: LOCAL.id }]);
    expect(argsOf(invoke, "list_databases")).toEqual([{ connectionId: LOCAL.id }]);
    expect(rows().slice(-5)).toEqual([
      "1 Localconnected",
      "2 noila_fixture",
      "2 shop",
      "2 information_schemasystem database",
      "2 mysqlsystem database",
    ]);
    expect(row("Local").getAttribute("aria-expanded")).toBe("true");
    expect(row("shop").getAttribute("aria-setsize")).toBe("4");

    // Collapsing keeps the connection open; expanding again lists from what was loaded.
    await press(row("Local"), "Enter");
    expect(screen.queryByRole("treeitem", { name: /^shop/ })).toBeNull();
    await press(row("Local"), "Enter");
    expect(row("shop")).toBeTruthy();
    expect(argsOf(invoke, "open_connection")).toHaveLength(1);
    expect(argsOf(invoke, "list_databases")).toHaveLength(1);
  });

  it("shows a folder for each kind and lists a folder's objects when it is first expanded", async () => {
    await renderApp();
    await expandLocal();
    fireEvent.click(row("shop"));

    expect(
      within(tree())
        .getAllByRole("treeitem", { name: /^(Tables|Views|Procedures|Functions|Triggers|Events)/ })
        .map((item) => item.textContent),
    ).toEqual(["Tables", "Views", "Procedures", "Functions", "Triggers", "Events"]);
    expect(commandsCalled(invoke)).not.toContain("list_objects");

    fireEvent.click(row("Tables"));
    await screen.findByRole("treeitem", { name: /^customers/ });
    expect(argsOf(invoke, "list_objects")).toEqual([
      { connectionId: LOCAL.id, database: "shop", kind: "table" },
    ]);
    expect(row("Tables").textContent).toBe("Tables2");
    expect(row("customers").getAttribute("aria-level")).toBe("4");

    fireEvent.click(row("Triggers"));
    expect(await screen.findByRole("treeitem", { name: "None" })).toBeTruthy();
    expect(row("Triggers").textContent).toBe("Triggers0");
  });

  it("moves with the arrow keys, Home and End, as the tree pattern does", async () => {
    await renderApp();
    await expandLocal();
    const local = row("Local");
    local.focus();

    await press(local, "ArrowRight");
    expect(document.activeElement).toBe(row("noila_fixture"));
    await press(row("noila_fixture"), "ArrowDown");
    expect(document.activeElement).toBe(row("shop"));
    await press(row("shop"), "ArrowRight");
    expect(row("shop").getAttribute("aria-expanded")).toBe("true");
    await press(row("shop"), "ArrowRight");
    expect(document.activeElement).toBe(row("Tables"));
    await press(row("Tables"), "ArrowLeft");
    expect(document.activeElement).toBe(row("shop"));
    await press(row("shop"), "ArrowLeft");
    expect(row("shop").getAttribute("aria-expanded")).toBe("false");
    await press(row("shop"), "ArrowUp");
    expect(document.activeElement).toBe(row("noila_fixture"));
    await press(row("noila_fixture"), "Home");
    expect(document.activeElement).toBe(row("Staging"));
    await press(row("Staging"), "End");
    expect(document.activeElement).toBe(row("mysql"));
    // Only the focused row is in the tab order.
    expect(
      within(tree())
        .getAllByRole("treeitem")
        .filter((item) => item.tabIndex === 0),
    ).toEqual([row("mysql")]);
  });

  it("shows a failed connection in the tree and tries again with Enter", async () => {
    let attempts = 0;
    await renderApp({
      open_connection: () => {
        attempts += 1;
        if (attempts === 1) {
          throw commandError("DB_UNREACHABLE", "could not connect to db.example.test:3306", {});
        }
        return { kind: "opened", server: SERVER };
      },
    });
    await press(row("Local"), "Enter");

    const failed = await screen.findByRole("treeitem", {
      name: /^The server could not be reached/,
    });
    expect(failed.getAttribute("aria-level")).toBe("2");
    expect(failed.getAttribute("title")).toBe("could not connect to db.example.test:3306");
    expect(commandsCalled(invoke)).not.toContain("list_databases");

    await press(failed, "Enter");
    expect(await screen.findByRole("treeitem", { name: /^shop/ })).toBeTruthy();
    expect(attempts).toBe(2);
  });

  it("asks about an unknown SSH host key, and connects once it is trusted", async () => {
    let trusted = false;
    await renderApp({
      open_connection: () =>
        trusted
          ? { kind: "opened", server: SERVER }
          : {
              kind: "unknownHostKey",
              prompt: {
                token: "t1",
                server: "ssh.example.test:22",
                keyType: "ssh-ed25519",
                fingerprint: "SHA256:abc",
                knownTypes: [],
              },
            },
      trust_ssh_host_key: () => {
        trusted = true;
        return null;
      },
    });
    await press(row("Local"), "Enter");

    const dialog = await screen.findByRole("dialog");
    expect(dialog.textContent).toContain("SHA256:abc");
    await act(async () => {
      fireEvent.click(within(dialog).getByRole("button", { name: /trust/i }));
      await Promise.resolve();
    });
    expect(await screen.findByRole("treeitem", { name: /^shop/ })).toBeTruthy();
    expect(argsOf(invoke, "trust_ssh_host_key")).toEqual([{ token: "t1" }]);
    expect(argsOf(invoke, "open_connection")).toHaveLength(2);
  });

  it("leaves the connection closed when the host key is not trusted", async () => {
    await renderApp({
      open_connection: () => ({
        kind: "unknownHostKey",
        prompt: {
          token: "t1",
          server: "ssh.example.test:22",
          keyType: "ssh-ed25519",
          fingerprint: "SHA256:abc",
          knownTypes: [],
        },
      }),
    });
    await press(row("Local"), "Enter");
    const dialog = await screen.findByRole("dialog");
    await act(async () => {
      fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
      await Promise.resolve();
    });

    await waitFor(() => {
      expect(row("Local").getAttribute("aria-expanded")).toBe("false");
    });
    expect(useTreeStore.getState().connections[LOCAL.id]).toBeUndefined();
    expect(commandsCalled(invoke)).not.toContain("list_databases");
  });

  it("refreshes a folder with F5, and a connection's databases and expanded folders from its menu", async () => {
    let tables = ["customers", "orders"];
    await renderApp({
      list_objects: ({ database, kind }) =>
        database === "shop" && kind === "table" ? tables : (SHOP[kind as string] ?? []),
    });
    await expandShopTables();

    tables = ["customers", "orders", "returns"];
    await press(row("Tables"), "F5");
    expect(await screen.findByRole("treeitem", { name: /^returns/ })).toBeTruthy();

    tables = ["customers"];
    await openMenu(row("Local"));
    await choose("Refresh");
    await waitFor(() => {
      expect(screen.queryByRole("treeitem", { name: /^orders/ })).toBeNull();
    });
    expect(argsOf(invoke, "list_databases")).toHaveLength(2);
    expect(argsOf(invoke, "list_objects")).toHaveLength(3);
    // Still expanded where it was.
    expect(row("shop").getAttribute("aria-expanded")).toBe("true");
    expect(row("Tables").getAttribute("aria-expanded")).toBe("true");
  });

  it("filters the loaded databases and objects by name, and clears the filter with Escape", async () => {
    await renderApp();
    await expandShopTables();
    const filter = screen.getByRole("textbox", { name: "Filter databases and objects" });

    fireEvent.change(filter, { target: { value: "CUST" } });
    expect(rows().slice(-4)).toEqual(["1 Localconnected", "2 shop", "3 Tables1", "4 customers"]);
    // A database whose name matches keeps all of its content.
    fireEvent.change(filter, { target: { value: "sho" } });
    expect(row("Tables").textContent).toBe("Tables2");
    expect(row("orders")).toBeTruthy();
    expect(screen.queryByRole("treeitem", { name: /^noila_fixture/ })).toBeNull();
    // Connections stay; nothing that matches is said so.
    fireEvent.change(filter, { target: { value: "nothing like it" } });
    expect(row("Local")).toBeTruthy();
    expect(row("Nothing matches the filter")).toBeTruthy();

    fireEvent.keyDown(filter, { key: "Escape" });
    expect((filter as HTMLInputElement).value).toBe("");
    expect(row("noila_fixture")).toBeTruthy();
  });

  it("opens a table's rows and its structure, shows its DDL and copies its name from the menu", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    await renderApp();
    await expandShopTables();

    await openMenu(row("customers"));
    await choose("Open");
    const data = await screen.findByRole("tabpanel");
    expect(within(data).getByRole("heading", { name: "customers" })).toBeTruthy();
    expect(await within(data).findByRole("region", { name: "The rows of customers" })).toBeTruthy();
    expect(
      within(data)
        .getAllByRole("gridcell")
        .map((cell) => cell.textContent),
    ).toEqual(["1", "2"]);
    expect(argsOf(invoke, "open_tab_session")).toEqual([{ connectionId: LOCAL.id }]);
    expect(argsOf(invoke, "browse_table")[0]).toMatchObject({
      sessionId: "tab-session-1",
      database: "shop",
      name: "customers",
      request: {
        filters: [],
        matchAny: false,
        condition: null,
        order: [],
        pageSize: 1_000,
        offset: 0,
      },
    });
    expect(screen.getByRole("tab", { name: "customers", selected: true })).toBeTruthy();

    await openMenu(row("customers"));
    await choose("Show structure");
    const structure = await screen.findByRole("tabpanel");
    expect(await within(structure).findByText("int unsigned")).toBeTruthy();
    expect(argsOf(invoke, "describe_table")).toEqual([
      { connectionId: LOCAL.id, database: "shop", name: "customers" },
    ]);
    expect(screen.getByRole("tab", { name: "customers structure", selected: true })).toBeTruthy();

    await openMenu(row("customers"));
    await choose("Show DDL");
    expect(screen.getByRole("tab", { name: "customers DDL", selected: true })).toBeTruthy();
    expect(argsOf(invoke, "get_ddl")).toEqual([
      { connectionId: LOCAL.id, database: "shop", kind: "table", name: "customers" },
    ]);

    await openMenu(row("orders"));
    await choose("Copy name");
    expect(writeText).toHaveBeenCalledWith("orders");
    await press(row("customers"), "c", { ctrlKey: true });
    expect(writeText).toHaveBeenLastCalledWith("customers");
  });

  it("opens a table's rows with Enter or a double click, and a procedure's DDL", async () => {
    await renderApp();
    await expandShopTables();

    await press(row("orders"), "Enter");
    expect(screen.getByRole("tab", { name: "orders", selected: true })).toBeTruthy();
    fireEvent.click(row("Procedures"));
    await screen.findByRole("treeitem", { name: /^customer_count/ });
    fireEvent.doubleClick(row("customer_count"));
    expect(screen.getByRole("tab", { name: "customer_count DDL", selected: true })).toBeTruthy();

    // Opening the same object again selects its tab.
    await press(row("orders"), "Enter");
    expect(useTabsStore.getState().tabs).toHaveLength(2);
    expect(screen.getByRole("tab", { name: "orders", selected: true })).toBeTruthy();

    // A procedure has no rows or structure to open.
    await openMenu(row("customer_count"));
    expect(screen.queryByRole("menuitem", { name: "Open" })).toBeNull();
    expect(screen.queryByRole("menuitem", { name: "Show structure" })).toBeNull();
    expect(screen.getByRole("menuitem", { name: "Show DDL" })).toBeTruthy();
  });

  it("disconnects from the menu and forgets what it loaded", async () => {
    await renderApp();
    await expandShopTables();

    await openMenu(row("Local"));
    await choose("Disconnect");

    expect(argsOf(invoke, "close_connection")).toEqual([{ id: LOCAL.id }]);
    expect(row("Local").getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByRole("treeitem", { name: /^shop/ })).toBeNull();
    expect(useTreeStore.getState().objects).toEqual({});

    // Expanding again opens it again.
    await expandLocal();
    expect(argsOf(invoke, "open_connection")).toHaveLength(2);
  });

  it("opens the connection again when Rust no longer has its session", async () => {
    let lists = 0;
    await renderApp({
      list_objects: ({ kind }) => {
        lists += 1;
        if (lists === 2) {
          throw commandError("CONNECTION_NOT_OPEN", "The connection is not open. Open it again.");
        }
        return SHOP[kind as string] ?? [];
      },
    });
    await expandShopTables();

    await press(row("Tables"), "F5");
    await waitFor(() => {
      expect(argsOf(invoke, "open_connection")).toHaveLength(2);
    });
    expect(await screen.findByRole("treeitem", { name: /^customers/ })).toBeTruthy();
    expect(lists).toBe(3);
  });

  it("marks a lost connection, runs nothing again, and reconnects only when the user asks", async () => {
    let lost = false;
    await renderApp({
      list_objects: ({ database, kind }) => {
        if (lost) {
          throw commandError(
            "CONNECTION_LOST",
            "the connection to the server was lost: the server closed the connection",
          );
        }
        return database === "shop" ? (SHOP[kind as string] ?? []) : [];
      },
      reconnect_connection: () => {
        lost = false;
        return { kind: "opened", server: SERVER };
      },
    });
    await expandShopTables();
    lost = true;

    await press(row("Tables"), "F5");
    const status = await screen.findByRole("treeitem", { name: /^Connection lost/ });
    expect(status.getAttribute("aria-level")).toBe("2");
    expect(status.getAttribute("title")).toBe(
      "the connection to the server was lost: the server closed the connection",
    );
    expect(row("Local").textContent).toContain("connection lost");
    expect(screen.queryByRole("treeitem", { name: /^shop/ })).toBeNull();
    expect(useTreeStore.getState().connections[LOCAL.id]?.kind).toBe("lost");

    // Nothing runs again by itself, and expanding the connection again does not open it (MASTER.md §7.2).
    const called = commandsCalled(invoke).length;
    await press(row("Local"), "Enter");
    await press(row("Local"), "Enter");
    expect(screen.getByRole("treeitem", { name: /^Connection lost/ })).toBeTruthy();
    expect(commandsCalled(invoke)).toHaveLength(called);
    expect(argsOf(invoke, "open_connection")).toHaveLength(1);

    // Enter on the status row reconnects, then loads the databases and the expanded folder again.
    await press(screen.getByRole("treeitem", { name: /^Connection lost/ }), "Enter");
    expect(await screen.findByRole("treeitem", { name: /^customers/ })).toBeTruthy();
    expect(argsOf(invoke, "reconnect_connection")).toEqual([{ id: LOCAL.id }]);
    expect(commandsCalled(invoke).slice(called)).toEqual([
      "reconnect_connection",
      "list_databases",
      "list_objects",
    ]);
    expect(row("Local").textContent).toContain("connected");
    expect(argsOf(invoke, "open_connection")).toHaveLength(1);
  });

  it("keeps a connection lost when reconnecting fails or its host key is not trusted, and reconnects from the menu or with F5", async () => {
    let lists = 0;
    let reconnects = 0;
    await renderApp({
      list_databases: () => {
        lists += 1;
        if (lists === 2) {
          throw commandError("CONNECTION_LOST", "The server did not answer within 60 seconds.");
        }
        return DATABASES;
      },
      reconnect_connection: () => {
        reconnects += 1;
        if (reconnects === 1) {
          throw commandError("DB_UNREACHABLE", "could not reach 127.0.0.1:3306");
        }
        if (reconnects === 2) {
          return {
            kind: "unknownHostKey",
            prompt: {
              token: "t1",
              server: "ssh.example.test:22",
              keyType: "ssh-ed25519",
              fingerprint: "SHA256:abc",
              knownTypes: [],
            },
          };
        }
        return { kind: "opened", server: SERVER };
      },
    });
    await expandLocal();
    await openMenu(row("Local"));
    await choose("Refresh");
    await screen.findByRole("treeitem", { name: /^Connection lost/ });

    // F5 on a lost connection reconnects; this attempt fails, and the connection stays lost with the new reason.
    await press(row("Local"), "F5");
    await waitFor(() => {
      expect(screen.getByRole("treeitem", { name: /^Connection lost/ }).getAttribute("title")).toBe(
        "could not reach 127.0.0.1:3306",
      );
    });
    expect(useTreeStore.getState().connections[LOCAL.id]).toEqual({
      kind: "lost",
      failure: { code: "DB_UNREACHABLE", message: "could not reach 127.0.0.1:3306" },
    });

    // The SSH tunnel had to open again, and the user does not trust its new host key.
    await openMenu(row("Local"));
    expect(screen.getByRole("menuitem", { name: "Disconnect" })).toBeTruthy();
    expect(screen.queryByRole("menuitem", { name: "Refresh" })).toBeNull();
    await choose("Reconnect");
    const dialog = await screen.findByRole("dialog");
    await act(async () => {
      fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
      await Promise.resolve();
    });
    await waitFor(() => {
      expect(useTreeStore.getState().connections[LOCAL.id]?.kind).toBe("lost");
    });
    expect(lists).toBe(2);

    await openMenu(row("Local"));
    await choose("Reconnect");
    expect(await screen.findByRole("treeitem", { name: /^shop/ })).toBeTruthy();
    expect(reconnects).toBe(3);
    expect(lists).toBe(3);
  });

  it("keeps only the answer to the latest load of a folder", async () => {
    const answers: ((names: string[]) => void)[] = [];
    await renderApp({
      list_objects: () =>
        new Promise<string[]>((resolve) => {
          answers.push(resolve);
        }),
    });
    await expandLocal();
    fireEvent.click(row("shop"));
    fireEvent.click(row("Tables"));
    await waitFor(() => {
      expect(answers).toHaveLength(1);
    });
    await press(row("Tables"), "F5");
    await waitFor(() => {
      expect(answers).toHaveLength(2);
    });

    await act(async () => {
      answers[1]?.(["new_table"]);
      await Promise.resolve();
    });
    await act(async () => {
      answers[0]?.(["old_table"]);
      await Promise.resolve();
    });
    expect(row("new_table")).toBeTruthy();
    expect(screen.queryByRole("treeitem", { name: /^old_table/ })).toBeNull();
  });
});
