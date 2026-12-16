// The data tab's controls for staged edits (MASTER.md §7.5, T3.4, ADR-0032): the toolbar, and the dialog that shows
// the edits' SQL before they are applied. The data tab holds the edits; these components only show them.

import { PlusIcon, RotateCcwIcon, Trash2Icon, Undo2Icon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Modal } from "../components/Modal";
import { Button } from "../components/ui/button";
import type { EditStatementItem } from "../ipc/bindings";

interface EditBarProps {
  /** The rows with staged edits. */
  count: number;
  /** An apply runs. */
  busy: boolean;
  /** What the delete button does to the selected rows, or `null` when no row is selected. */
  deleting: "delete" | "restore" | null;
  /** Whether the selected cell can be set to NULL. */
  canSetNull: boolean;
  onAddRow: () => void;
  onDelete: () => void;
  onSetNull: () => void;
  onDiscard: () => void;
  onPreview: () => void;
  onApply: () => void;
}

/** The toolbar of a data tab whose rows can be edited. */
export function EditBar({
  count,
  busy,
  deleting,
  canSetNull,
  onAddRow,
  onDelete,
  onSetNull,
  onDiscard,
  onPreview,
  onApply,
}: EditBarProps) {
  const { t } = useTranslation();
  const none = count === 0;
  return (
    <div
      role="toolbar"
      aria-label={t("data.edit.toolbar")}
      className="flex shrink-0 flex-wrap items-center gap-2 border-b px-3 py-1.5 text-xs"
    >
      <Button variant="outline" size="xs" disabled={busy} onClick={onAddRow}>
        <PlusIcon aria-hidden="true" />
        {t("data.edit.addRow")}
      </Button>
      <Button variant="outline" size="xs" disabled={busy || deleting === null} onClick={onDelete}>
        {deleting === "restore" ? (
          <Undo2Icon aria-hidden="true" />
        ) : (
          <Trash2Icon aria-hidden="true" />
        )}
        {deleting === "restore" ? t("data.edit.restoreRows") : t("data.edit.deleteRows")}
      </Button>
      <Button variant="outline" size="xs" disabled={busy || !canSetNull} onClick={onSetNull}>
        {t("data.edit.setNull")}
      </Button>
      <span className="flex-1" />
      {none ? null : (
        <>
          <span className="text-muted-foreground">{t("data.edit.edited", { count })}</span>
          <span className="text-muted-foreground">{t("data.edit.locked")}</span>
        </>
      )}
      <Button variant="outline" size="xs" disabled={busy || none} onClick={onDiscard}>
        <RotateCcwIcon aria-hidden="true" />
        {t("data.edit.discard")}
      </Button>
      <Button variant="outline" size="xs" disabled={busy || none} onClick={onPreview}>
        {t("data.edit.preview")}
      </Button>
      <Button size="xs" disabled={busy || none} onClick={onApply}>
        {busy ? t("data.edit.applying") : t("data.edit.apply")}
      </Button>
    </div>
  );
}

interface StatementsDialogProps {
  open: boolean;
  title: string;
  intro: string;
  statements: readonly EditStatementItem[];
  /** With it, the dialog has an Apply button that calls it; without it, the dialog only shows the SQL. */
  onApply?: () => void;
  /** The Apply button warns, as on a production connection. */
  warn?: boolean;
  onClose: () => void;
}

/** The SQL that applying the edits runs, in order, with an Apply button or only a Close button. */
export function StatementsDialog({
  open,
  title,
  intro,
  statements,
  onApply,
  warn = false,
  onClose,
}: StatementsDialogProps) {
  const { t } = useTranslation();
  return (
    <Modal open={open} onClose={onClose} title={title} className="w-[min(48rem,92vw)]">
      <p>{intro}</p>
      <ol className="flex min-h-0 flex-col gap-1 overflow-auto">
        {statements.map((statement, index) => (
          <li key={index}>
            <pre className="rounded-md bg-muted px-2 py-1 font-mono text-xs break-all whitespace-pre-wrap select-text">
              {statement.sql};
            </pre>
          </li>
        ))}
      </ol>
      <div className="flex justify-end gap-2">
        <Button variant="outline" size="sm" onClick={onClose}>
          {onApply === undefined ? t("data.edit.close") : t("common.cancel")}
        </Button>
        {onApply === undefined ? null : (
          <Button variant={warn ? "destructive" : "default"} size="sm" onClick={onApply}>
            {t("data.edit.apply")}
          </Button>
        )}
      </div>
    </Modal>
  );
}
