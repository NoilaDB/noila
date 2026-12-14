import { TriangleAlertIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { type Failure, failureText } from "./failure";

/** A failed command: the translated message, then Rust's own message and the server's error code, if any. */
export function FailureMessage({ failure }: { failure: Failure }) {
  const { t } = useTranslation();
  const text = failureText(t, failure);
  return (
    <div role="alert" className="flex gap-2">
      <TriangleAlertIcon aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-destructive" />
      <div className="min-w-0 space-y-1">
        <p>{text}</p>
        {failure.message === text ? null : (
          <p className="text-xs break-words text-muted-foreground select-text">{failure.message}</p>
        )}
        {failure.serverCode === undefined ? null : (
          <p className="text-xs text-muted-foreground select-text">
            {t("connections.dialog.serverCode", { code: failure.serverCode })}
          </p>
        )}
      </div>
    </div>
  );
}
