// The data tab's controls for a manual transaction (MASTER.md §7.2, T3.5, ADR-0033): Begin, Commit and Rollback with
// the indicator, what the last of them did, and the question before a tab with an open transaction closes. The data
// tab runs the commands; these components only show them.

import { DatabaseZapIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Modal } from "../components/Modal";
import { Button } from "../components/ui/button";
import { FailureMessage } from "../ipc/FailureMessage";
import type { Failure } from "../ipc/failure";

/** What the last Commit or Rollback did, or why it, or Begin, failed. */
export type TransactionReport =
  { kind: "committed" } | { kind: "rolledBack" } | { kind: "failed"; failure: Failure };

interface TransactionButtonsProps {
  open: boolean;
  /** A command of the tab runs. */
  busy: boolean;
  /** Edits are staged: ending the transaction reads the rows again, which would drop them. */
  staged: boolean;
  onBegin: () => void;
  onCommit: () => void;
  onRollback: () => void;
}

/** Begin, or, while a transaction is open, the indicator with Commit and Rollback. */
export function TransactionButtons({
  open,
  busy,
  staged,
  onBegin,
  onCommit,
  onRollback,
}: TransactionButtonsProps) {
  const { t } = useTranslation();
  if (!open) {
    return (
      <Button variant="outline" size="xs" disabled={busy} onClick={onBegin}>
        {t("data.transaction.begin")}
      </Button>
    );
  }
  const title = staged ? t("data.transaction.staged") : undefined;
  return (
    <div role="group" aria-label={t("data.transaction.label")} className="flex items-center gap-2">
      <span
        role="status"
        className="flex items-center gap-1 rounded-md bg-amber-500/20 px-2 py-0.5 text-xs font-medium text-amber-900 dark:text-amber-200"
      >
        <DatabaseZapIcon aria-hidden="true" className="size-3.5" />
        {t("data.transaction.open")}
      </span>
      <Button size="xs" disabled={busy || staged} title={title} onClick={onCommit}>
        {t("data.transaction.commit")}
      </Button>
      <Button
        variant="outline"
        size="xs"
        disabled={busy || staged}
        title={title}
        onClick={onRollback}
      >
        {t("data.transaction.rollback")}
      </Button>
    </div>
  );
}

/** The lines under the tab's heading: a transaction that ended without the user, and what the last command did. */
export function TransactionNotes({
  ended,
  report,
}: {
  ended: boolean;
  report: TransactionReport | null;
}) {
  const { t } = useTranslation();
  const box = "shrink-0 border-b px-3 py-2 text-xs";
  return (
    <>
      {ended ? (
        <p role="alert" className={`${box} text-destructive`}>
          {t("data.transaction.ended")}
        </p>
      ) : null}
      {report === null ? null : report.kind === "failed" ? (
        <div className={box}>
          <FailureMessage failure={report.failure} />
        </div>
      ) : (
        <p role="status" className={box}>
          {t(`data.transaction.${report.kind}`)}
        </p>
      )}
    </>
  );
}

interface CloseDialogProps {
  open: boolean;
  /** The table's name. */
  name: string;
  /** The rows with staged edits, which closing discards either way. */
  staged: number;
  busy: boolean;
  onCommit: () => void;
  onRollback: () => void;
  onClose: () => void;
}

/** Asks how to end the open transaction before its tab closes (§7.2). */
export function CloseTransactionDialog({
  open,
  name,
  staged,
  busy,
  onCommit,
  onRollback,
  onClose,
}: CloseDialogProps) {
  const { t } = useTranslation();
  return (
    <Modal open={open} onClose={onClose} title={t("data.transaction.closeTitle")}>
      <p>{t("data.transaction.closeMessage", { name })}</p>
      {staged > 0 ? <p>{t("data.transaction.closeStaged", { count: staged })}</p> : null}
      <div className="flex flex-wrap justify-end gap-2">
        <Button variant="outline" size="sm" disabled={busy} onClick={onClose}>
          {t("common.cancel")}
        </Button>
        <Button variant="destructive" size="sm" disabled={busy} onClick={onRollback}>
          {t("data.transaction.rollbackAndClose")}
        </Button>
        <Button size="sm" disabled={busy} onClick={onCommit}>
          {t("data.transaction.commitAndClose")}
        </Button>
      </div>
    </Modal>
  );
}
