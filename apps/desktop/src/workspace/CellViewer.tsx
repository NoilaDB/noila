// The cell viewer of the data tab (MASTER.md §7.5, T3.6, ADR-0034): a panel with the selected cell's whole value as
// text, JSON, a hex dump or an image, in which the value can be edited as text or as bytes. An edit is staged at once,
// like one in the grid; the data tab holds the edits and reads whole binary values. This component only shows them.

import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import type { Cell, ResultColumnItem } from "../ipc/bindings";
import { FailureMessage } from "../ipc/FailureMessage";
import type { Failure } from "../ipc/failure";
import { baseType, editText, geometryType, isCut } from "../results/cell-model";
import {
  formatJson,
  hexDump,
  holdsJson,
  imageType,
  imageUrl,
  keepLineBreaks,
  MAX_DUMP_BYTES,
  mixesLineBreaks,
  spacedHex,
} from "../results/value-view";
import type { Draft } from "./edit-model";

/** How far reading a whole binary value has come: `unread` if the cell was selected before its key was known. */
export type Whole =
  | { kind: "unread" }
  | { kind: "loading" }
  | { kind: "ready"; hex: string }
  | { kind: "failed"; failure: Failure };

/** The largest binary value that is edited as hex digits in a text box. */
export const MAX_EDITED_BYTES = 65_536;

type Mode = "image" | "json" | "text" | "hex" | "bytes";

export interface CellViewerProps {
  id: string;
  /** The selected cell, or `null` for none. */
  selected: {
    column: ResultColumnItem;
    /** The row's number in the grid, counted from 1. */
    row: number;
    /** The cell as the grid shows it, with its staged edit. */
    cell: Cell;
    /** A new row's cell without a value. */
    isDefault: boolean;
    /** What the user entered, if the cell has a staged edit. */
    draft: Draft | undefined;
    /** The whole bytes, when the cell holds only the first ones; `undefined` if they cannot be read. */
    whole: Whole | undefined;
    /** How the cell can be edited now, or `null`. */
    editing: "text" | "hex" | null;
    nullable: boolean;
  } | null;
  onEdit: (draft: Draft) => void;
  /** Drops the cell's staged edit. */
  onUndo: () => void;
  /** Reads the whole bytes again after a failure. */
  onRetry: () => void;
}

export function CellViewer({ id, selected, onEdit, onUndo, onRetry }: CellViewerProps) {
  const { t } = useTranslation();
  return (
    <section
      id={id}
      aria-label={t("data.viewer.label")}
      className="flex h-2/5 min-h-40 shrink-0 flex-col border-t"
    >
      {selected === null ? (
        <p className="p-3 text-xs text-muted-foreground">{t("data.viewer.none")}</p>
      ) : (
        <SelectedCell selected={selected} onEdit={onEdit} onUndo={onUndo} onRetry={onRetry} />
      )}
    </section>
  );
}

function SelectedCell({
  selected,
  onEdit,
  onUndo,
  onRetry,
}: Omit<CellViewerProps, "id" | "selected"> & {
  selected: NonNullable<CellViewerProps["selected"]>;
}) {
  const { t } = useTranslation();
  const [chosen, setChosen] = useState<Mode | null>(null);
  const { column, cell, isDefault, draft, whole, editing } = selected;
  const text = editText(cell);
  const bytes = cell !== null && typeof cell === "object" && !Array.isArray(cell) ? cell : null;
  const cut = isCut(cell);
  const hex =
    bytes === null ? null : cut ? (whole?.kind === "ready" ? whole.hex : null) : bytes.preview;
  const image = hex === null ? null : imageType(hex);
  const empty = isDefault || cell === null;
  const editsBytes =
    editing === "hex" && hex !== null && bytes !== null && bytes.byteLength <= MAX_EDITED_BYTES;

  const isJson = baseType(column.typeName) === "JSON";
  const offersJson = useMemo(() => text !== null && (isJson || holdsJson(text)), [text, isJson]);
  let modes: Mode[] = [];
  if (!empty) {
    if (bytes !== null) {
      modes = [...(image === null ? [] : ["image" as const]), "hex"];
      if (editsBytes) {
        modes.push("bytes");
      }
    } else if (typeof cell === "string" && editing === "hex") {
      // Staged text that is not whole bytes yet.
      modes = ["bytes"];
    } else {
      modes = isJson ? ["json", "text"] : offersJson ? ["text", "json"] : ["text"];
    }
  }
  const mode = chosen !== null && modes.includes(chosen) ? chosen : modes[0];

  const size =
    bytes !== null
      ? t("data.viewer.bytes", { count: bytes.byteLength })
      : text === null || empty
        ? null
        : t("data.viewer.characters", { count: Array.from(text).length });

  return (
    <>
      <div className="flex shrink-0 flex-wrap items-center gap-2 border-b px-3 py-1.5 text-xs">
        <span className="min-w-0 truncate select-text">
          <strong className="font-semibold">{column.name}</strong> · {column.typeName} ·{" "}
          {t("data.viewer.row", { row: selected.row })}
          {size === null ? null : ` · ${size}`}
          {bytes !== null && "srid" in bytes
            ? ` · ${geometryType(bytes.preview) ?? "GEOMETRY"}, SRID ${String(bytes.srid)}`
            : null}
        </span>
        <span className="flex-1" />
        {modes.length > 1 ? (
          <div role="group" aria-label={t("data.viewer.view")} className="flex gap-1">
            {modes.map((one) => (
              <Button
                key={one}
                size="xs"
                variant={one === mode ? "secondary" : "ghost"}
                aria-pressed={one === mode}
                onClick={() => {
                  setChosen(one);
                }}
              >
                {t(`data.viewer.modes.${one}`)}
              </Button>
            ))}
          </div>
        ) : null}
        {editing !== null && !isDefault && cell !== null && selected.nullable ? (
          <Button
            size="xs"
            variant="outline"
            disabled={cut && hex === null}
            onClick={() => {
              onEdit(null);
            }}
          >
            {t("data.edit.setNull")}
          </Button>
        ) : null}
        {draft === undefined ? null : (
          <Button size="xs" variant="outline" onClick={onUndo}>
            {t("data.viewer.undo")}
          </Button>
        )}
      </div>
      <div className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto p-3 text-xs">
        {empty ? (
          <div className="flex items-center gap-3">
            <span className="text-muted-foreground italic">{isDefault ? "DEFAULT" : "NULL"}</span>
            {editing === null ? null : (
              <Button
                size="xs"
                variant="outline"
                onClick={() => {
                  setChosen(editing === "hex" ? "bytes" : "text");
                  onEdit("");
                }}
              >
                {t("data.viewer.enter")}
              </Button>
            )}
          </div>
        ) : null}
        {cut ? <CutNote whole={whole} onRetry={onRetry} /> : null}
        {mode === "text" && text !== null ? (
          <TextValue
            key={`${String(selected.row)}:${column.name}`}
            label={t("grid.editorLabel", { name: column.name })}
            text={text}
            readOnly={editing !== "text"}
            onEdit={onEdit}
          />
        ) : null}
        {mode === "json" && text !== null ? <JsonValue text={text} /> : null}
        {mode === "hex" && bytes !== null ? (
          <>
            {(hex ?? bytes.preview).length > MAX_DUMP_BYTES * 2 ? (
              <p className="text-muted-foreground">
                {t("data.viewer.dumpCut", { count: MAX_DUMP_BYTES })}
              </p>
            ) : null}
            {editing === "hex" && bytes.byteLength > MAX_EDITED_BYTES ? (
              <p className="text-muted-foreground">
                {t("data.viewer.tooLongToEdit", { count: MAX_EDITED_BYTES })}
              </p>
            ) : null}
            <pre
              aria-label={t("data.viewer.modes.hex")}
              // Focusable, so that the keyboard can scroll it.
              tabIndex={0}
              className="font-mono select-text"
            >
              {hexDump(hex ?? bytes.preview)}
            </pre>
          </>
        ) : null}
        {mode === "bytes" ? (
          <BytesValue
            key={`${String(selected.row)}:${column.name}`}
            label={t("data.viewer.bytesLabel", { name: column.name })}
            text={typeof draft === "string" ? draft : spacedHex(hex ?? "")}
            valid={bytes !== null}
            onEdit={onEdit}
          />
        ) : null}
        {mode === "image" && hex !== null && image !== null ? (
          <ImageValue key={hex} hex={hex} type={image} name={column.name} />
        ) : null}
      </div>
    </>
  );
}

/** Why the panel does not show the whole value yet. */
function CutNote({ whole, onRetry }: { whole: Whole | undefined; onRetry: () => void }) {
  const { t } = useTranslation();
  if (whole === undefined) {
    return <p role="note">{t("data.viewer.noKey")}</p>;
  }
  switch (whole.kind) {
    case "ready":
      return null;
    case "unread":
      return (
        <Button variant="outline" size="xs" className="self-start" onClick={onRetry}>
          {t("data.viewer.read")}
        </Button>
      );
    case "loading":
      return (
        <p role="status" className="text-muted-foreground">
          {t("tree.status.loading")}
        </p>
      );
    case "failed":
      return (
        <div className="flex flex-col gap-2">
          <FailureMessage failure={whole.failure} />
          <Button variant="outline" size="xs" className="self-start" onClick={onRetry}>
            {t("common.tryAgain")}
          </Button>
        </div>
      );
  }
}

const BOX =
  "min-h-20 w-full flex-1 resize-none rounded-md border bg-background p-2 font-mono text-xs text-foreground";

function TextValue({
  label,
  text,
  readOnly,
  onEdit,
}: {
  label: string;
  text: string;
  readOnly: boolean;
  onEdit: (text: string) => void;
}) {
  const { t } = useTranslation();
  // The line breaks of the value as it was when the panel showed it first.
  const [original] = useState(text);
  return (
    <>
      {!readOnly && mixesLineBreaks(original) ? (
        <p role="note">{t("data.viewer.mixedLineBreaks")}</p>
      ) : null}
      <textarea
        aria-label={label}
        className={BOX}
        spellCheck={false}
        readOnly={readOnly}
        value={text}
        onChange={(event) => {
          onEdit(keepLineBreaks(original, event.target.value));
        }}
      />
    </>
  );
}

function JsonValue({ text }: { text: string }) {
  const { t } = useTranslation();
  const formatted = useMemo(() => formatJson(text), [text]);
  if (formatted === null) {
    return <p role="alert">{t("data.viewer.notJson")}</p>;
  }
  return (
    <pre
      aria-label={t("data.viewer.modes.json")}
      // Focusable, so that the keyboard can scroll it.
      tabIndex={0}
      className="font-mono break-words whitespace-pre-wrap select-text"
    >
      {formatted}
    </pre>
  );
}

function BytesValue({
  label,
  text,
  valid,
  onEdit,
}: {
  label: string;
  text: string;
  valid: boolean;
  onEdit: (text: string) => void;
}) {
  const { t } = useTranslation();
  return (
    <>
      <p className={valid ? "text-muted-foreground" : "text-destructive"}>
        {t("data.viewer.bytesHint")}
      </p>
      <textarea
        aria-label={label}
        aria-invalid={!valid}
        className={BOX}
        spellCheck={false}
        value={text}
        onChange={(event) => {
          onEdit(event.target.value);
        }}
      />
    </>
  );
}

function ImageValue({ hex, type, name }: { hex: string; type: string; name: string }) {
  const { t } = useTranslation();
  const [broken, setBroken] = useState(false);
  const url = useMemo(() => imageUrl(hex, type), [hex, type]);
  if (broken) {
    return <p role="alert">{t("data.viewer.brokenImage")}</p>;
  }
  return (
    <img
      src={url}
      alt={t("data.viewer.imageLabel", { name })}
      className="min-h-0 max-w-full flex-1 self-start object-contain object-left-top"
      onError={() => {
        setBroken(true);
      }}
    />
  );
}
