// The data grid (MASTER.md §4.1, §7.5, T3.2, ADR-0005, ADR-0030). This is the only module that imports the grid
// library (an ESLint rule enforces it), so that the library can be replaced: the rest of the app uses this
// component's props. The grid is virtualized and draws on a canvas; for screen readers the library keeps a table of
// the visible cells. Each cell shows its value as `cell-model.ts` says: NULL in its own style, numbers on the right
// (on the left when they do not fit, so that no sign is cut off), binary values in a monospaced font. Columns can be
// resized and moved. The selection of cells, rows or columns is reported, for copying and the cell viewer (T3.6,
// ADR-0034). With `editing` (T3.4, ADR-0032), cells open a text editor and staged edits are marked; without it, the
// grid is read-only.

import "@glideapps/glide-data-grid/dist/index.css";
import {
  CompactSelection,
  type CustomCell,
  type CustomRenderer,
  DataEditor,
  type DrawHeaderCallback,
  drawTextCell,
  type GridCell,
  GridCellKind,
  type GridColumn,
  type GridSelection,
  type Item,
  type ProvideEditorCallback,
  type ProvideEditorComponent,
  type TextCell,
} from "@glideapps/glide-data-grid";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Cell } from "../ipc/bindings";
import { baseType, cellView, columnLayout, editText, typeLabel } from "./cell-model";
import { monoFontFamily, useGridTheme } from "./grid-theme";
import { keepLineBreaks } from "./value-view";

/** A column of the grid: its name and its type as the server names it, such as `BIGINT UNSIGNED`. */
export interface DataGridColumn {
  name: string;
  typeName: string;
}

export interface DataGridProps {
  columns: readonly DataGridColumn[];
  rowCount: number;
  /** The cells of row `index`, one per column, or `undefined` while it is not loaded: its cells show as loading. */
  getRow: (index: number) => readonly Cell[] | undefined;
  /** The session's time zone, which labels TIMESTAMP columns (§7.5), or `null` if it is not known. */
  sessionTimeZone: string | null;
  /** The grid's accessible name. */
  label: string;
  /** The column that the rows are sorted by, shown by an arrow in its header, or none. */
  sort?: { column: string; descending: boolean } | null;
  /** Called with a column's name when the user clicks its header; without it, a click sorts nothing. */
  onHeaderClick?: (column: string) => void;
  /** The selection changed. */
  onPick?: (pick: GridPick) => void;
  /** The user pressed Ctrl+C, or ⌘C on macOS, in the grid. */
  onCopy?: () => void;
  /** Editing, when the rows can be edited (T3.4); without it, the grid is read-only. */
  editing?: GridEditing;
}

/** How a cell with a staged edit is marked: a changed value, a new row's value or default, a deleted row. */
export type CellMark = "changed" | "inserted" | "default" | "deleted";

/** The cells in some rows and columns. Rows are in the grid's order; columns count in the order of `columns`, and are
 * listed as the user moved them. */
export interface GridArea {
  rows: number[];
  columns: number[];
}

/** The selected cell, by row and by column in the order of `columns`, the selected rows, and every selected cell. */
export interface GridPick {
  cell: { row: number; column: number } | null;
  rows: number[];
  /** The selected rows whole, or the selected columns whole, or the cells of the selected range; `null` for none. */
  area: GridArea | null;
}

/** What the grid needs for editing. Columns are counted in the order of `columns`, not as the user moved them. */
export interface GridEditing {
  /** Whether the cell can be edited. */
  editable: (row: number, column: number) => boolean;
  /** How the cell is marked, or `null`. */
  mark: (row: number, column: number) => CellMark | null;
  /** The user entered `text` in the cell. */
  onEdit: (row: number, column: number, text: string) => void;
}

/** What a NULL cell draws: the SQL keyword, in the muted italic style that no value has. */
export const NULL_TEXT = "NULL";
/** What a new row's cell without a value draws: it gets the column's default. */
export const DEFAULT_TEXT = "DEFAULT";

const NULL_KIND = "noila-null";

interface NullCellData {
  readonly kind: typeof NULL_KIND;
  /** The keyword: NULL, or DEFAULT for a new row's cell without a value. */
  readonly text?: string;
}

type NullCell = CustomCell<NullCellData>;

const NULL_DATA: NullCellData = { kind: NULL_KIND };

/**
 * Draws SQL NULL: "NULL" in italic and in the muted text color, so that it differs from the text "NULL". A new row's
 * cell without a value draws "DEFAULT" so.
 */
export const nullCellRenderer: CustomRenderer<NullCell> = {
  kind: GridCellKind.Custom,
  isMatch: (cell: CustomCell): cell is NullCell =>
    (cell.data as Partial<NullCellData>).kind === NULL_KIND,
  draw: (args, cell) => {
    const { ctx, theme } = args;
    ctx.save();
    ctx.font = `italic ${theme.baseFontStyle} ${theme.fontFamily}`;
    drawTextCell(
      { ...args, theme: { ...theme, textDark: theme.textLight } },
      cell.data.text ?? NULL_TEXT,
    );
    ctx.restore();
  },
};

const DEFAULT_DATA: NullCellData = { kind: NULL_KIND, text: DEFAULT_TEXT };

const NUMBER_KIND = "noila-number";

interface NumberCellData {
  readonly kind: typeof NUMBER_KIND;
  readonly text: string;
}

type NumberCell = CustomCell<NumberCellData>;

/**
 * Draws a number on the right, or on the left when it is wider than its cell: the canvas cuts text at the cell's
 * edge, and a number cut on its left would lose its sign and its first digits.
 */
export const numberCellRenderer: CustomRenderer<NumberCell> = {
  kind: GridCellKind.Custom,
  isMatch: (cell: CustomCell): cell is NumberCell =>
    (cell.data as Partial<NumberCellData>).kind === NUMBER_KIND,
  draw: (args, cell) => {
    const { ctx, rect, theme } = args;
    const { text } = cell.data;
    const fits = ctx.measureText(text).width <= rect.width - 2 * theme.cellHorizontalPadding;
    drawTextCell(args, text, fits ? "right" : "left");
  },
};

const RENDERERS = [nullCellRenderer, numberCellRenderer];

/**
 * The library's own copy is off: it would copy what screen readers hear, such as "NULL, no value". `onCopy` copies in
 * Noila's formats (ADR-0034). Delete does not clear cells: NULL and deleting rows are the data tab's own actions.
 */
const KEYBINDINGS = { copy: false, cut: false, paste: false, delete: false } as const;

const HEADER_HEIGHT = 44;
/** The arrows of a sorted column's header. */
export const SORT_UP = "↑";
export const SORT_DOWN = "↓";
const ROW_HEIGHT = 30;
const MIN_WIDTH = 60;
const MAX_WIDTH = 600;

/** The first width for the values of a date or time type: enough for six fraction digits. */
const TEMPORAL_WIDTHS: Readonly<Record<string, number>> = {
  DATE: 110,
  TIME: 140,
  DATETIME: 210,
  TIMESTAMP: 210,
};

/** The rows whose values {@link initialWidth} measures. */
export const MEASURED_ROWS = 100;

/** About the width of one character of the grid's 13 px font, and the cell's padding on both sides. */
const CHARACTER_WIDTH = 7.5;
const PADDING = 24;

/**
 * A column's first width: enough for its name and type, and for the longest of `values`, the drawn text of its
 * first rows. Without values, enough for the values of its kind. At most 320 px; the user can widen it.
 */
export function initialWidth(
  column: DataGridColumn,
  label: string,
  values: readonly string[] = [],
): number {
  const layout = columnLayout(column.typeName);
  const forKind =
    layout === "number"
      ? 90
      : layout === "temporal"
        ? (TEMPORAL_WIDTHS[baseType(column.typeName)] ?? 210)
        : 180;
  const longest = Math.max(0, ...values.map((value) => value.length));
  const forValues = values.length === 0 ? forKind : Math.ceil(CHARACTER_WIDTH * longest) + PADDING;
  const forHeader =
    Math.ceil(CHARACTER_WIDTH * Math.max(column.name.length, label.length)) + PADDING;
  return Math.min(320, Math.max(MIN_WIDTH, forValues, forHeader));
}

/** The drawn text of column `index` in the first loaded rows, for {@link initialWidth}. */
function firstValues(
  column: DataGridColumn,
  index: number,
  rowCount: number,
  getRow: DataGridProps["getRow"],
): string[] {
  const values: string[] = [];
  for (let row = 0; row < Math.min(rowCount, MEASURED_ROWS); row += 1) {
    const cell = getRow(row)?.[index];
    if (cell !== undefined) {
      const view = cellView(cell, column);
      values.push(view.kind === "null" ? NULL_TEXT : view.text);
    }
  }
  return values;
}

/** `order` with the item at `from` moved to `to`. */
export function moved(order: readonly number[], from: number, to: number): number[] {
  const next = [...order];
  const [item] = next.splice(from, 1);
  if (item !== undefined) {
    next.splice(to, 0, item);
  }
  return next;
}

/** A text cell holding `text`, as the editor hands a value to the grid. */
function textCell(text: string): TextCell {
  return { kind: GridCellKind.Text, data: text, displayData: text, allowOverlay: true };
}

/**
 * The cell editor: a text box with the cell's value, or with the key that the user typed to start editing. Enter
 * keeps the value, Shift+Enter starts a new line, and Escape drops it; the grid handles those keys.
 */
function CellEditor({
  onChange,
  initialValue,
  target,
  text,
  label,
}: Parameters<ProvideEditorComponent<GridCell>>[0] & { text: string; label: string }) {
  const [draft, setDraft] = useState(() => initialValue ?? text);
  useEffect(() => {
    // A key typed to start editing replaces the value, so Enter keeps it even without another key.
    if (initialValue !== undefined) {
      onChange(textCell(initialValue));
    }
    // Only when the editor opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the editor opens once per cell
  }, []);
  return (
    <textarea
      aria-label={label}
      // The editor opens where the user is working, so focus goes to it, with the caret after the value: a key typed
      // to open the editor is followed by the next keys.
      ref={(element) => {
        if (element !== null && document.activeElement !== element) {
          element.focus();
          element.setSelectionRange(element.value.length, element.value.length);
        }
      }}
      className="block w-full resize-none bg-background px-2 py-1 text-[13px] text-foreground outline-none"
      style={{ minWidth: target.width, minHeight: target.height }}
      rows={Math.min(8, Math.max(1, draft.split("\n").length))}
      value={draft}
      onChange={(event) => {
        setDraft(event.target.value);
        onChange(textCell(keepLineBreaks(text, event.target.value)));
      }}
    />
  );
}

/** The numbers from `start`, `count` of them. */
function span(start: number, count: number): number[] {
  return Array.from({ length: count }, (_, index) => start + index);
}

/** The cells of `selection` in a grid of `rowCount` rows, whose columns the user put in `order`. */
export function selectedArea(
  selection: GridSelection,
  order: readonly number[],
  rowCount: number,
): GridArea | null {
  const place = (columns: number[]) =>
    columns.flatMap((column) => {
      const index = order[column];
      return index === undefined ? [] : [index];
    });
  const rows = selection.rows.toArray().filter((row) => row < rowCount);
  if (rows.length > 0) {
    return { rows, columns: [...order] };
  }
  const columns = selection.columns.toArray();
  if (columns.length > 0) {
    return { rows: span(0, rowCount), columns: place(columns) };
  }
  const range = selection.current?.range;
  return range === undefined
    ? null
    : {
        rows: span(range.y, range.height).filter((row) => row < rowCount),
        columns: place(span(range.x, range.width)),
      };
}

const NO_SELECTION: GridSelection = {
  columns: CompactSelection.empty(),
  rows: CompactSelection.empty(),
};

function Grid({
  columns,
  rowCount,
  getRow,
  sessionTimeZone,
  label,
  sort = null,
  onHeaderClick,
  onPick,
  onCopy,
  editing,
}: DataGridProps) {
  const { t } = useTranslation();
  const theme = useGridTheme();
  const labels = useMemo(
    () => columns.map((column) => typeLabel(column.typeName, sessionTimeZone)),
    [columns, sessionTimeZone],
  );
  const [widths, setWidths] = useState(() =>
    columns.map((column, index) =>
      initialWidth(
        column,
        labels[index] ?? column.typeName,
        firstValues(column, index, rowCount, getRow),
      ),
    ),
  );
  const [order, setOrder] = useState(() => columns.map((_, index) => index));
  const [mono] = useState(() => monoFontFamily());
  // A new result's rows are other rows: the selection of the old ones does not carry over.
  const [selected, setSelected] = useState({ columns, selection: NO_SELECTION });
  const selection = selected.columns === columns ? selected.selection : NO_SELECTION;
  const nullDescription = t("grid.nullDescription");

  const gridColumns = useMemo<GridColumn[]>(
    () =>
      order.map((index) => {
        const column = columns[index];
        const name = column?.name ?? "";
        const binary = column !== undefined && columnLayout(column.typeName) === "binary";
        const sorted = sort !== null && sort.column === name;
        return {
          id: String(index),
          // The title is what screen readers hear in the header; the header draws the name and an arrow.
          title: sorted
            ? t(sort.descending ? "grid.sortedDescending" : "grid.sortedAscending", { name })
            : name,
          width: widths[index] ?? MIN_WIDTH,
          ...(binary ? { themeOverride: { fontFamily: mono } } : {}),
        };
      }),
    [columns, order, widths, mono, sort, t],
  );

  const getCellContent = useCallback(
    ([col, row]: Item): GridCell => {
      const index = order[col];
      const column = index === undefined ? undefined : columns[index];
      const cell = index === undefined ? undefined : getRow(row)?.[index];
      if (index === undefined || column === undefined || cell === undefined) {
        return { kind: GridCellKind.Loading, allowOverlay: false };
      }
      const mark = editing?.mark(row, index) ?? null;
      const editable =
        mark !== "deleted" && editing?.editable(row, index) === true && editText(cell) !== null;
      const marked = {
        allowOverlay: editable,
        readonly: !editable,
        ...(mark === null
          ? {}
          : {
              themeOverride: {
                bgCell:
                  mark === "changed"
                    ? theme.bgChanged
                    : mark === "deleted"
                      ? theme.bgDeleted
                      : theme.bgInserted,
              },
            }),
      };
      // Screen readers hear the mark after the value.
      const heard = (text: string) =>
        mark === null ? text : t(`grid.marks.${mark}`, { value: text });
      if (mark === "default") {
        return {
          kind: GridCellKind.Custom,
          data: DEFAULT_DATA,
          copyData: heard(t("grid.defaultDescription")),
          ...marked,
        };
      }
      const view = cellView(cell, column);
      if (view.kind === "null") {
        // The library reads a custom cell's copyData to screen readers; nothing copies it (KEYBINDINGS).
        return {
          kind: GridCellKind.Custom,
          data: NULL_DATA,
          copyData: heard(nullDescription),
          ...marked,
        };
      }
      if (view.align === "right") {
        return {
          kind: GridCellKind.Custom,
          data: { kind: NUMBER_KIND, text: view.text },
          copyData: heard(view.accessibleText),
          ...marked,
        };
      }
      return {
        kind: GridCellKind.Text,
        data: heard(view.accessibleText),
        displayData: view.text,
        contentAlign: view.align,
        ...marked,
      };
    },
    [columns, order, getRow, nullDescription, editing, theme, t],
  );

  const provideEditor = useCallback<ProvideEditorCallback<GridCell>>(
    (cell) => {
      const location = cell.location;
      if (editing === undefined || location === undefined) {
        return undefined;
      }
      // The editor's location counts the row numbers' column, unlike the grid's other callbacks.
      const [shownCol, row] = location;
      const index = order[shownCol - 1];
      const value = index === undefined ? undefined : getRow(row)?.[index];
      const text = value === undefined ? null : editText(value);
      if (index === undefined || text === null) {
        return undefined;
      }
      const label = t("grid.editorLabel", { name: columns[index]?.name ?? "" });
      return {
        editor: (props) => <CellEditor {...props} text={text} label={label} />,
        disablePadding: true,
      };
    },
    [editing, order, getRow, columns, t],
  );

  // The header shows the column's name and, below it, its type, in the app's font; a sorted column has an arrow.
  const drawHeader = useCallback<DrawHeaderCallback>(
    ({ ctx, rect, column, isSelected, isHovered }) => {
      const index = Number(column.id);
      const name = columns[index]?.name ?? "";
      const arrow = sort?.column === name ? (sort.descending ? SORT_DOWN : SORT_UP) : null;
      ctx.save();
      if (isSelected || isHovered) {
        ctx.fillStyle = isSelected ? theme.accentColor : theme.bgHeaderHovered;
        ctx.fillRect(rect.x, rect.y, rect.width, rect.height);
      }
      const x = rect.x + 8;
      ctx.textBaseline = "middle";
      ctx.textAlign = "left";
      ctx.fillStyle = isSelected ? theme.textHeaderSelected : theme.textHeader;
      ctx.font = `${theme.headerFontStyle} ${theme.fontFamily}`;
      ctx.fillText(name, x, rect.y + rect.height * 0.36);
      if (arrow !== null) {
        ctx.textAlign = "right";
        ctx.fillText(arrow, rect.x + rect.width - 8, rect.y + rect.height * 0.36);
        ctx.textAlign = "left";
      }
      ctx.fillStyle = isSelected ? theme.textHeaderSelected : theme.textMedium;
      ctx.font = `11px ${theme.fontFamily}`;
      ctx.fillText(labels[index] ?? "", x, rect.y + rect.height * 0.72);
      ctx.restore();
    },
    [columns, labels, sort, theme],
  );

  return (
    <section aria-label={label} className="h-full w-full">
      <DataEditor
        columns={gridColumns}
        rows={rowCount}
        getCellContent={getCellContent}
        customRenderers={RENDERERS}
        drawHeader={drawHeader}
        theme={theme}
        headerHeight={HEADER_HEIGHT}
        rowHeight={ROW_HEIGHT}
        rowMarkers="clickable-number"
        keybindings={KEYBINDINGS}
        gridSelection={selection}
        onGridSelectionChange={(next: GridSelection) => {
          setSelected({ columns, selection: next });
          const picked = next.current?.cell;
          const index = picked === undefined ? undefined : order[picked[0]];
          onPick?.({
            cell:
              picked === undefined || index === undefined
                ? null
                : { row: picked[1], column: index },
            rows: next.rows.toArray(),
            area: selectedArea(next, order, rowCount),
          });
        }}
        onKeyDown={(event) => {
          // By the key's place too: on a Cyrillic layout the same key types another letter.
          const c = event.key.toLowerCase() === "c" || event.rawEvent?.code === "KeyC";
          if (c && (event.ctrlKey || event.metaKey) && !event.shiftKey && !event.altKey) {
            event.cancel();
            onCopy?.();
          }
        }}
        {...(editing === undefined
          ? {}
          : {
              provideEditor,
              onCellEdited: ([col, row]: Item, value: GridCell) => {
                const index = order[col];
                if (index !== undefined && value.kind === GridCellKind.Text) {
                  editing.onEdit(row, index, value.data);
                }
              },
            })}
        minColumnWidth={MIN_WIDTH}
        maxColumnWidth={MAX_WIDTH}
        width="100%"
        height="100%"
        onColumnResize={(_column, size, displayIndex) => {
          const index = order[displayIndex];
          if (index !== undefined) {
            setWidths((current) => current.map((width, at) => (at === index ? size : width)));
          }
        }}
        onColumnMoved={(from, to) => {
          setOrder((current) => moved(current, from, to));
        }}
        onHeaderClicked={(displayIndex) => {
          const index = order[displayIndex];
          const column = index === undefined ? undefined : columns[index];
          if (column !== undefined) {
            onHeaderClick?.(column.name);
          }
        }}
      />
    </section>
  );
}

/**
 * The grid for one result. Its column widths and order are its own, and start again when the columns change, as
 * when another result is shown.
 */
export function DataGrid(props: DataGridProps) {
  const key = props.columns
    .map((column) => `${column.name}\u0000${column.typeName}`)
    .join("\u0001");
  return <Grid key={key} {...props} />;
}
