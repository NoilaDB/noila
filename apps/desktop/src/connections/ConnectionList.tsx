import {
  ChevronDownIcon,
  ChevronRightIcon,
  CopyIcon,
  DatabaseIcon,
  FolderIcon,
  PencilIcon,
  PlusIcon,
  Trash2Icon,
  XIcon,
} from "lucide-react";
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuTrigger,
} from "../components/ui/context-menu";
import { Button } from "../components/ui/button";
import { FailureMessage } from "../ipc/FailureMessage";
import { cn } from "../lib/utils";
import { EmptyState } from "../shell/EmptyState";
import { COLOR_CLASSES } from "./colors";
import { cloneConnection, copyName, loadConnections } from "./connection-actions";
import {
  askToDelete,
  type ConnectionGroup,
  dismissActionFailure,
  openEditor,
  openGroupEditor,
  type SavedConnection,
  select,
  toggleGroup,
  useConnectionsStore,
} from "./connection-store";

function ConnectionItem({ connection, nested }: { connection: SavedConnection; nested: boolean }) {
  const { t } = useTranslation();
  const selected = useConnectionsStore((state) => state.selectedId === connection.id);
  const { name, color, production } = connection.settings;
  const edit = () => {
    openEditor({ kind: "edit", connection });
  };
  return (
    <li>
      <ContextMenu>
        <ContextMenuTrigger asChild>
          <button
            type="button"
            aria-current={selected ? "true" : undefined}
            className={cn(
              "flex h-7 w-full items-center gap-2 rounded-sm pr-2 text-left text-sm outline-none select-none hover:bg-accent focus-visible:ring-[3px] focus-visible:ring-ring/50",
              nested ? "pl-7" : "pl-2",
              selected && "bg-accent text-accent-foreground",
            )}
            onClick={() => {
              select(connection.id);
            }}
            onDoubleClick={edit}
            onKeyDown={(event) => {
              if (event.key === "Delete") {
                event.preventDefault();
                askToDelete({ kind: "connection", connection });
              } else if (event.key === "F2") {
                event.preventDefault();
                edit();
              }
            }}
          >
            {color === null ? (
              <DatabaseIcon
                aria-hidden="true"
                className="size-3.5 shrink-0 text-muted-foreground"
              />
            ) : (
              <span
                aria-hidden="true"
                data-color={color}
                className={cn("size-2.5 shrink-0 rounded-full", COLOR_CLASSES[color])}
              />
            )}
            <span className="min-w-0 flex-1 truncate">{name}</span>
            {production ? (
              <span
                title={t("connections.production")}
                className="shrink-0 rounded-sm bg-destructive/15 px-1 text-[0.625rem] font-semibold tracking-wide text-destructive"
              >
                <span aria-hidden="true">{t("connections.productionBadge")}</span>
                <span className="sr-only">{t("connections.production")}</span>
              </span>
            ) : null}
          </button>
        </ContextMenuTrigger>
        <ContextMenuContent>
          <ContextMenuItem onSelect={edit}>
            <PencilIcon aria-hidden="true" />
            {t("connections.menu.edit")}
          </ContextMenuItem>
          <ContextMenuItem
            onSelect={() => {
              void cloneConnection(
                connection.id,
                copyName(name, (base) => t("connections.copyName", { name: base })),
              );
            }}
          >
            <CopyIcon aria-hidden="true" />
            {t("connections.menu.clone")}
          </ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem
            variant="destructive"
            onSelect={() => {
              askToDelete({ kind: "connection", connection });
            }}
          >
            <Trash2Icon aria-hidden="true" />
            {t("connections.menu.delete")}
          </ContextMenuItem>
        </ContextMenuContent>
      </ContextMenu>
    </li>
  );
}

function GroupItem({
  group,
  connections,
}: {
  group: ConnectionGroup;
  connections: SavedConnection[];
}) {
  const { t } = useTranslation();
  const collapsed = useConnectionsStore((state) => state.collapsedGroups.includes(group.id));
  const Chevron = collapsed ? ChevronRightIcon : ChevronDownIcon;
  return (
    <li>
      <ContextMenu>
        <ContextMenuTrigger asChild>
          <button
            type="button"
            aria-expanded={!collapsed}
            title={
              collapsed
                ? t("connections.expandGroup", { name: group.name })
                : t("connections.collapseGroup", { name: group.name })
            }
            className="flex h-7 w-full items-center gap-1 rounded-sm px-1 text-left text-sm font-medium outline-none select-none hover:bg-accent focus-visible:ring-[3px] focus-visible:ring-ring/50"
            onClick={() => {
              toggleGroup(group.id);
            }}
          >
            <Chevron aria-hidden="true" className="size-4 shrink-0 text-muted-foreground" />
            <FolderIcon aria-hidden="true" className="size-3.5 shrink-0 text-muted-foreground" />
            <span className="min-w-0 flex-1 truncate">{group.name}</span>
          </button>
        </ContextMenuTrigger>
        <ContextMenuContent>
          <ContextMenuItem
            onSelect={() => {
              openEditor({ kind: "create", groupId: group.id });
            }}
          >
            <PlusIcon aria-hidden="true" />
            {t("connections.menu.newConnection")}
          </ContextMenuItem>
          <ContextMenuItem
            onSelect={() => {
              openGroupEditor({ kind: "rename", group });
            }}
          >
            <PencilIcon aria-hidden="true" />
            {t("connections.menu.renameGroup")}
          </ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem
            variant="destructive"
            onSelect={() => {
              askToDelete({ kind: "group", group });
            }}
          >
            <Trash2Icon aria-hidden="true" />
            {t("connections.menu.deleteGroup")}
          </ContextMenuItem>
        </ContextMenuContent>
      </ContextMenu>
      {collapsed || connections.length === 0 ? null : (
        <ul role="group" aria-label={group.name}>
          {connections.map((connection) => (
            <ConnectionItem key={connection.id} connection={connection} nested />
          ))}
        </ul>
      )}
    </li>
  );
}

/**
 * The saved connections in the sidebar (MASTER.md §4.1): groups first, each with its connections, then the
 * connections outside any group, all by name. Each shows its color and production mark. Right-click, the context
 * menu key or Shift+F10 opens a connection's or a group's menu; F2 or a double click edits a connection, Delete asks
 * to delete it.
 */
export function ConnectionList() {
  const { t } = useTranslation();
  const status = useConnectionsStore((state) => state.status);
  const groups = useConnectionsStore((state) => state.groups);
  const connections = useConnectionsStore((state) => state.connections);
  const actionFailure = useConnectionsStore((state) => state.actionFailure);

  useEffect(() => {
    void loadConnections();
  }, []);

  if (status.kind === "loading") {
    return (
      <p role="status" className="p-3 text-xs text-muted-foreground">
        {t("sidebar.loading")}
      </p>
    );
  }
  if (status.kind === "failed") {
    return (
      <div className="flex flex-col gap-2 p-3 text-xs">
        <p role="alert">{t("sidebar.loadFailed")}</p>
        <FailureMessage failure={status.failure} />
        <Button
          variant="outline"
          size="xs"
          className="self-start"
          onClick={() => {
            useConnectionsStore.setState({ status: { kind: "loading" } });
            void loadConnections();
          }}
        >
          {t("common.tryAgain")}
        </Button>
      </div>
    );
  }
  if (groups.length === 0 && connections.length === 0) {
    return (
      <div className="flex h-full flex-col items-center justify-center">
        <EmptyState
          icon={DatabaseIcon}
          title={t("sidebar.empty.title")}
          detail={t("sidebar.empty.detail")}
        />
        <Button
          size="sm"
          className="mb-6"
          onClick={() => {
            openEditor({ kind: "create", groupId: null });
          }}
        >
          <PlusIcon aria-hidden="true" />
          {t("sidebar.newConnection")}
        </Button>
      </div>
    );
  }

  const ungrouped = connections.filter((connection) => connection.settings.groupId === null);
  return (
    <div className="flex flex-col gap-2 p-1">
      <ul aria-label={t("connections.list")}>
        {groups.map((group) => (
          <GroupItem
            key={group.id}
            group={group}
            connections={connections.filter(
              (connection) => connection.settings.groupId === group.id,
            )}
          />
        ))}
        {ungrouped.map((connection) => (
          <ConnectionItem key={connection.id} connection={connection} nested={false} />
        ))}
      </ul>
      {actionFailure === null ? null : (
        <div className="flex items-start gap-1 rounded-md border p-2 text-xs">
          <div className="min-w-0 flex-1">
            <FailureMessage failure={actionFailure} />
          </div>
          <Button
            variant="ghost"
            size="icon-xs"
            aria-label={t("common.close")}
            onClick={dismissActionFailure}
          >
            <XIcon aria-hidden="true" />
          </Button>
        </div>
      )}
    </div>
  );
}
