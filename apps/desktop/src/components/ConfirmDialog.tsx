import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Modal } from "./Modal";
import { Button } from "./ui/button";

interface ConfirmDialogProps {
  open: boolean;
  title: string;
  message: string;
  confirmLabel: string;
  /** Runs the action. Resolves to an error message to show, or `null` when it succeeded and the dialog closes. */
  onConfirm: () => Promise<string | null>;
  onClose: () => void;
}

/** Asks before a destructive action, and shows its error if it fails. */
export function ConfirmDialog({
  open,
  title,
  message,
  confirmLabel,
  onConfirm,
  onClose,
}: ConfirmDialogProps) {
  return (
    <Modal open={open} onClose={onClose} title={title}>
      <ConfirmContent
        message={message}
        confirmLabel={confirmLabel}
        onConfirm={onConfirm}
        onClose={onClose}
      />
    </Modal>
  );
}

function ConfirmContent({
  message,
  confirmLabel,
  onConfirm,
  onClose,
}: Omit<ConfirmDialogProps, "open" | "title">) {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  return (
    <>
      <p>{message}</p>
      {error === null ? null : (
        <p role="alert" className="text-destructive">
          {error}
        </p>
      )}
      <div className="flex justify-end gap-2">
        <Button variant="outline" size="sm" disabled={busy} onClick={onClose}>
          {t("common.cancel")}
        </Button>
        <Button
          variant="destructive"
          size="sm"
          disabled={busy}
          onClick={() => {
            setBusy(true);
            setError(null);
            void onConfirm().then((failure) => {
              setBusy(false);
              if (failure === null) {
                onClose();
              } else {
                setError(failure);
              }
            });
          }}
        >
          {confirmLabel}
        </Button>
      </div>
    </>
  );
}
