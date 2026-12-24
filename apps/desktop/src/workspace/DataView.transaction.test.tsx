import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", async () => ({
  invoke,
  Channel: (await import("../test/channel")).FakeChannel,
}));

import { useConnectionsStore } from "../connections/connection-store";
import { LOCAL } from "../connections/test-data";
import type { ApplyOutcomeItem_Serialize, Cell } from "../ipc/bindings";
import { Workspace } from "../shell/Workspace";
import { resultEvents, streams } from "../test/channel";
import { editedText, fakeDataEditor } from "../test/fake-data-editor";
import { argsOf, commandError, commandsCalled, type Handler, respond } from "../test/ipc";
import { closeConnection } from "../tree/tree-actions";
import { openTab, type TabTarget, tabId, useTabsStore } from "./tabs-store";

const ITEMS: TabTarget = {
  connectionId: LOCAL.id,
  database: "noila_edit",
  kind: "table",
  name: "items",
};
const OTHER: TabTarget = { ...ITEMS, name: "other" };
const TAB = tabId("data", ITEMS);
const SERVER = { server: "MySQL", version: "8.4.3", sessionTimeZone: "+05:00" };
const COLUMNS = [
  { name: "id", typeName: "INT" },
  { name: "label", typeName: "VARCHAR(40)" },
];
const ROWS: Cell[][] = [
  [1, "one"],
  [2, "two"],
];
const APPLIED: ApplyOutcomeItem_Serialize = {
  kind: "applied",
  inserted: 0,
  updated: 1,
  deleted: 0,
  elapsedMs: 3,
  transactionOpen: true,
};
const ENDED = /^The transaction ended before you committed it/;

function handlers(overrides: Record<string, Handler> = {}): Record<string, Handler> {
  let sessions = 0;
  return {
    open_tab_session: () => {
      sessions += 1;
      return { kind: "opened", sessionId: `tab-${String(sessions)}`, server: SERVER };
    },
    close_tab_session: () => null,
    close_connection: () => null,
    acknowledge_rows: () => null,
    browse_table: streams(resultEvents(COLUMNS, ROWS, false)),
    table_editing: () => ({
      key: ["id"],
      readOnly: null,
      columns: COLUMNS.map(({ name }) => ({
        name,
        nullable: false,
        generated: false,
        required: false,
      })),
    }),
    preview_edits: () => [{ edit: 0, sql: "UPDATE" }],
    apply_edits: () => APPLIED,
    begin_transaction: () => null,
    commit_transaction: () => null,
    rollback_transaction: () => null,
    ...overrides,
  };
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

function edit(text: string) {
  act(() => {
    fakeDataEditor.props?.onCellEdited?.([1, 0], editedText(text));
  });
}

/** Shows the table's tab and begins a transaction in it. */
async function begun(overrides: Record<string, Handler> = {}) {
  respond(invoke, handlers(overrides));
  act(() => {
    openTab("data", ITEMS);
  });
  render(<Workspace />);
  await screen.findByRole("toolbar", { name: "Edits" });
  await click("Begin transaction");
  await screen.findByRole("group", { name: "Transaction" });
}

function rowsRead(): number {
  return argsOf(invoke, "browse_table").length;
}

describe("a manual transaction in the data tab", () => {
  beforeEach(() => {
    invoke.mockReset();
    fakeDataEditor.props = null;
    useConnectionsStore.setState({ status: { kind: "ready" }, connections: [LOCAL] });
  });

  it("begins on the tab's session, marks the tab, and commits", async () => {
    await begun();
    expect(argsOf(invoke, "begin_transaction")).toEqual([{ sessionId: "tab-1" }]);
    expect(screen.getByText("Transaction open")).toBeTruthy();
    const tab = screen.getByRole("tab");
    expect(within(tab).getByRole("img", { name: "Transaction open" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Begin transaction" })).toBeNull();

    const before = rowsRead();
    await click("Commit");
    expect(await screen.findByText("Committed: the transaction's changes are saved.")).toBeTruthy();
    expect(argsOf(invoke, "commit_transaction")).toEqual([{ sessionId: "tab-1" }]);
    expect(rowsRead()).toBe(before + 1);
    expect(within(tab).queryByRole("img")).toBeNull();
    expect(button("Begin transaction").disabled).toBe(false);
  });

  it("rolls back and reads the rows again", async () => {
    await begun();
    const before = rowsRead();
    await click("Rollback");
    expect(await screen.findByText(/^Rolled back: none/)).toBeTruthy();
    expect(argsOf(invoke, "rollback_transaction")).toEqual([{ sessionId: "tab-1" }]);
    expect(rowsRead()).toBe(before + 1);
    expect(commandsCalled(invoke)).not.toContain("commit_transaction");
  });

  it("applies in the open transaction, and says that a commit saves it", async () => {
    await begun();
    edit("uno");
    // Ending the transaction reads the rows again, which would drop the staged edits.
    expect(button("Commit").disabled).toBe(true);
    expect(button("Rollback").disabled).toBe(true);
    await click("Apply");
    expect(
      await screen.findByText(/^Applied in the open transaction: 0 added, 1 changed/),
    ).toBeTruthy();
    expect(argsOf(invoke, "apply_edits")).toEqual([
      expect.objectContaining({ sessionId: "tab-1", inTransaction: true }),
    ]);
    expect(button("Commit").disabled).toBe(false);

    // Without a transaction, Apply saves by itself.
    await click("Commit");
    await screen.findByText(/^Committed/);
    edit("eins");
    await click("Apply");
    expect(argsOf(invoke, "apply_edits")[1]).toMatchObject({ inTransaction: false });
  });

  it("keeps the transaction when an apply fails, and says when the server ended it", async () => {
    let transactionOpen = true;
    await begun({
      apply_edits: () => ({
        kind: "rolledBack",
        edit: 0,
        sql: "UPDATE",
        reason: { kind: "rows", rows: 0 },
        transactionOpen,
      }),
    });
    edit("uno");
    await click("Apply");
    expect((await screen.findByRole("alert")).textContent).toMatch(
      /^These edits were not applied; the transaction is still open. Row 1 was changed/,
    );
    expect(useTabsStore.getState().transactions).toEqual({ [TAB]: "open" });

    // A deadlock rolls back the whole transaction.
    transactionOpen = false;
    await click("Apply");
    expect(await screen.findByText(ENDED)).toBeTruthy();
    expect(screen.queryByText("Transaction open")).toBeNull();
    expect(screen.getByText(/^Nothing was saved. Row 1/)).toBeTruthy();
    await click("Discard");
    await click("Refresh");
    expect(screen.queryByText(ENDED)).toBeNull();
  });

  it("says that a transaction ended with its session, and commits nothing on a new one", async () => {
    let calls = 0;
    await begun({
      commit_transaction: () => {
        calls += 1;
        throw calls === 1
          ? commandError("SESSION_NOT_OPEN", "The session is not open.")
          : commandError("TRANSACTION_ENDED", "The transaction is not open any more.");
      },
    });
    await click("Commit");
    expect(await screen.findByText(ENDED)).toBeTruthy();
    expect(screen.queryByText(/^Committed/)).toBeNull();
    expect(button("Begin transaction")).toBeTruthy();
  });

  it("does not say that nothing was saved when the commit's outcome is not known", async () => {
    await begun({
      commit_transaction: () => {
        throw commandError("TRANSACTION_COMMIT_FAILED", "The commit failed: gone");
      },
    });
    await click("Commit");
    expect(
      await screen.findByText("It is not known whether the transaction was committed."),
    ).toBeTruthy();
    expect(screen.queryByText(ENDED)).toBeNull();
    expect(screen.queryByText("Transaction open")).toBeNull();
  });

  it("ends the transaction when its connection is closed from the tree", async () => {
    await begun();
    await act(async () => {
      await closeConnection(LOCAL.id);
    });
    expect(screen.getByText(ENDED)).toBeTruthy();
    expect(useTabsStore.getState().transactions).toEqual({ [TAB]: "ended" });
    // Nothing is open any more, so the tab closes at once.
    fireEvent.click(button("Close items"));
    expect(screen.queryByRole("tablist")).toBeNull();
    expect(useTabsStore.getState().transactions).toEqual({});
  });

  it("asks before a tab with an open transaction closes, and can keep it open", async () => {
    await begun();
    edit("uno");
    act(() => {
      openTab("structure", OTHER);
    });
    fireEvent.click(button("Close items"));
    // The tab that asks is shown.
    expect(useTabsStore.getState().activeId).toBe(TAB);
    const dialog = screen.getByRole("dialog", { name: "End the transaction before closing?" });
    expect(within(dialog).getByText(/^items has an open transaction/)).toBeTruthy();
    expect(within(dialog).getByText(/^1 edited row is not applied/)).toBeTruthy();
    await click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(useTabsStore.getState().transactions).toEqual({ [TAB]: "open" });
    expect(commandsCalled(invoke)).not.toContain("close_tab_session");
  });

  it.each([
    ["Commit and close", "commit_transaction", "rollback_transaction"],
    ["Roll back and close", "rollback_transaction", "commit_transaction"],
  ])("%s ends the transaction before the session closes", async (name, ran, never) => {
    await begun();
    fireEvent.click(button("Close items"));
    await click(name);
    expect(screen.queryByRole("tablist")).toBeNull();
    const called = commandsCalled(invoke);
    expect(called.indexOf(ran)).toBeGreaterThan(-1);
    expect(called.indexOf("close_tab_session")).toBeGreaterThan(called.indexOf(ran));
    expect(called).not.toContain(never);
    expect(useTabsStore.getState().transactions).toEqual({});
    expect(useTabsStore.getState().closing).toBeNull();
  });

  it("leaves no transaction behind when the tab closes while Begin runs", async () => {
    let answer: (value: null) => void = () => undefined;
    respond(
      invoke,
      handlers({
        begin_transaction: () =>
          new Promise((resolve) => {
            answer = resolve;
          }),
      }),
    );
    act(() => {
      openTab("data", ITEMS);
    });
    render(<Workspace />);
    await screen.findByRole("toolbar", { name: "Edits" });
    await click("Begin transaction");
    await waitFor(() => {
      expect(commandsCalled(invoke)).toContain("begin_transaction");
    });
    fireEvent.click(button("Close items"));
    await act(async () => {
      answer(null);
      // Long enough for the command's promises to settle.
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    expect(useTabsStore.getState().tabs).toEqual([]);
    expect(useTabsStore.getState().transactions).toEqual({});
  });

  it("shows an open transaction that it did not know of", async () => {
    respond(
      invoke,
      handlers({
        apply_edits: () => {
          throw commandError("TRANSACTION_OPEN", "A transaction is open.");
        },
      }),
    );
    act(() => {
      openTab("data", ITEMS);
    });
    render(<Workspace />);
    await screen.findByRole("toolbar", { name: "Edits" });
    edit("uno");
    await click("Apply");
    expect(await screen.findByRole("group", { name: "Transaction" })).toBeTruthy();
    expect(screen.getByText("1 row edited")).toBeTruthy();
  });

  it("keeps the tab when the commit before closing fails", async () => {
    await begun({
      commit_transaction: () => {
        throw commandError("TRANSACTION_COMMIT_FAILED", "The commit failed: gone");
      },
    });
    fireEvent.click(button("Close items"));
    await click("Commit and close");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("tab")).toBeTruthy();
    expect(screen.getByText("It is not known whether the transaction was committed.")).toBeTruthy();
  });
});
