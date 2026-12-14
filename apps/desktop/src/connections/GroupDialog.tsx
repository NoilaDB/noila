import { type SyntheticEvent, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Modal } from "../components/Modal";
import { Button } from "../components/ui/button";
import { FailureMessage } from "../ipc/FailureMessage";
import { type Failure, failureOf } from "../ipc/failure";
import { createGroup, MAX_NAME_CHARS, renameGroup } from "./connection-actions";
import { closeGroupEditor, type GroupEditorTarget, useConnectionsStore } from "./connection-store";
import { charCount } from "../lib/chars";
import { inputClass } from "./form";

function GroupForm({ target }: { target: GroupEditorTarget }) {
  const { t } = useTranslation();
  const nameId = useId();
  const [name, setName] = useState(target.kind === "rename" ? target.group.name : "");
  const [failure, setFailure] = useState<Failure | null>(null);
  const [busy, setBusy] = useState(false);
  const trimmed = name.trim();
  const valid = trimmed !== "" && charCount(trimmed) <= MAX_NAME_CHARS;

  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    if (!valid) {
      return;
    }
    setBusy(true);
    setFailure(null);
    (target.kind === "create" ? createGroup(trimmed) : renameGroup(target.group.id, trimmed)).then(
      () => {
        closeGroupEditor();
      },
      (error: unknown) => {
        setBusy(false);
        setFailure(failureOf(error));
      },
    );
  };

  return (
    <form className="flex flex-col gap-3" onSubmit={submit}>
      <label htmlFor={nameId} className="font-medium">
        {t("connections.groupDialog.name")}
      </label>
      <input
        id={nameId}
        className={inputClass}
        value={name}
        autoComplete="off"
        spellCheck={false}
        disabled={busy}
        onChange={(event) => {
          setName(event.target.value);
        }}
      />
      {failure === null ? null : <FailureMessage failure={failure} />}
      <div className="flex justify-end gap-2">
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={busy}
          onClick={closeGroupEditor}
        >
          {t("common.cancel")}
        </Button>
        <Button type="submit" size="sm" disabled={busy || !valid}>
          {target.kind === "create"
            ? t("connections.groupDialog.create")
            : t("connections.groupDialog.rename")}
        </Button>
      </div>
    </form>
  );
}

/** Creates or renames a group. */
export function GroupDialog() {
  const { t } = useTranslation();
  const target = useConnectionsStore((state) => state.groupEditor);
  return (
    <Modal
      open={target !== null}
      onClose={closeGroupEditor}
      title={
        target?.kind === "rename"
          ? t("connections.groupDialog.renameTitle")
          : t("connections.groupDialog.createTitle")
      }
    >
      {target === null ? null : <GroupForm target={target} />}
    </Modal>
  );
}
