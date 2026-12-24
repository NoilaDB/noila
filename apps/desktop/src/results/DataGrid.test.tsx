import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Cell } from "../ipc/bindings";
import {
  areaSelection,
  editedText,
  FAKE_VISIBLE_ROWS,
  fakeDataEditor,
  keyPress,
  selectionOf,
} from "../test/fake-data-editor";
import {
  type CellMark,
  DataGrid,
  type DataGridColumn,
  type GridEditing,
  type GridPick,
  initialWidth,
  moved,
  nullCellRenderer,
  numberCellRenderer,
  SORT_DOWN,
  SORT_UP,
} from "./DataGrid";

const COLUMNS: DataGridColumn[] = [
  { name: "id", typeName: "BIGINT UNSIGNED" },
  { name: "note", typeName: "VARCHAR" },
  { name: "payload", typeName: "BLOB" },
  { name: "created_at", typeName: "TIMESTAMP" },
];

const ROWS: Cell[][] = [
  [1, "", { byteLength: 2, preview: "cafe" }, "2026-12-16 10:00:00"],
  [2, null, null, null],
  ["18446744073709551615", "NULL", { byteLength: 0, preview: "" }, "1970-01-01 00:00:01"],
];

function props() {
  const editor = fakeDataEditor.props;
  if (editor === null) {
    throw new Error("The grid was not rendered.");
  }
  return editor;
}

function renderGrid(rows: (Cell[] | undefined)[] = ROWS, rowCount = rows.length) {
  return render(
    <DataGrid
      columns={COLUMNS}
      rowCount={rowCount}
      getRow={(index) => rows[index]}
      sessionTimeZone="+05:00"
      label="The rows of t"
    />,
  );
}

function bodyCells(): string[][] {
  return within(screen.getByRole("grid"))
    .getAllByRole("row")
    .slice(1)
    .map((row) =>
      within(row)
        .getAllByRole("gridcell")
        .map((cell) => cell.textContent),
    );
}

type GridCell = ReturnType<NonNullable<typeof fakeDataEditor.props>["getCellContent"]>;

function cell(col: number, row: number): GridCell {
  return props().getCellContent([col, row]);
}

describe("the data grid", () => {
  beforeEach(() => {
    fakeDataEditor.props = null;
  });

  it("shows each type of cell, with NULL apart from the empty string and the text NULL", () => {
    renderGrid();
    expect(screen.getByRole("region", { name: "The rows of t" })).toBeTruthy();
    expect(screen.getAllByRole("columnheader").map((header) => header.textContent)).toEqual([
      "id",
      "note",
      "payload",
      "created_at",
    ]);
    // A NULL cell reads as "NULL, no value" to screen readers.
    expect(bodyCells()).toEqual([
      ["1", "", "0xcafe", "2026-12-16 10:00:00"],
      ["2", "NULL, no value", "NULL, no value", "NULL, no value"],
      ["18446744073709551615", "NULL", "0x", "1970-01-01 00:00:01"],
    ]);

    expect(cell(1, 0)).toMatchObject({ kind: "text", data: "", displayData: "" });
    expect(cell(1, 1)).toMatchObject({ kind: "custom", copyData: "NULL, no value" });
    expect(cell(1, 2)).toMatchObject({
      kind: "text",
      data: "NULL",
      displayData: "NULL",
    });
    expect(
      nullCellRenderer.isMatch(cell(1, 1) as Parameters<typeof nullCellRenderer.isMatch>[0]),
    ).toBe(true);
    // Numbers, also those that travel as text, are drawn by the number renderer; the rest is text on the left.
    expect(cell(0, 2)).toMatchObject({
      kind: "custom",
      data: { kind: "noila-number", text: "18446744073709551615" },
      copyData: "18446744073709551615",
    });
    expect(
      numberCellRenderer.isMatch(cell(0, 2) as Parameters<typeof numberCellRenderer.isMatch>[0]),
    ).toBe(true);
    expect(
      nullCellRenderer.isMatch(cell(0, 2) as Parameters<typeof nullCellRenderer.isMatch>[0]),
    ).toBe(false);
    expect(cell(1, 0)).toMatchObject({ contentAlign: "left" });
    // The grid is read-only.
    for (const shown of [cell(0, 0), cell(1, 1), cell(2, 0)]) {
      expect(shown).toMatchObject({ allowOverlay: false, readonly: true });
    }
  });

  it("leaves copying to its owner, and cuts, pastes and deletes nothing", () => {
    renderGrid();
    expect(props().keybindings).toMatchObject({
      copy: false,
      cut: false,
      paste: false,
      delete: false,
    });
    expect(props().onPaste).toBeUndefined();
    expect(props().onCellEdited).toBeUndefined();
  });

  it("reports the copy keys, also on a keyboard layout with other letters", () => {
    const onCopy = vi.fn();
    render(
      <DataGrid
        columns={COLUMNS}
        rowCount={1}
        getRow={() => ROWS[0]}
        sessionTimeZone={null}
        label="The rows of t"
        onCopy={onCopy}
      />,
    );
    const press = (...args: Parameters<typeof keyPress>) => {
      const event = keyPress(...args);
      props().onKeyDown?.(event);
      return event.cancel.mock.calls.length;
    };
    expect(press("c", "KeyC", { ctrlKey: true })).toBe(1);
    expect(press("с", "KeyC", { ctrlKey: true })).toBe(1);
    expect(press("c", "KeyJ", { metaKey: true })).toBe(1);
    expect(onCopy).toHaveBeenCalledTimes(3);
    expect(press("c", "KeyC")).toBe(0);
    expect(press("C", "KeyC", { ctrlKey: true, shiftKey: true })).toBe(0);
    expect(press("v", "KeyV", { ctrlKey: true })).toBe(0);
    expect(onCopy).toHaveBeenCalledTimes(3);
  });

  it("reports the selected range, columns or rows in the order that the user put the columns", () => {
    const onPick = vi.fn<(pick: GridPick) => void>();
    render(
      <DataGrid
        columns={COLUMNS}
        rowCount={3}
        getRow={(index) => ROWS[index]}
        sessionTimeZone={null}
        label="The rows of t"
        onPick={onPick}
      />,
    );
    act(() => {
      props().onColumnMoved?.(0, 3);
    });
    const area = (selection: Parameters<typeof areaSelection>[0]) => {
      act(() => {
        props().onGridSelectionChange?.(areaSelection(selection));
      });
      return onPick.mock.lastCall?.[0].area;
    };
    const range = { x: 2, y: 1, width: 2, height: 2 };
    expect(area({ range })).toEqual({
      rows: [1, 2],
      columns: [3, 0],
    });
    expect(area({ columns: [3, 0] })).toEqual({
      rows: [0, 1, 2],
      columns: [1, 0],
    });
    expect(area({ range, rows: [2, 0] })).toEqual({
      rows: [0, 2],
      columns: [1, 2, 3, 0],
    });
    expect(area({})).toBeNull();
    // Selecting rows, whole, needs their numbers to be clickable, also in a read-only grid.
    expect(props().rowMarkers).toBe("clickable-number");
  });

  it("shows the cells of rows that are not loaded yet as loading", () => {
    renderGrid([ROWS[0], undefined], 2_000_000);
    expect(props().rows).toBe(2_000_000);
    expect(cell(0, 1).kind).toBe("loading");
    expect(cell(0, 1_999_999).kind).toBe("loading");
    expect(cell(1, 0).kind).toBe("text");
    expect(screen.getAllByRole("row")).toHaveLength(FAKE_VISIBLE_ROWS + 1);
  });

  it("draws binary columns in the monospaced font, and labels TIMESTAMP with the session's time zone", () => {
    document.documentElement.style.setProperty("--font-mono", "Test Mono");
    renderGrid();
    document.documentElement.style.removeProperty("--font-mono");
    const fonts = props().columns.map((column) => column.themeOverride?.fontFamily);
    expect(fonts).toEqual([undefined, undefined, "Test Mono", undefined]);

    const texts: string[] = [];
    const ctx = fakeContext(texts);
    for (const [index, column] of props().columns.entries()) {
      props().drawHeader?.(
        {
          ctx,
          theme: props().theme as never,
          rect: { x: 0, y: 0, width: 200, height: 44 },
          column,
          columnIndex: index,
          isSelected: false,
          isHovered: false,
          hasSelectedCell: false,
          spriteManager: {} as never,
          menuBounds: { x: 0, y: 0, width: 0, height: 0 },
          hoverAmount: 0,
          hoverX: undefined,
          hoverY: undefined,
        },
        () => undefined,
      );
    }
    expect(texts).toEqual([
      "id",
      "BIGINT UNSIGNED",
      "note",
      "VARCHAR",
      "payload",
      "BLOB",
      "created_at",
      "TIMESTAMP · +05:00",
    ]);
  });

  it("resizes and moves columns, and keeps each column's width with it", () => {
    renderGrid();
    const widths = () => props().columns.map((column) => ("width" in column ? column.width : 0));
    const before = widths();
    act(() => {
      props().onColumnResize?.(props().columns[1] as never, 333, 1, 333);
    });
    expect(widths()).toEqual([before[0], 333, before[2], before[3]]);

    act(() => {
      props().onColumnMoved?.(1, 3);
    });
    expect(props().columns.map((column) => column.title)).toEqual([
      "id",
      "payload",
      "created_at",
      "note",
    ]);
    expect(widths()).toEqual([before[0], before[2], before[3], 333]);
    expect(bodyCells()[0]).toEqual(["1", "0xcafe", "2026-12-16 10:00:00", ""]);

    // A resize after a move changes the column that is shown there.
    act(() => {
      props().onColumnResize?.(props().columns[1] as never, 99, 1, 99);
    });
    expect(widths()).toEqual([before[0], 99, before[3], 333]);
  });

  it("asks to sort by the column whose header is clicked, also after a move, and shows the sort", () => {
    const clicked: string[] = [];
    const draw = (columnIndex: number) => {
      const texts: string[] = [];
      const column = props().columns[columnIndex];
      if (column === undefined) {
        throw new Error("No such column.");
      }
      props().drawHeader?.(
        {
          ctx: fakeContext(texts),
          theme: props().theme as never,
          rect: { x: 0, y: 0, width: 200, height: 44 },
          column,
          columnIndex,
          isSelected: false,
          isHovered: false,
          hasSelectedCell: false,
          spriteManager: {} as never,
          menuBounds: { x: 0, y: 0, width: 0, height: 0 },
          hoverAmount: 0,
          hoverX: undefined,
          hoverY: undefined,
        },
        () => undefined,
      );
      return texts;
    };
    const grid = (sort: { column: string; descending: boolean } | null) => (
      <DataGrid
        columns={COLUMNS}
        rowCount={ROWS.length}
        getRow={(index) => ROWS[index]}
        sessionTimeZone="+05:00"
        label="The rows of t"
        sort={sort}
        onHeaderClick={(column) => {
          clicked.push(column);
        }}
      />
    );
    const { rerender } = render(grid(null));
    act(() => {
      props().onColumnMoved?.(1, 3);
    });
    act(() => {
      props().onHeaderClicked?.(3, {} as never);
      props().onHeaderClicked?.(0, {} as never);
    });
    expect(clicked).toEqual(["note", "id"]);
    expect(draw(3)).toEqual(["note", "VARCHAR"]);

    rerender(grid({ column: "note", descending: true }));
    // Screen readers hear the sort in the header; the header draws the name and an arrow.
    expect(screen.getByRole("columnheader", { name: "note, sorted descending" })).toBeTruthy();
    expect(draw(3)).toEqual(["note", SORT_DOWN, "VARCHAR"]);
    rerender(grid({ column: "id", descending: false }));
    expect(screen.getByRole("columnheader", { name: "id, sorted ascending" })).toBeTruthy();
    expect(screen.getByRole("columnheader", { name: "note" })).toBeTruthy();
    expect(draw(0)).toEqual(["id", SORT_UP, "BIGINT UNSIGNED"]);
    // The widths and the order stay when the sort changes.
    expect(props().columns.map((column) => column.id)).toEqual(["0", "2", "3", "1"]);
  });

  it("sizes the columns for the values of the first rows", () => {
    renderGrid();
    const widths = props().columns.map((column) => ("width" in column ? column.width : 0));
    // id: the 20 digits of 18446744073709551615; note and payload: their header; created_at: its values, which are
    // longer than its label "TIMESTAMP · +05:00".
    expect(widths).toEqual([174, 77, 77, 167]);
  });

  it("starts the widths and the order again for other columns", () => {
    const { rerender } = renderGrid();
    act(() => {
      props().onColumnMoved?.(0, 3);
    });
    rerender(
      <DataGrid
        columns={[{ name: "x", typeName: "INT" }]}
        rowCount={1}
        getRow={() => [7]}
        sessionTimeZone={null}
        label="The rows of u"
      />,
    );
    expect(props().columns.map((column) => column.title)).toEqual(["x"]);
    expect(bodyCells()).toEqual([["7"]]);
  });

  it("sizes columns for their name, their type and their values", () => {
    expect(initialWidth({ name: "id", typeName: "INT" }, "INT")).toBe(90);
    expect(initialWidth({ name: "created_at", typeName: "DATETIME" }, "DATETIME")).toBe(210);
    expect(initialWidth({ name: "day", typeName: "DATE" }, "DATE")).toBe(110);
    expect(initialWidth({ name: "at", typeName: "TIME" }, "TIME")).toBe(140);
    expect(initialWidth({ name: "note", typeName: "TEXT" }, "TEXT")).toBe(180);
    expect(
      initialWidth(
        { name: "created_at", typeName: "TIMESTAMP" },
        "TIMESTAMP · America/Argentina/Buenos_Aires",
      ),
    ).toBe(320);
    expect(
      initialWidth({ name: "created_at", typeName: "TIMESTAMP" }, "TIMESTAMP · Europe/Tashkent"),
    ).toBe(227);
    expect(initialWidth({ name: "x".repeat(100), typeName: "INT" }, "INT")).toBe(320);
    // With values, the longest of them counts, also when it is shorter than the kind's width.
    expect(
      initialWidth({ name: "price", typeName: "DECIMAL" }, "DECIMAL", [
        "1.5",
        "-12345.678901234567890123456789012345",
      ]),
    ).toBe(302);
    expect(initialWidth({ name: "note", typeName: "TEXT" }, "TEXT", ["a", "NULL"])).toBe(60);
    expect(moved([0, 1, 2, 3], 0, 2)).toEqual([1, 2, 0, 3]);
    expect(moved([0, 1, 2, 3], 3, 0)).toEqual([3, 0, 1, 2]);
    expect(moved([0, 1], 5, 0)).toEqual([0, 1]);
  });
});

describe("the number renderer", () => {
  function drawn(text: string, width: number) {
    const texts: string[] = [];
    const ctx = fakeContext(texts);
    const xs: number[] = [];
    const aligns: string[] = [];
    vi.spyOn(ctx, "fillText").mockImplementation((_text: string, x: number) => {
      xs.push(x);
      aligns.push(ctx.textAlign);
    });
    const cell = {
      kind: "custom",
      data: { kind: "noila-number", text },
      copyData: text,
    } as unknown as Parameters<typeof numberCellRenderer.draw>[1];
    numberCellRenderer.draw(
      {
        ctx,
        theme: {
          textDark: "rgb(0, 0, 0)",
          baseFontFull: "13px Test Sans",
          cellHorizontalPadding: 8,
        },
        rect: { x: 0, y: 0, width, height: 30 },
        cell,
      } as unknown as Parameters<typeof numberCellRenderer.draw>[0],
      cell,
    );
    return { x: xs[0], align: aligns[0] };
  }

  it("draws a number on the right, or on the left when it does not fit, so that its sign shows", () => {
    // The fake canvas measures 7 px for each character.
    expect(drawn("-42", 100)).toEqual({ x: 91.5, align: "right" });
    expect(drawn("-99999999999999.99", 100)).toEqual({ x: 8.5, align: "left" });
  });
});

describe("the NULL renderer", () => {
  it("draws NULL in italic and in the muted text color", () => {
    const texts: string[] = [];
    const ctx = fakeContext(texts);
    const fills: string[] = [];
    const fonts: string[] = [];
    vi.spyOn(ctx, "fillText").mockImplementation((text: string) => {
      texts.push(text);
      fills.push(ctx.fillStyle as string);
      fonts.push(ctx.font);
    });
    const theme = {
      textDark: "rgb(0, 0, 0)",
      textLight: "rgb(150, 150, 150)",
      baseFontStyle: "13px",
      baseFontFull: "13px Test Sans",
      fontFamily: "Test Sans",
      cellHorizontalPadding: 8,
    };
    nullCellRenderer.draw(
      {
        ctx,
        theme,
        rect: { x: 0, y: 0, width: 200, height: 30 },
        cell: { kind: "custom", data: { kind: "noila-null" }, copyData: "" },
      } as unknown as Parameters<typeof nullCellRenderer.draw>[0],
      { kind: "custom", data: { kind: "noila-null" }, copyData: "" } as never,
    );
    expect(texts).toEqual(["NULL"]);
    expect(fills).toEqual(["rgb(150, 150, 150)"]);
    expect(fonts).toEqual(["italic 13px Test Sans"]);
  });
});

describe("editing in the data grid", () => {
  beforeEach(() => {
    fakeDataEditor.props = null;
  });

  function renderEditing(marks: Record<string, CellMark> = {}) {
    const editing: GridEditing = {
      // The binary column, and the row of id 2, cannot be edited.
      editable: vi.fn((row: number, column: number) => column !== 2 && row !== 1),
      mark: vi.fn(
        (row: number, column: number) => marks[`${String(row)},${String(column)}`] ?? null,
      ),
      onEdit: vi.fn(),
    };
    const onPick = vi.fn<(pick: GridPick) => void>();
    render(
      <DataGrid
        columns={COLUMNS}
        rowCount={ROWS.length}
        getRow={(index) => ROWS[index]}
        sessionTimeZone="+05:00"
        label="The rows of t"
        editing={editing}
        onPick={onPick}
      />,
    );
    return { ...editing, onPick };
  }

  it("opens the editor only on cells that can be edited, and keeps the grid's keys", () => {
    renderEditing({ "2,1": "deleted" });
    expect(cell(1, 0)).toMatchObject({ allowOverlay: true, readonly: false });
    expect(cell(0, 0)).toMatchObject({ allowOverlay: true, readonly: false });
    expect(cell(2, 0)).toMatchObject({ allowOverlay: false, readonly: true });
    expect(cell(1, 1)).toMatchObject({ allowOverlay: false, readonly: true });
    // A deleted row's cells are not edited.
    expect(cell(1, 2)).toMatchObject({ allowOverlay: false, readonly: true });
    expect(props().keybindings).toMatchObject({ copy: false, paste: false, delete: false });
    expect(props().rowMarkers).toBe("clickable-number");
    expect(props().provideEditor).toBeDefined();
  });

  it("marks changed, new and deleted cells, for the eye and for screen readers", () => {
    renderEditing({ "0,1": "changed", "0,0": "inserted", "1,1": "default", "2,3": "deleted" });
    // jsdom computes no CSS colors: the grid theme's test checks the marks' colors.
    const background = (col: number, row: number) => cell(col, row).themeOverride;
    expect(background(1, 0)).toHaveProperty("bgCell");
    expect(background(0, 0)).toHaveProperty("bgCell");
    expect(background(3, 2)).toHaveProperty("bgCell");
    expect(background(3, 0)).toBeUndefined();
    expect(cell(1, 1)).toMatchObject({
      kind: "custom",
      data: { kind: "noila-null", text: "DEFAULT" },
      copyData: "Default value, new row",
    });
    expect(bodyCells()).toEqual([
      ["1, new row", ", changed", "0xcafe", "2026-12-16 10:00:00"],
      ["2", "Default value, new row", "NULL, no value", "NULL, no value"],
      ["18446744073709551615", "NULL", "0x", "1970-01-01 00:00:01, deleted row"],
    ]);
  });

  it("reports an entered value, and the selection, by the column's place in the result, also after a move", () => {
    const editing = renderEditing();
    act(() => {
      props().onColumnMoved?.(1, 3);
    });
    act(() => {
      props().onCellEdited?.([3, 2], editedText("new note"));
    });
    expect(editing.onEdit).toHaveBeenCalledWith(2, 1, "new note");
    act(() => {
      props().onGridSelectionChange?.(selectionOf(3, 0, [0, 1]));
    });
    expect(editing.onPick).toHaveBeenLastCalledWith({
      cell: { row: 0, column: 1 },
      rows: [0, 1],
      area: { rows: [0, 1], columns: [0, 2, 3, 1] },
    });
    expect(props().gridSelection?.current?.cell).toEqual([3, 0]);
  });

  it("edits a value in a text box that starts with the value, or with the key typed to open it", () => {
    renderEditing();
    const provide = props().provideEditor;
    const onChange = vi.fn();
    // The editor's location counts the row numbers' column, as the library gives it.
    const shown = ([col, row]: [number, number], initialValue?: string) => {
      const location = [col + 1, row];
      const provided = provide?.({ ...cell(col, row), location } as never);
      if (provided === undefined || !("editor" in provided)) {
        throw new Error("No editor.");
      }
      const Editor = provided.editor;
      return render(
        <Editor
          value={cell(col, row)}
          onChange={onChange}
          onFinishedEditing={vi.fn()}
          isHighlighted={false}
          target={{ x: 0, y: 0, width: 120, height: 34 }}
          forceEditMode={false}
          theme={{} as never}
          {...(initialValue === undefined ? {} : { initialValue })}
        />,
      );
    };
    const first = shown([0, 2]);
    const box = screen.getByRole<HTMLTextAreaElement>("textbox", { name: "Value of id" });
    expect(box.value).toBe("18446744073709551615");
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.change(box, { target: { value: "7" } });
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ kind: "text", data: "7" }));
    first.unmount();

    shown([1, 0], "x");
    const typed = screen.getByRole<HTMLTextAreaElement>("textbox", { name: "Value of note" });
    expect(typed.value).toBe("x");
    // The next keys follow the key that opened the editor.
    expect(document.activeElement).toBe(typed);
    expect([typed.selectionStart, typed.selectionEnd]).toEqual([1, 1]);
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ kind: "text", data: "x" }));
    // Bytes are edited in the cell viewer, not here.
    expect(provide?.({ ...cell(2, 0), location: [3, 0] } as never)).toBeUndefined();
  });

  it("draws DEFAULT in the style of NULL", () => {
    const texts: string[] = [];
    const ctx = fakeContext(texts);
    const data = { kind: "noila-null", text: "DEFAULT" };
    nullCellRenderer.draw(
      {
        ctx,
        theme: {
          textDark: "#000",
          textLight: "#999",
          baseFontStyle: "13px",
          baseFontFull: "13px Test Sans",
          fontFamily: "Test Sans",
          cellHorizontalPadding: 8,
        },
        rect: { x: 0, y: 0, width: 200, height: 30 },
        cell: { kind: "custom", data, copyData: "" },
      } as unknown as Parameters<typeof nullCellRenderer.draw>[0],
      { kind: "custom", data, copyData: "" } as never,
    );
    expect(texts).toEqual(["DEFAULT"]);
  });
});

/** A 2D context that records the text it fills. */
function fakeContext(texts: string[]): CanvasRenderingContext2D {
  const ctx = {
    fillStyle: "",
    font: "",
    textAlign: "left",
    textBaseline: "alphabetic",
    direction: "ltr",
    save: vi.fn(),
    restore: vi.fn(),
    fillRect: vi.fn(),
    fillText: vi.fn((text: string) => {
      texts.push(text);
    }),
    measureText: vi.fn(
      (text: string) =>
        ({
          width: text.length * 7,
          actualBoundingBoxAscent: 9,
          actualBoundingBoxDescent: 3,
        }) as TextMetrics,
    ),
  };
  return ctx as unknown as CanvasRenderingContext2D;
}
