import { type SyntheticEvent, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Modal } from "../components/Modal";
import { Button } from "../components/ui/button";
import { FailureMessage } from "../ipc/FailureMessage";
import { type Failure, failureOf } from "../ipc/failure";
import { inputClass } from "../connections/form";
import { charCount } from "../lib/chars";
import { submitMasterPassword } from "./vault-actions";
import { finishVaultRequest, useVaultStore, type VaultMode } from "./vault-store";

/** The shortest master password for a new vault, as the Rust side checks it. */
export const MIN_MASTER_PASSWORD_CHARS = 8;

/** Asks for a new master password, or for the existing one, when a command needs the vault. */
export function VaultDialog() {
  const { t } = useTranslation();
  const request = useVaultStore((state) => state.request);
  const mode = request?.mode ?? "unlock";
  return (
    <Modal
      open={request !== null}
      onClose={() => {
        finishVaultRequest(false);
      }}
      title={mode === "create" ? t("vault.createTitle") : t("vault.unlockTitle")}
    >
      <VaultForm key={mode} mode={mode} />
    </Modal>
  );
}

function VaultForm({ mode }: { mode: VaultMode }) {
  const { t } = useTranslation();
  const passwordId = useId();
  const repeatId = useId();
  const problemId = useId();
  const [password, setPassword] = useState("");
  const [repeat, setRepeat] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const [failure, setFailure] = useState<Failure | null>(null);
  const [busy, setBusy] = useState(false);

  function submit(event: SyntheticEvent) {
    event.preventDefault();
    setFailure(null);
    if (mode === "create" && charCount(password) < MIN_MASTER_PASSWORD_CHARS) {
      setProblem(t("vault.tooShort", { count: MIN_MASTER_PASSWORD_CHARS }));
      return;
    }
    if (mode === "create" && password !== repeat) {
      setProblem(t("vault.mismatch"));
      return;
    }
    if (password === "") {
      return;
    }
    setProblem(null);
    setBusy(true);
    submitMasterPassword(mode, password).then(
      () => {
        finishVaultRequest(true);
      },
      (error: unknown) => {
        setBusy(false);
        setFailure(failureOf(error));
      },
    );
  }

  return (
    <form className="flex flex-col gap-3" onSubmit={submit}>
      <p>{mode === "create" ? t("vault.createIntro") : t("vault.unlockIntro")}</p>
      {mode === "create" ? <p className="font-medium">{t("vault.createWarning")}</p> : null}
      <label htmlFor={passwordId} className="font-medium">
        {t("vault.masterPassword")}
      </label>
      <input
        id={passwordId}
        type="password"
        autoComplete={mode === "create" ? "new-password" : "current-password"}
        className={inputClass}
        value={password}
        aria-invalid={problem !== null}
        aria-describedby={problem === null ? undefined : problemId}
        disabled={busy}
        onChange={(event) => {
          setPassword(event.target.value);
        }}
      />
      {mode === "create" ? (
        <>
          <label htmlFor={repeatId} className="font-medium">
            {t("vault.repeat")}
          </label>
          <input
            id={repeatId}
            type="password"
            autoComplete="new-password"
            className={inputClass}
            value={repeat}
            disabled={busy}
            onChange={(event) => {
              setRepeat(event.target.value);
            }}
          />
        </>
      ) : null}
      {problem === null ? null : (
        <p id={problemId} className="text-destructive">
          {problem}
        </p>
      )}
      {failure === null ? null : <FailureMessage failure={failure} />}
      <div className="flex justify-end gap-2">
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={busy}
          onClick={() => {
            finishVaultRequest(false);
          }}
        >
          {t("common.cancel")}
        </Button>
        <Button type="submit" size="sm" disabled={busy}>
          {mode === "create" ? t("vault.create") : t("vault.unlock")}
        </Button>
      </div>
    </form>
  );
}
