import { type ReactNode, useEffect, useId, useRef } from "react";
import { cn } from "../lib/utils";

interface ModalProps {
  open: boolean;
  /** Escape, and the dialog's own close buttons, call this; the parent decides whether to close. */
  onClose: () => void;
  title: string;
  children: ReactNode;
  className?: string;
}

/**
 * A modal dialog on the native <dialog> element, like the update dialog: a library modal would inject a <style>
 * element to lock scrolling, which the CSP blocks (ADR-0010). The content is rendered only while it is open, so each
 * opening starts from fresh state.
 */
export function Modal({ open, onClose, title, children, className }: ModalProps) {
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();

  useEffect(() => {
    const dialog = ref.current;
    if (dialog === null) {
      return;
    }
    if (open && !dialog.open) {
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  return (
    <dialog
      ref={ref}
      aria-labelledby={titleId}
      className={cn(
        "m-auto max-h-[85vh] w-[min(28rem,90vw)] flex-col gap-4 rounded-lg border bg-popover p-5 text-sm text-popover-foreground shadow-lg backdrop:bg-black/40 open:flex",
        className,
      )}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
    >
      <h2 id={titleId} className="text-base font-semibold">
        {title}
      </h2>
      {open ? children : null}
    </dialog>
  );
}
