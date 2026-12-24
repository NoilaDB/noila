import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", async () => ({
  invoke,
  Channel: (await import("../test/channel")).FakeChannel,
}));

import { useConnectionsStore } from "../connections/connection-store";
import { LOCAL } from "../connections/test-data";
import type { Cell, EditColumn, EditingInfo_Serialize } from "../ipc/bindings";
import { resultEvents, streams } from "../test/channel";
import { fakeClipboard } from "../test/clipboard";
import { areaSelection, fakeDataEditor, keyPress, selectionOf } from "../test/fake-data-editor";
import { argsOf, commandError, commandsCalled, type Handler, respond } from "../test/ipc";
import { DataView } from "./DataView";
import type { TabTarget } from "./tabs-store";

const FILES: TabTarget = {
  connectionId: LOCAL.id,
  database: "noila_edit",
  kind: "table",
  name: "files",
};
const SERVER = { server: "MySQL", version: "8.4.3", sessionTimeZone: "+05:00" };
const COLUMNS = [
  { name: "id", typeName: "INT" },
  { name: "note", typeName: "TEXT" },
  { name: "body", typeName: "BLOB" },
  { name: "saved_at", typeName: "TIMESTAMP" },
];
const START = { byteLength: 200, preview: "ab".repeat(64) };
const WHOLE = "ab".repeat(200);
const ROWS: Cell[][] = [
  [1, "one\r\ntwo", { byteLength: 3, preview: "00ff41" }, "2026-12-24 10:00:00"],
  [2, '{"b":12345678901234567890}', START, null],
  [3, null, null, null],
];
const editColumn = (name: string, nullable: boolean): EditColumn => ({
  name,
  nullable,
  generated: false,
  required: false,
});
const EDITABLE: EditingInfo_Serialize = {
  key: ["id"],
  readOnly: null,
  columns: [
    editColumn("id", false),
    editColumn("note", true),
    editColumn("body", true),
    editColumn("saved_at", true),
  ],
};
const NO_KEY: EditingInfo_Serialize = { ...EDITABLE, key: null, readOnly: { kind: "noKey" } };
const KEY_2 = [{ column: "id", value: { kind: "number", text: "2" } }];

function handlers(overrides: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    open_tab_session: () => ({ kind: "opened", sessionId: "tab-1", server: SERVER }),
    close_tab_session: () => null,
    acknowledge_rows: () => null,
    browse_table: streams(resultEvents(COLUMNS, ROWS, false)),
    table_editing: () => EDITABLE,
    preview_edits: () => [],
    apply_edits: () => ({
      kind: "applied",
      inserted: 0,
      updated: 1,
      deleted: 0,
      elapsedMs: 1,
      transactionOpen: false,
    }),
    cell_value: () => ({ hex: WHOLE }),
    copy_rows: () => "the copied text",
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

async function pick(col: number, row: number) {
  await act(async () => {
    grid().onGridSelectionChange?.(selectionOf(col, row));
    await Promise.resolve();
  });
}

function button(name: string): HTMLButtonElement {
  return screen.getByRole<HTMLButtonElement>("button", { name });
}

async function click(name: string) {
  await act(async () => {
    fireEvent.click(button(name));
    await Promise.resolve();
  });
}

/** Writes `text` in the panel's text box `name`. */
function write(name: string, text: string) {
  fireEvent.change(screen.getByRole("textbox", { name }), { target: { value: text } });
}

function box(name: string): HTMLTextAreaElement {
  return screen.getByRole<HTMLTextAreaElement>("textbox", { name });
}

async function chooseFormat(name: string) {
  fireEvent.keyDown(button("Copy"), { key: "Enter" });
  const item = await screen.findByRole("menuitem", { name });
  await act(async () => {
    fireEvent.click(item);
    await Promise.resolve();
  });
}

async function shown(info = "Edits") {
  await screen.findByRole("toolbar", { name: info });
}

describe("copying in the data tab", () => {
  const clipboard = fakeClipboard();

  beforeEach(() => {
    invoke.mockReset();
    clipboard.install();
    useConnectionsStore.setState({ status: { kind: "ready" }, connections: [LOCAL] });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("copies the selected cells with Ctrl+C, and says so", async () => {
    respond(invoke, handlers());
    render(<DataView target={FILES} />);
    await shown();
    expect(button("Copy").disabled).toBe(true);
    act(() => {
      grid().onGridSelectionChange?.(areaSelection({ range: { x: 0, y: 0, width: 2, height: 2 } }));
    });
    await act(async () => {
      grid().onKeyDown?.(keyPress("c", "KeyC", { ctrlKey: true }));
      await Promise.resolve();
    });
    expect(await screen.findByText("Copied 2 rows: Values only")).toBeTruthy();
    expect(clipboard.texts).toEqual(["the copied text"]);
    expect(argsOf(invoke, "copy_rows")).toEqual([
      {
        sessionId: "tab-1",
        database: "noila_edit",
        name: "files",
        request: {
          format: "values",
          columns: ["id", "note"],
          rows: [
            [
              { kind: "number", value: "1" },
              { kind: "text", value: "one\r\ntwo" },
            ],
            [
              { kind: "number", value: "2" },
              { kind: "text", value: '{"b":12345678901234567890}' },
            ],
          ],
          keys: [null, null],
          timestampZone: null,
        },
      },
    ]);
  });

  it("copies whole rows in the format of the menu, with the key of a cut value and the time zone", async () => {
    respond(invoke, handlers());
    render(<DataView target={FILES} />);
    await shown();
    act(() => {
      grid().onGridSelectionChange?.(areaSelection({ rows: [1] }));
    });
    await chooseFormat("SQL INSERT");
    expect(await screen.findByText("Copied 1 row: SQL INSERT")).toBeTruthy();
    expect(argsOf(invoke, "copy_rows")[0]?.request).toMatchObject({
      format: "sqlInsert",
      columns: ["id", "note", "body", "saved_at"],
      keys: [KEY_2],
      timestampZone: "+05:00",
    });
  });

  it("shows why nothing was copied", async () => {
    respond(
      invoke,
      handlers({
        copy_rows: () => {
          throw commandError("COPY_VALUE_CUT", "in English");
        },
      }),
    );
    render(<DataView target={FILES} />);
    await shown();
    await pick(2, 1);
    await chooseFormat("CSV with column names");
    expect(await screen.findByText(/^Nothing was copied: only the first bytes/)).toBeTruthy();
    expect(clipboard.texts).toEqual([]);
    expect(screen.queryByText(/^Copied/)).toBeNull();
    // Another selection is a new start.
    await pick(0, 0);
    expect(screen.queryByText(/^Nothing was copied/)).toBeNull();
  });
});

describe("the cell viewer", () => {
  beforeEach(() => {
    invoke.mockReset();
    useConnectionsStore.setState({ status: { kind: "ready" }, connections: [LOCAL] });
  });

  it("shows a text whole, stages what is written there, and undoes it", async () => {
    respond(invoke, handlers());
    render(<DataView target={FILES} />);
    await shown();
    await click("Cell viewer");
    expect(screen.getByRole("region", { name: "Cell viewer" }).textContent).toBe(
      "Select a cell to see its whole value.",
    );
    await pick(1, 0);
    // A text box has line feeds; the value keeps its CR LF.
    expect(box("Value of note").value).toBe("one\ntwo");
    expect(screen.queryByRole("button", { name: "Undo change" })).toBeNull();
    write("Value of note", "one\ntwo\nthree");
    expect(grid().getCellContent([1, 0])).toMatchObject({ data: "one\r\ntwo\r\nthree, changed" });
    await click("Undo change");
    expect(grid().getCellContent([1, 0])).toMatchObject({ data: "one\r\ntwo" });
    expect(button("Apply").disabled).toBe(true);

    await click("Cell viewer");
    expect(screen.queryByRole("region", { name: "Cell viewer" })).toBeNull();
  });

  it("offers text that holds JSON as JSON, without rounding its numbers", async () => {
    respond(invoke, handlers());
    render(<DataView target={FILES} />);
    await shown();
    await click("Cell viewer");
    await pick(1, 1);
    expect(box("Value of note").value).toBe('{"b":12345678901234567890}');
    await click("JSON");
    expect(screen.getByLabelText("JSON", { selector: "pre" }).textContent).toBe(
      '{\n  "b": 12345678901234567890\n}',
    );
  });

  it("reads a cut value once, edits its bytes, and applies with the whole value as the original", async () => {
    respond(invoke, handlers());
    render(<DataView target={FILES} />);
    await shown();
    await pick(2, 1);
    // Only its start is known, so it cannot be replaced yet.
    expect(button("Set to NULL").disabled).toBe(true);
    await click("Cell viewer");
    await waitFor(() => {
      expect(button("Edit bytes")).toBeTruthy();
    });
    expect(argsOf(invoke, "cell_value")).toEqual([
      {
        sessionId: "tab-1",
        database: "noila_edit",
        name: "files",
        request: { key: KEY_2, column: "body", shown: START, srid: null },
      },
    ]);
    expect(screen.getByLabelText("Hex", { selector: "pre" }).textContent).toMatch(
      /^00000000 {2}ab ab/,
    );
    await pick(2, 0);
    await pick(2, 1);
    expect(argsOf(invoke, "cell_value")).toHaveLength(1);

    await click("Edit bytes");
    write("Bytes of body", "00 f");
    expect(box("Bytes of body").getAttribute("aria-invalid")).toBe("true");
    await click("Apply");
    expect(await screen.findByText(/^Row 2, body: enter bytes as hex digits/)).toBeTruthy();
    write("Bytes of body", "00 ff");
    expect(box("Bytes of body").getAttribute("aria-invalid")).toBe("false");
    await click("Apply");
    expect(argsOf(invoke, "apply_edits").map((args) => args.request)).toEqual([
      {
        edits: [
          {
            kind: "update",
            key: KEY_2,
            changes: [
              {
                column: "body",
                original: { kind: "hex", text: WHOLE },
                value: { kind: "hex", text: "00ff" },
              },
            ],
          },
        ],
      },
    ]);
  });

  it("keeps a value that cannot be read whole as it is, and tries again on request", async () => {
    let failures = 1;
    respond(
      invoke,
      handlers({
        cell_value: () => {
          failures -= 1;
          if (failures >= 0) {
            throw commandError("VALUE_CHANGED", "in English");
          }
          return { hex: `89504e470d0a1a0a${"00".repeat(192)}` };
        },
      }),
    );
    render(<DataView target={FILES} />);
    await shown();
    await click("Cell viewer");
    await pick(2, 1);
    expect(await screen.findByText(/^The value was changed or its row deleted/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Edit bytes" })).toBeNull();
    expect(button("Set to NULL").disabled).toBe(true);
    await click("Try again");
    // The whole value starts as a PNG image does.
    const image = await screen.findByRole<HTMLImageElement>("img", { name: "The image in body" });
    expect(image.src).toMatch(/^data:image\/png;base64,iVBORw0KGgoAAA/);
    fireEvent.error(image);
    expect(screen.getByRole("alert").textContent).toMatch(/^The image cannot be shown/);
  });

  it("shows NULL, enters a value in its place, and sets NULL again", async () => {
    respond(invoke, handlers());
    render(<DataView target={FILES} />);
    await shown();
    await click("Cell viewer");
    await pick(2, 2);
    const panel = screen.getByRole("region", { name: "Cell viewer" });
    expect(panel.textContent).toContain("NULL");
    await click("Enter a value");
    expect(grid().getCellContent([2, 2])).toMatchObject({ data: "0x, changed" });
    write("Bytes of body", "41");
    expect(grid().getCellContent([2, 2])).toMatchObject({ data: "0x41, changed" });
    expect(box("Bytes of body").value).toBe("41");
    await act(async () => {
      fireEvent.click(screen.getAllByRole("button", { name: "Set to NULL" })[1] as HTMLElement);
      await Promise.resolve();
    });
    expect(screen.queryByRole("button", { name: "Undo change" })).toBeNull();
    expect(button("Apply").disabled).toBe(true);
  });

  it("shows the start of a value in a table without a key, and edits nothing", async () => {
    respond(invoke, handlers({ table_editing: () => NO_KEY }));
    render(<DataView target={FILES} />);
    await screen.findByText(/^Read-only: there is no primary key/);
    await click("Cell viewer");
    await pick(2, 1);
    expect(screen.getByText(/^Only the first bytes are shown/)).toBeTruthy();
    expect(commandsCalled(invoke)).not.toContain("cell_value");
    await pick(1, 0);
    expect(box("Value of note").readOnly).toBe(true);
    expect(screen.queryByRole("button", { name: "Set to NULL" })).toBeNull();
  });

  it("reads a cut value on request when its cell was selected before the table's key was known", async () => {
    let answer: (value: EditingInfo_Serialize) => void = () => undefined;
    respond(
      invoke,
      handlers({
        table_editing: () =>
          new Promise<EditingInfo_Serialize>((resolve) => {
            answer = resolve;
          }),
      }),
    );
    render(<DataView target={FILES} />);
    await screen.findByRole("grid");
    await click("Cell viewer");
    await pick(2, 1);
    expect(screen.getByText(/^Only the first bytes are shown/)).toBeTruthy();
    await act(async () => {
      answer(EDITABLE);
      await Promise.resolve();
    });
    await click("Read the whole value");
    await screen.findByRole("button", { name: "Edit bytes" });
    expect(argsOf(invoke, "cell_value")).toHaveLength(1);
  });

  it("does not take a value that was read for rows that a Refresh replaced", async () => {
    const answers: ((value: { hex: string }) => void)[] = [];
    respond(
      invoke,
      handlers({
        cell_value: () =>
          new Promise<{ hex: string }>((resolve) => {
            answers.push(resolve);
          }),
      }),
    );
    render(<DataView target={FILES} />);
    await shown();
    await click("Cell viewer");
    await pick(2, 1);
    await click("Refresh");
    await waitFor(() => {
      expect(argsOf(invoke, "browse_table")).toHaveLength(2);
    });
    // The same cell of the new rows is read again, and the first answer comes only now.
    await pick(2, 1);
    expect(answers).toHaveLength(2);
    const answer = (at: number, hex: string) =>
      act(async () => {
        answers[at]?.({ hex });
        await Promise.resolve();
      });
    await answer(0, "cd".repeat(200));
    expect(screen.queryByText(/cd cd/)).toBeNull();
    expect(screen.queryByRole("button", { name: "Edit bytes" })).toBeNull();
    await answer(1, WHOLE);
    expect(button("Edit bytes")).toBeTruthy();
  });
});
