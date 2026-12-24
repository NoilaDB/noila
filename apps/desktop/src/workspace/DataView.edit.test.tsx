import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", async () => ({
  invoke,
  Channel: (await import("../test/channel")).FakeChannel,
}));

import { useConnectionsStore } from "../connections/connection-store";
import { LOCAL, savedConnection } from "../connections/test-data";
import type { ApplyOutcomeItem_Serialize, Cell, EditingInfo_Serialize } from "../ipc/bindings";
import { resultEvents, streams } from "../test/channel";
import { editedText, fakeDataEditor, selectionOf } from "../test/fake-data-editor";
import { argsOf, commandError, commandsCalled, type Handler, respond } from "../test/ipc";
import { DataView } from "./DataView";
import { type TabTarget, tabId, useTabsStore } from "./tabs-store";

const ITEMS: TabTarget = {
  connectionId: LOCAL.id,
  database: "noila_edit",
  kind: "table",
  name: "items",
};
const SERVER = { server: "MySQL", version: "8.4.3", sessionTimeZone: "+05:00" };
const COLUMNS = [
  { name: "id", typeName: "INT" },
  { name: "label", typeName: "VARCHAR(40)" },
  { name: "qty", typeName: "INT" },
];
const ROWS: Cell[][] = [
  [1, "one", 10],
  [2, "two", null],
];
const EDITABLE: EditingInfo_Serialize = {
  key: ["id"],
  readOnly: null,
  columns: [
    { name: "id", nullable: false, generated: false, required: false },
    { name: "label", nullable: false, generated: false, required: true },
    { name: "qty", nullable: true, generated: false, required: false },
  ],
};
const APPLIED: ApplyOutcomeItem_Serialize = {
  kind: "applied",
  inserted: 1,
  updated: 1,
  deleted: 1,
  elapsedMs: 3,
  transactionOpen: false,
};

function handlers(overrides: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    open_tab_session: () => ({ kind: "opened", sessionId: "tab-1", server: SERVER }),
    close_tab_session: () => null,
    reconnect_tab_session: ({ sessionId }) => ({ kind: "opened", sessionId, server: SERVER }),
    acknowledge_rows: () => null,
    browse_table: streams(resultEvents(COLUMNS, ROWS, false)),
    table_editing: () => EDITABLE,
    preview_edits: () => [
      { edit: 0, sql: "SELECT 1 FROM `items` WHERE `id` = 1 FOR UPDATE" },
      { edit: 0, sql: "UPDATE `items` SET `label` = 'uno' WHERE `id` = 1" },
    ],
    apply_edits: () => APPLIED,
    ...overrides,
  };
}

function grid() {
  const props = fakeDataEditor.props;
  if (props === null) {
    throw new Error("The grid was not rendered.");
  }
  return props;
}

function enter(col: number, row: number, text: string) {
  act(() => {
    grid().onCellEdited?.([col, row], editedText(text));
  });
}

function pick(col: number, row: number, rows: number[] = []) {
  act(() => {
    grid().onGridSelectionChange?.(selectionOf(col, row, rows));
  });
}

function button(name: string): HTMLButtonElement {
  return screen.getByRole<HTMLButtonElement>("button", { name });
}

async function click(name: string | HTMLElement) {
  await act(async () => {
    fireEvent.click(typeof name === "string" ? button(name) : name);
    await Promise.resolve();
  });
}

async function shown() {
  await screen.findByRole("toolbar", { name: "Edits" });
}

function applyRequests(): unknown[] {
  return argsOf(invoke, "apply_edits").map((args) => args.request);
}

describe("editing in the data tab", () => {
  beforeEach(() => {
    invoke.mockReset();
    fakeDataEditor.props = null;
    useConnectionsStore.setState({ status: { kind: "ready" }, connections: [LOCAL] });
  });

  it("explains why a table without a key is read-only, and edits nothing", async () => {
    respond(
      invoke,
      handlers({
        table_editing: () => ({
          key: null,
          readOnly: { kind: "noKey" },
          columns: EDITABLE.columns,
        }),
      }),
    );
    render(<DataView target={ITEMS} />);
    expect((await screen.findByRole("note")).textContent).toMatch(
      /^Read-only: there is no primary key/,
    );
    expect(screen.queryByRole("toolbar", { name: "Edits" })).toBeNull();
    expect(grid().onCellEdited).toBeUndefined();
    expect(argsOf(invoke, "table_editing")).toEqual([
      { sessionId: "tab-1", database: "noila_edit", name: "items" },
    ]);
  });

  it("stages a change, locks the page while it is staged, applies it, and reads the rows again", async () => {
    respond(invoke, handlers());
    render(<DataView target={ITEMS} />);
    await shown();
    expect(button("Apply").disabled).toBe(true);
    expect(button("Discard").disabled).toBe(true);

    enter(1, 0, "uno");
    expect(screen.getByText("1 row edited")).toBeTruthy();
    expect(useTabsStore.getState().unapplied).toEqual({ [tabId("data", ITEMS)]: 1 });
    expect(grid().getCellContent([1, 0])).toMatchObject({ data: "uno, changed" });
    for (const name of ["Refresh", "Next page", "Previous page", "Filter"]) {
      expect(button(name).disabled).toBe(true);
    }
    expect(
      screen.getByRole<HTMLSelectElement>("combobox", { name: "Rows per page" }).disabled,
    ).toBe(true);

    await click("Apply");
    expect(applyRequests()).toEqual([
      {
        edits: [
          {
            kind: "update",
            key: [{ column: "id", value: { kind: "number", text: "1" } }],
            changes: [
              {
                column: "label",
                original: { kind: "text", text: "one" },
                value: { kind: "text", text: "uno" },
              },
            ],
          },
        ],
      },
    ]);
    expect((await screen.findByText(/^Saved:/)).textContent).toBe(
      "Saved: 1 added, 1 changed, 1 deleted.",
    );
    expect(argsOf(invoke, "browse_table")).toHaveLength(2);
    // What the table allows is read again with the rows.
    expect(argsOf(invoke, "table_editing")).toHaveLength(2);
    expect(screen.queryByText("1 row edited")).toBeNull();
    expect(useTabsStore.getState().unapplied).toEqual({});
    expect(button("Refresh").disabled).toBe(false);
  });

  it("adds a row, sets a value to NULL, deletes a row, and discards it all", async () => {
    respond(invoke, handlers());
    render(<DataView target={ITEMS} />);
    await shown();
    expect(button("Delete rows").disabled).toBe(true);
    expect(button("Set to NULL").disabled).toBe(true);

    // qty may be NULL; label may not.
    pick(1, 0);
    expect(button("Set to NULL").disabled).toBe(true);
    pick(2, 0);
    await click("Set to NULL");
    expect(grid().getCellContent([2, 0])).toMatchObject({ copyData: "NULL, no value, changed" });

    await click("Add row");
    expect(grid().rows).toBe(3);
    expect(grid().getCellContent([1, 2])).toMatchObject({ copyData: "Default value, new row" });
    enter(1, 2, "three");

    pick(0, 1, [1]);
    expect(button("Delete rows").disabled).toBe(false);
    await click("Delete rows");
    expect(grid().getCellContent([1, 1])).toMatchObject({ data: "two, deleted row" });
    expect(button("Restore rows").disabled).toBe(false);
    expect(screen.getByText("3 rows edited")).toBeTruthy();

    await click("Apply");
    expect(applyRequests()).toEqual([
      {
        edits: [
          {
            kind: "update",
            key: [{ column: "id", value: { kind: "number", text: "1" } }],
            changes: [
              {
                column: "qty",
                original: { kind: "number", text: "10" },
                value: { kind: "null" },
              },
            ],
          },
          { kind: "delete", key: [{ column: "id", value: { kind: "number", text: "2" } }] },
          { kind: "insert", values: [{ column: "label", value: { kind: "text", text: "three" } }] },
        ],
      },
    ]);

    // Applied, so the edits are gone; stage another and discard it.
    await screen.findByText(/^Saved:/);
    await click("Add row");
    expect(grid().rows).toBe(3);
    await click("Discard");
    expect(grid().rows).toBe(2);
    expect(button("Apply").disabled).toBe(true);
  });

  it("points at a value that cannot be sent, and applies nothing", async () => {
    respond(invoke, handlers());
    render(<DataView target={ITEMS} />);
    await shown();
    enter(2, 1, "ten");
    await click("Apply");
    expect(screen.getByRole("alert").textContent).toBe(
      "Row 2, qty: enter a number, or set it to NULL.",
    );
    await click("Add row");
    enter(2, 1, "12");
    await click("Apply");
    expect(screen.getByRole("alert").textContent).toBe(
      "Row 3, label: a new row needs a value here.",
    );
    expect(commandsCalled(invoke)).not.toContain("apply_edits");
  });

  it("keeps the edits and names the row and the statement when the apply rolls back", async () => {
    respond(
      invoke,
      handlers({
        apply_edits: () => ({
          kind: "rolledBack",
          edit: 1,
          sql: "DELETE FROM `items` WHERE `id` = 2",
          reason: { kind: "rows", rows: 0 },
          transactionOpen: false,
        }),
      }),
    );
    render(<DataView target={ITEMS} />);
    await shown();
    enter(1, 0, "uno");
    pick(0, 1, [1]);
    await click("Delete rows");
    await click("Apply");
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain(
      "Nothing was saved. Row 2 was changed or deleted since it was read: the statement found 0 rows instead of one.",
    );
    expect(within(alert).getByLabelText("The statement").textContent).toBe(
      "DELETE FROM `items` WHERE `id` = 2",
    );
    expect(screen.getByText("2 rows edited")).toBeTruthy();
    expect(argsOf(invoke, "browse_table")).toHaveLength(1);
  });

  it("shows the server's refusal and the warnings of a rolled back apply", async () => {
    let outcome: ApplyOutcomeItem_Serialize = {
      kind: "rolledBack",
      edit: 0,
      sql: "UPDATE",
      reason: {
        kind: "failed",
        error: {
          code: "QUERY_FAILED",
          message: "Duplicate entry 'two' for key 'label'",
          serverCode: "1062",
        },
      },
      transactionOpen: false,
    };
    respond(invoke, handlers({ apply_edits: () => outcome }));
    render(<DataView target={ITEMS} />);
    await shown();
    enter(1, 0, "two");
    await click("Apply");
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Nothing was saved. The server refused the edit of row 1.");
    expect(alert.textContent).toContain("Duplicate entry 'two' for key 'label'");

    outcome = {
      kind: "rolledBack",
      edit: 0,
      sql: "UPDATE",
      reason: { kind: "warnings", count: 2 },
      transactionOpen: false,
    };
    await click("Apply");
    expect((await screen.findByText(/would change a value/)).textContent).toBe(
      "Nothing was saved. The server would change a value of row 1 to fit its column (2 warnings).",
    );
  });

  it("shows the SQL of the edits without running it", async () => {
    respond(invoke, handlers());
    render(<DataView target={ITEMS} />);
    await shown();
    enter(1, 0, "uno");
    await click("Preview SQL");
    const dialog = await screen.findByRole("dialog", { name: "SQL of the edits" });
    expect(
      within(dialog)
        .getAllByRole("listitem")
        .map((item) => item.textContent),
    ).toEqual([
      "SELECT 1 FROM `items` WHERE `id` = 1 FOR UPDATE;",
      "UPDATE `items` SET `label` = 'uno' WHERE `id` = 1;",
    ]);
    expect(argsOf(invoke, "preview_edits")).toEqual([
      expect.objectContaining({ sessionId: "tab-1", database: "noila_edit", name: "items" }),
    ]);
    await click(within(dialog).getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(commandsCalled(invoke)).not.toContain("apply_edits");
  });

  it("asks before it applies on a production connection, with the SQL", async () => {
    const production = savedConnection("3", "Live", { production: true });
    useConnectionsStore.setState({ connections: [production] });
    respond(invoke, handlers());
    render(<DataView target={ITEMS} />);
    await shown();
    enter(1, 0, "uno");
    await click("Apply");
    const dialog = await screen.findByRole("dialog", {
      name: "Apply the edits on a production connection?",
    });
    expect(within(dialog).getByText(/^Live is marked as production/)).toBeTruthy();
    expect(within(dialog).getAllByRole("listitem")).toHaveLength(2);
    expect(commandsCalled(invoke)).not.toContain("apply_edits");

    await click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(commandsCalled(invoke)).not.toContain("apply_edits");
    expect(screen.getByText("1 row edited")).toBeTruthy();

    await click("Apply");
    await click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Apply" }));
    expect(applyRequests()).toHaveLength(1);
    expect(await screen.findByText(/^Saved:/)).toBeTruthy();
  });

  it("reports a lost connection with a way to reconnect, and keeps the edits", async () => {
    respond(
      invoke,
      handlers({
        apply_edits: () => {
          throw commandError("CONNECTION_LOST", "The connection was lost.");
        },
      }),
    );
    render(<DataView target={ITEMS} />);
    await shown();
    enter(1, 0, "uno");
    await click("Apply");
    expect(await screen.findByRole("button", { name: "Reconnect" })).toBeTruthy();
    expect(screen.getByText("1 row edited")).toBeTruthy();
  });
});
