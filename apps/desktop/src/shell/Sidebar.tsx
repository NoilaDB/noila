import { FolderPlusIcon, PlusIcon, SearchIcon, XIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import { ConnectionDialog } from "../connections/ConnectionDialog";
import { openEditor, openGroupEditor } from "../connections/connection-store";
import { DeleteDialog } from "../connections/DeleteDialog";
import { GroupDialog } from "../connections/GroupDialog";
import { ObjectTree } from "../tree/ObjectTree";
import { setFilter, useTreeStore } from "../tree/tree-store";

/** The filter of the object tree: it hides the loaded databases and objects whose names do not contain it. */
function TreeFilter() {
  const { t } = useTranslation();
  const filter = useTreeStore((state) => state.filter);
  return (
    <div className="relative shrink-0 border-b p-1.5">
      <SearchIcon
        aria-hidden="true"
        className="pointer-events-none absolute top-1/2 left-3.5 size-3.5 -translate-y-1/2 text-muted-foreground"
      />
      <input
        type="text"
        aria-label={t("tree.filter")}
        placeholder={t("tree.filterPlaceholder")}
        value={filter}
        spellCheck={false}
        autoComplete="off"
        className="h-7 w-full min-w-0 rounded-md border bg-background pr-7 pl-7 text-sm outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50"
        onChange={(event) => {
          setFilter(event.target.value);
        }}
        onKeyDown={(event) => {
          if (event.key === "Escape" && filter !== "") {
            event.preventDefault();
            setFilter("");
          }
        }}
      />
      {filter === "" ? null : (
        <Button
          variant="ghost"
          size="icon-xs"
          aria-label={t("tree.clearFilter")}
          title={t("tree.clearFilter")}
          className="absolute top-1/2 right-2.5 -translate-y-1/2"
          onClick={() => {
            setFilter("");
          }}
        >
          <XIcon aria-hidden="true" />
        </Button>
      )}
    </div>
  );
}

/** Left sidebar: saved connections in their groups, each with its object tree once it is open (MASTER.md §4.1, T2.5,
 * T2.8). */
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
      <TreeFilter />
      <div className="min-h-0 flex-1 overflow-auto">
        <ObjectTree />
      </div>
      <ConnectionDialog />
      <GroupDialog />
      <DeleteDialog />
    </nav>
  );
}
