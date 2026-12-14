import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { failureOf, failureText } from "../ipc/failure";
import { deleteConnection, deleteGroup } from "./connection-actions";
import { closeDeleteDialog, useConnectionsStore } from "./connection-store";

/** Asks before a connection or a group is deleted. */
export function DeleteDialog() {
  const { t } = useTranslation();
  const target = useConnectionsStore((state) => state.pendingDelete);
  const isGroup = target?.kind === "group";
  const name =
    target === null
      ? ""
      : target.kind === "group"
        ? target.group.name
        : target.connection.settings.name;
  return (
    <ConfirmDialog
      open={target !== null}
      title={isGroup ? t("connections.deleteGroup.title") : t("connections.delete.title")}
      message={
        isGroup
          ? t("connections.deleteGroup.message", { name })
          : t("connections.delete.message", { name })
      }
      confirmLabel={
        isGroup ? t("connections.deleteGroup.confirm") : t("connections.delete.confirm")
      }
      onClose={closeDeleteDialog}
      onConfirm={async () => {
        if (target === null) {
          return null;
        }
        try {
          await (target.kind === "group"
            ? deleteGroup(target.group.id)
            : deleteConnection(target.connection.id));
          return null;
        } catch (error: unknown) {
          const failure = failureOf(error);
          const text = failureText(t, failure);
          return failure.message === text ? text : `${text} ${failure.message}`;
        }
      }}
    />
  );
}
