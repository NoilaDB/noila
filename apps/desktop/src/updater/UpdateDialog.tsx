import { CircleCheckIcon, LoaderCircleIcon, TriangleAlertIcon } from "lucide-react";
import { type ReactNode, useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import { commands } from "../ipc/bindings";
import { Markdown } from "../markdown/Markdown";
import { checkNow, closeDialog, install } from "./update-actions";
import { type UpdateFailure, type UpdateInfo, updateOf, useUpdateStore } from "./update-store";

const FAILURE_MESSAGES = {
  UPDATE_CHECK_FAILED: "update.errors.checkFailed",
  UPDATE_DOWNLOAD_FAILED: "update.errors.downloadFailed",
  UPDATE_SIGNATURE_INVALID: "update.errors.signatureInvalid",
  UPDATE_INSTALL_FAILED: "update.errors.installFailed",
  UPDATE_NONE_PENDING: "update.errors.nonePending",
} as const;

function failureMessageKey(failure: UpdateFailure) {
  return failure.code in FAILURE_MESSAGES
    ? FAILURE_MESSAGES[failure.code as keyof typeof FAILURE_MESSAGES]
    : "update.errors.unknown";
}

/** The release date in the UI language, or `null` when the manifest has none or it cannot be read. */
function formatDate(date: string | null, language: string): string | null {
  if (date === null) {
    return null;
  }
  const time = new Date(date);
  if (Number.isNaN(time.getTime())) {
    return null;
  }
  return new Intl.DateTimeFormat(language, { dateStyle: "long" }).format(time);
}

/** The new version, the running one, the date and the release notes. */
function UpdateDetails({ update }: { update: UpdateInfo }) {
  const { t, i18n } = useTranslation();
  const [linkFailed, setLinkFailed] = useState(false);
  const date = formatDate(update.date, i18n.language);

  return (
    <div className="flex min-h-0 flex-col gap-3">
      <div className="space-y-1">
        <p className="font-medium">{t("update.dialog.available", { version: update.version })}</p>
        <p className="text-muted-foreground">
          {t("update.dialog.currentVersion", { version: update.currentVersion })}
          {date === null ? null : <> {t("update.dialog.released", { date })}</>}
        </p>
      </div>
      <section
        aria-label={t("update.dialog.notes")}
        className="min-h-0 overflow-y-auto rounded-md border p-3"
      >
        {update.notes === null ? (
          <p className="text-muted-foreground">{t("update.dialog.noNotes")}</p>
        ) : (
          <Markdown
            source={update.notes}
            onOpenLink={(href) => {
              setLinkFailed(false);
              commands.openExternalLink(href).catch(() => {
                setLinkFailed(true);
              });
            }}
          />
        )}
      </section>
      {linkFailed ? (
        <p role="alert" className="text-destructive">
          {t("update.dialog.linkFailed")}
        </p>
      ) : null}
    </div>
  );
}

function Failure({ failure }: { failure: UpdateFailure }) {
  const { t } = useTranslation();
  return (
    <div role="alert" className="flex gap-2">
      <TriangleAlertIcon aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-destructive" />
      <div className="space-y-1">
        <p>{t(failureMessageKey(failure))}</p>
        {failure.detail === undefined ? null : (
          <p className="text-xs break-words text-muted-foreground select-text">{failure.detail}</p>
        )}
      </div>
    </div>
  );
}

function Status({ icon, children }: { icon: ReactNode; children: ReactNode }) {
  return (
    <p role="status" className="flex items-center gap-2">
      {icon}
      {children}
    </p>
  );
}

/** The dialog's body and buttons for the current phase. */
function DialogContent() {
  const { t } = useTranslation();
  const phase = useUpdateStore((state) => state.phase);
  const update = updateOf(phase);

  let body: ReactNode;
  let buttons: ReactNode;
  const close = (
    <Button
      variant="outline"
      size="sm"
      onClick={() => {
        closeDialog();
      }}
    >
      {t("update.dialog.close")}
    </Button>
  );

  switch (phase.kind) {
    case "idle":
    case "checking":
      body = (
        <Status icon={<LoaderCircleIcon aria-hidden="true" className="size-4 animate-spin" />}>
          {t("update.dialog.checking")}
        </Status>
      );
      buttons = close;
      break;
    case "upToDate":
      body = (
        <Status icon={<CircleCheckIcon aria-hidden="true" className="size-4 text-primary" />}>
          {t("update.dialog.upToDate", { version: __APP_VERSION__ })}
        </Status>
      );
      buttons = close;
      break;
    case "available":
      body = (
        <>
          <UpdateDetails update={phase.update} />
          <p className="text-muted-foreground">{t("update.dialog.restartNotice")}</p>
        </>
      );
      buttons = (
        <>
          <Button
            variant="outline"
            size="sm"
            onClick={() => {
              closeDialog();
            }}
          >
            {t("update.dialog.later")}
          </Button>
          <Button
            size="sm"
            onClick={() => {
              void install();
            }}
          >
            {t("update.dialog.install")}
          </Button>
        </>
      );
      break;
    case "installing":
      body = (
        <>
          <UpdateDetails update={phase.update} />
          <Status icon={<LoaderCircleIcon aria-hidden="true" className="size-4 animate-spin" />}>
            {t("update.dialog.installing")}
          </Status>
        </>
      );
      buttons = (
        <Button size="sm" disabled>
          {t("update.dialog.install")}
        </Button>
      );
      break;
    case "failed":
      body = (
        <>
          {update === undefined ? null : <UpdateDetails update={update} />}
          <Failure failure={phase.failure} />
        </>
      );
      buttons = (
        <>
          {close}
          <Button
            size="sm"
            onClick={() => {
              void (update === undefined ? checkNow() : install());
            }}
          >
            {t("update.dialog.retry")}
          </Button>
        </>
      );
      break;
  }

  return (
    <>
      <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-hidden">{body}</div>
      <div className="flex justify-end gap-2">{buttons}</div>
    </>
  );
}

/**
 * The update dialog (MASTER.md §9.2): the result of a check, the new version with its date and release notes, and
 * "Install and restart". A native modal <dialog>: a library modal would inject a <style> element to lock
 * scrolling, which the CSP blocks (ADR-0010).
 */
export function UpdateDialog() {
  const { t } = useTranslation();
  const open = useUpdateStore((state) => state.dialogOpen);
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
      className="m-auto max-h-[80vh] w-[min(36rem,90vw)] flex-col gap-4 rounded-lg border bg-popover p-5 text-sm text-popover-foreground shadow-lg backdrop:bg-black/40 open:flex"
      onCancel={(event) => {
        // Escape: closing goes through the store, which keeps the dialog open during an install.
        event.preventDefault();
        closeDialog();
      }}
    >
      <h2 id={titleId} className="text-base font-semibold">
        {t("update.dialog.title")}
      </h2>
      {open ? <DialogContent /> : null}
    </dialog>
  );
}
