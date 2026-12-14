import { FolderPlusIcon, PlusIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import { ConnectionDialog } from "../connections/ConnectionDialog";
import { ConnectionList } from "../connections/ConnectionList";
import { openEditor, openGroupEditor } from "../connections/connection-store";
import { DeleteDialog } from "../connections/DeleteDialog";
import { GroupDialog } from "../connections/GroupDialog";

/** Left sidebar: saved connections in their groups (MASTER.md §4.1, T2.5). The object tree arrives in T2.8. */
export function Sidebar() {
  const { t } = useTranslation();
  return (
    <nav aria-labelledby="noila-sidebar-title" className="flex h-full flex-col bg-sidebar">
      <header className="flex h-9 shrink-0 items-center gap-1 border-b pr-1 pl-3">
        <h2
          id="noila-sidebar-title"
          className="flex-1 text-xs font-semibold tracking-wide text-muted-foreground uppercase"
        >
          {t("sidebar.title")}
        </h2>
        <Button
          variant="ghost"
          size="icon-xs"
          aria-label={t("sidebar.newGroup")}
          title={t("sidebar.newGroup")}
          onClick={() => {
            openGroupEditor({ kind: "create" });
          }}
        >
          <FolderPlusIcon aria-hidden="true" />
        </Button>
        <Button
          variant="ghost"
          size="icon-xs"
          aria-label={t("sidebar.newConnection")}
          title={t("sidebar.newConnection")}
          onClick={() => {
            openEditor({ kind: "create", groupId: null });
          }}
        >
          <PlusIcon aria-hidden="true" />
        </Button>
      </header>
      <div className="min-h-0 flex-1 overflow-auto">
        <ConnectionList />
      </div>
      <ConnectionDialog />
      <GroupDialog />
      <DeleteDialog />
    </nav>
  );
}
