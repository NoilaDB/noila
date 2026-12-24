import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { useConnectionsStore } from "../connections/connection-store";
import { LOCAL } from "../connections/test-data";
import { argsOf, commandError, type Handler, respond } from "../test/ipc";
import {
  closeTab,
  closeTabsOf,
  openTab,
  setUnapplied,
  type TabTarget,
  tabId,
  useTabsStore,
} from "../workspace/tabs-store";
import { Workspace } from "./Workspace";

const CUSTOMERS: TabTarget = {
  connectionId: LOCAL.id,
  database: "noila_meta",
  kind: "table",
  name: "customers",
};
const ACTIVE: TabTarget = { ...CUSTOMERS, kind: "view", name: "active_customers" };
const COUNT: TabTarget = { ...CUSTOMERS, kind: "procedure", name: "customer_count" };

const STRUCTURE = {
  columns: [
    {
      name: "id",
      dataType: "int unsigned",
      nullable: false,
      default: null,
      autoIncrement: true,
      generated: false,
    },
    {
      name: "status",
      dataType: "enum('active','blocked')",
      nullable: false,
      default: { kind: "value", text: "active" },
      autoIncrement: false,
      generated: false,
    },
    {
      name: "note",
      dataType: "varchar(200)",
      nullable: true,
      default: { kind: "null" },
      autoIncrement: false,
      generated: false,
    },
    {
      name: "created_at",
      dataType: "timestamp",
      nullable: false,
      default: { kind: "expression", sql: "CURRENT_TIMESTAMP" },
      autoIncrement: false,
      generated: false,
    },
    {
      name: "email_domain",
      dataType: "varchar(255)",
      nullable: true,
      default: null,
      autoIncrement: false,
      generated: true,
    },
  ],
  indexes: [
    {
      name: "PRIMARY",
      parts: [{ kind: "column", name: "id", prefixLength: null, descending: false }],
      unique: true,
      primary: true,
    },
    {
      name: "customers_name_prefix",
      parts: [{ kind: "column", name: "name", prefixLength: 10, descending: false }],
      unique: false,
      primary: false,
    },
    {
      name: "customers_email_lower",
      parts: [
        { kind: "expression", sql: "lower(`email`)", descending: false },
        { kind: "column", name: "created_at", prefixLength: null, descending: true },
      ],
      unique: true,
      primary: false,
    },
  ],
  foreignKeys: [
    {
      name: "links_text",
      columns: ["text_id"],
      referencedDatabase: "noila_fixture",
      referencedTable: "texts",
      referencedColumns: ["id"],
    },
  ],
};

function handlers(overrides: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    describe_table: ({ name }) =>
      name === "customers"
        ? STRUCTURE
        : { columns: STRUCTURE.columns.slice(0, 1), indexes: [], foreignKeys: [] },
    get_ddl: ({ name }) => `CREATE PROCEDURE \`${name as string}\`()\nBEGIN\n  SELECT 1;\nEND`,
    ...overrides,
  };
}

/** The text of each cell of each body row of a table. */
function cells(table: HTMLElement): string[][] {
  return within(table)
    .getAllByRole("row")
    .slice(1)
    .map((tableRow) =>
      within(tableRow)
        .getAllByRole("cell")
        .map((cell) => cell.textContent),
    );
}

function section(name: string): HTMLElement {
  return screen.getByRole("region", { name });
}

describe("the workspace tabs", () => {
  beforeEach(() => {
    invoke.mockReset();
    useConnectionsStore.setState({ status: { kind: "ready" }, connections: [LOCAL] });
  });

  it("shows a table's columns, indexes and foreign keys", async () => {
    respond(invoke, handlers());
    act(() => {
      openTab("structure", CUSTOMERS);
    });
    render(<Workspace />);

    const panel = screen.getByRole("tabpanel");
    expect(within(panel).getByRole("heading", { name: "customers" })).toBeTruthy();
    expect(within(panel).getByText("Table · noila_meta · Local")).toBeTruthy();
    await within(panel).findByText("int unsigned");
    expect(argsOf(invoke, "describe_table")).toEqual([
      { connectionId: LOCAL.id, database: "noila_meta", name: "customers" },
    ]);
    expect(cells(within(section("Columns")).getByRole("table"))).toEqual([
      ["id", "int unsigned", "No", "", "auto increment"],
      ["status", "enum('active','blocked')", "No", "active", ""],
      ["note", "varchar(200)", "Yes", "NULL", ""],
      ["created_at", "timestamp", "No", "CURRENT_TIMESTAMP (expression)", ""],
      ["email_domain", "varchar(255)", "Yes", "", "generated"],
    ]);
    expect(cells(within(section("Indexes")).getByRole("table"))).toEqual([
      ["PRIMARY", "id", "Primary key"],
      ["customers_name_prefix", "name(10)", "Index"],
      ["customers_email_lower", "(lower(`email`)), created_at DESC", "Unique"],
    ]);
    expect(cells(within(section("Foreign keys")).getByRole("table"))).toEqual([
      ["links_text", "text_id", "noila_fixture.texts (id)"],
    ]);
  });

  it("says None for a view's indexes and foreign keys", async () => {
    respond(invoke, handlers());
    act(() => {
      openTab("structure", ACTIVE);
    });
    render(<Workspace />);

    await screen.findByText("int unsigned");
    expect(within(section("Indexes")).getByText("None")).toBeTruthy();
    expect(within(section("Foreign keys")).getByText("None")).toBeTruthy();
    expect(screen.getByText("View · noila_meta · Local")).toBeTruthy();
  });

  it("shows an object's DDL as selectable text and copies it", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    respond(invoke, handlers());
    act(() => {
      openTab("ddl", COUNT);
    });
    render(<Workspace />);

    const ddl = await screen.findByLabelText("The CREATE statement of customer_count");
    expect(ddl.textContent).toBe("CREATE PROCEDURE `customer_count`()\nBEGIN\n  SELECT 1;\nEND");
    expect(ddl.className).toContain("select-text");
    expect(argsOf(invoke, "get_ddl")).toEqual([
      { connectionId: LOCAL.id, database: "noila_meta", kind: "procedure", name: "customer_count" },
    ]);

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Copy" }));
      await Promise.resolve();
    });
    expect(writeText).toHaveBeenCalledWith(ddl.textContent);
    expect(screen.getByRole("button", { name: "Copied" })).toBeTruthy();
  });

  it("shows a hidden definition's message and loads again with Refresh", async () => {
    let calls = 0;
    respond(
      invoke,
      handlers({
        get_ddl: () => {
          calls += 1;
          if (calls === 1) {
            throw commandError(
              "DB_DEFINITION_HIDDEN",
              "the server does not show the definition of procedure `noila_meta`.`customer_count` to this user",
            );
          }
          return "CREATE PROCEDURE `customer_count`() SELECT 1";
        },
      }),
    );
    act(() => {
      openTab("ddl", COUNT);
    });
    render(<Workspace />);

    expect((await screen.findByRole("alert")).textContent).toContain(
      "The server does not show this object's definition to this user.",
    );
    expect(screen.getByRole("button", { name: "Copy" }).hasAttribute("disabled")).toBe(true);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
      await Promise.resolve();
    });
    expect(
      (await screen.findByLabelText("The CREATE statement of customer_count")).textContent,
    ).toBe("CREATE PROCEDURE `customer_count`() SELECT 1");
  });

  it("offers to reconnect a lost connection, and loads the tab again only after the user's click", async () => {
    let lost = true;
    respond(
      invoke,
      handlers({
        get_ddl: () => {
          if (lost) {
            throw commandError("CONNECTION_LOST", "The server did not answer within 60 seconds.");
          }
          return "CREATE PROCEDURE `customer_count`() SELECT 1";
        },
        reconnect_connection: () => {
          lost = false;
          return {
            kind: "opened",
            server: { server: "MySQL", version: "8.4.3", sessionTimeZone: "SYSTEM" },
          };
        },
        list_databases: () => [],
      }),
    );
    act(() => {
      openTab("ddl", COUNT);
    });
    render(<Workspace />);

    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain(
      "The connection to the server was lost. Reconnect to go on.",
    );
    expect(alert.textContent).toContain("The server did not answer within 60 seconds.");
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
    expect(argsOf(invoke, "get_ddl")).toHaveLength(1);
    expect(argsOf(invoke, "open_connection")).toHaveLength(0);

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Reconnect" }));
      await Promise.resolve();
    });
    expect(
      (await screen.findByLabelText("The CREATE statement of customer_count")).textContent,
    ).toBe("CREATE PROCEDURE `customer_count`() SELECT 1");
    expect(argsOf(invoke, "reconnect_connection")).toEqual([{ id: LOCAL.id }]);
    expect(argsOf(invoke, "get_ddl")).toHaveLength(2);
  });

  it("moves between tabs with the arrow keys and closes them with Delete, a middle click or their button", () => {
    respond(invoke, handlers());
    act(() => {
      openTab("structure", CUSTOMERS);
      openTab("structure", ACTIVE);
      openTab("ddl", COUNT);
    });
    render(<Workspace />);

    const tabs = () => screen.getAllByRole("tab").map((tab) => tab.textContent);
    expect(tabs()).toEqual([
      "customers structure",
      "active_customers structure",
      "customer_count DDL",
    ]);
    const third = screen.getByRole("tab", { name: "customer_count DDL", selected: true });
    // Only the selected tab's panel is shown; the others keep what they loaded.
    expect(screen.getAllByRole("tabpanel")).toHaveLength(1);

    fireEvent.keyDown(third, { key: "ArrowRight" });
    expect(screen.getByRole("tab", { name: "customers structure", selected: true })).toBe(
      document.activeElement,
    );
    fireEvent.keyDown(document.activeElement as HTMLElement, { key: "ArrowLeft" });
    expect(screen.getByRole("tab", { name: "customer_count DDL", selected: true })).toBeTruthy();
    fireEvent.keyDown(document.activeElement as HTMLElement, { key: "Home" });
    expect(screen.getByRole("tab", { name: "customers structure", selected: true })).toBeTruthy();

    // Closing the selected tab selects the one after it.
    fireEvent.keyDown(document.activeElement as HTMLElement, { key: "Delete" });
    expect(tabs()).toEqual(["active_customers structure", "customer_count DDL"]);
    expect(
      screen.getByRole("tab", { name: "active_customers structure", selected: true }),
    ).toBeTruthy();

    fireEvent(
      screen.getByRole("tab", { name: "customer_count DDL" }),
      new MouseEvent("auxclick", { bubbles: true, button: 1 }),
    );
    expect(tabs()).toEqual(["active_customers structure"]);

    fireEvent.click(screen.getByRole("button", { name: "Close active_customers structure" }));
    expect(screen.queryByRole("tablist")).toBeNull();
    expect(screen.getByText("Nothing is open")).toBeTruthy();
  });

  it("asks before it closes a tab with edits that are not applied", async () => {
    respond(invoke, handlers());
    act(() => {
      openTab("structure", CUSTOMERS);
      openTab("structure", ACTIVE);
      setUnapplied(tabId("structure", CUSTOMERS), 2);
    });
    render(<Workspace />);
    const tabs = () => screen.getAllByRole("tab").map((tab) => tab.textContent);

    fireEvent.keyDown(screen.getByRole("tab", { name: "customers structure" }), { key: "Delete" });
    const dialog = screen.getByRole("dialog", { name: "Discard the edits?" });
    expect(within(dialog).getByText(/^customers has 2 edited rows/)).toBeTruthy();
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(tabs()).toEqual(["customers structure", "active_customers structure"]);

    // A tab without edits closes at once.
    fireEvent.click(screen.getByRole("button", { name: "Close active_customers structure" }));
    expect(tabs()).toEqual(["customers structure"]);

    fireEvent.click(screen.getByRole("button", { name: "Close customers structure" }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Discard and close" }));
      await Promise.resolve();
    });
    expect(screen.queryByRole("tablist")).toBeNull();
    expect(useTabsStore.getState()).toMatchObject({ unapplied: {}, closing: null });
  });

  it("selects the tab before a closed last tab, and closes the tabs of a deleted connection", () => {
    act(() => {
      openTab("structure", CUSTOMERS);
      openTab("ddl", COUNT);
      openTab("structure", { ...CUSTOMERS, connectionId: "other".padEnd(32, "0") });
    });
    const [first, second, third] = useTabsStore.getState().tabs;
    act(() => {
      closeTab(third?.id ?? "");
    });
    expect(useTabsStore.getState().activeId).toBe(second?.id);
    act(() => {
      closeTab(first?.id ?? "");
    });
    expect(useTabsStore.getState().activeId).toBe(second?.id);

    const other: TabTarget = { ...CUSTOMERS, connectionId: "other".padEnd(32, "0") };
    act(() => {
      openTab("structure", other);
      openTab("structure", CUSTOMERS);
      closeTabsOf(LOCAL.id);
    });
    expect(useTabsStore.getState().tabs.map((tab) => tab.target)).toEqual([other]);
    expect(useTabsStore.getState().activeId).toBe(useTabsStore.getState().tabs[0]?.id);
  });
});
