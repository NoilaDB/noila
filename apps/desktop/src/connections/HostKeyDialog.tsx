import { ShieldQuestionIcon } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Modal } from "../components/Modal";
import { Button } from "../components/ui/button";
import { commands } from "../ipc/bindings";
import { FailureMessage } from "../ipc/FailureMessage";
import { type Failure, failureOf } from "../ipc/failure";
import { finishHostKeyRequest, type HostKeyPrompt, useHostKeyStore } from "./host-key-store";

/**
 * Asks whether to trust an SSH server's host key that no `known_hosts` file records (MASTER.md §7.9): shows the
 * server, the key type and the SHA-256 fingerprint, for the user to compare with the one the server's administrator
 * gives. Trusting records the key in the app's own `known_hosts` file; nothing is sent to the server before that.
 */
export function HostKeyDialog() {
  const { t } = useTranslation();
  const request = useHostKeyStore((state) => state.request);
  return (
    <Modal
      open={request !== null}
      onClose={() => {
        finishHostKeyRequest(false);
      }}
      title={t("hostKey.title")}
      className="w-[min(32rem,92vw)]"
    >
      {request === null ? null : <HostKeyForm key={request.prompt.token} prompt={request.prompt} />}
    </Modal>
  );
}

function HostKeyForm({ prompt }: { prompt: HostKeyPrompt }) {
  const { t } = useTranslation();
  const [failure, setFailure] = useState<Failure | null>(null);
  const [busy, setBusy] = useState(false);

  const trust = () => {
    setFailure(null);
    setBusy(true);
    commands.trustSshHostKey(prompt.token).then(
      () => {
        finishHostKeyRequest(true);
      },
      (error: unknown) => {
        setBusy(false);
        setFailure(failureOf(error));
      },
    );
  };

  return (
    <div className="flex flex-col gap-3">
      <div className="flex gap-2">
        <ShieldQuestionIcon aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
        <p>{t("hostKey.intro", { server: prompt.server })}</p>
      </div>
      <dl className="grid grid-cols-[7rem_1fr] gap-x-3 gap-y-1 select-text">
        <dt className="text-muted-foreground">{t("hostKey.server")}</dt>
        <dd className="break-all">{prompt.server}</dd>
        <dt className="text-muted-foreground">{t("hostKey.keyType")}</dt>
        <dd className="break-all">{prompt.keyType}</dd>
        <dt className="text-muted-foreground">{t("hostKey.fingerprint")}</dt>
        <dd className="font-mono text-xs break-all">{prompt.fingerprint}</dd>
      </dl>
      <p className="text-muted-foreground">{t("hostKey.compare")}</p>
      {prompt.knownTypes.length === 0 ? null : (
        <p role="note" className="font-medium">
          {t("hostKey.otherTypes", { types: prompt.knownTypes.join(", ") })}
        </p>
      )}
      {failure === null ? null : <FailureMessage failure={failure} />}
      <div className="flex justify-end gap-2">
        {/* First in the dialog, so that showModal() focuses it: Enter does not trust a key by accident. */}
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={busy}
          onClick={() => {
            finishHostKeyRequest(false);
          }}
        >
          {t("common.cancel")}
        </Button>
        <Button type="button" size="sm" disabled={busy} onClick={trust}>
          {t("hostKey.trust")}
        </Button>
      </div>
    </div>
  );
}
