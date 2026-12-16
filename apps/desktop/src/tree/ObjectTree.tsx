import {
  CalendarClockIcon,
  ChevronDownIcon,
  ChevronRightIcon,
  CopyIcon,
  DatabaseIcon,
  EyeIcon,
  FileCodeIcon,
  FolderIcon,
  LoaderIcon,
  PencilIcon,
  PlugIcon,
  PlusIcon,
  RefreshCwIcon,
  RotateCwIcon,
  ServerIcon,
  SquareFunctionIcon,
  TableIcon,
  TablePropertiesIcon,
  Trash2Icon,
  TriangleAlertIcon,
  UnplugIcon,
  WorkflowIcon,
  XIcon,
  ZapIcon,
} from "lucide-react";
import type { KeyboardEvent, ReactNode } from "react";
import { Fragment, useEffect, useMemo, useRef } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuTrigger,
} from "../components/ui/context-menu";
import { COLOR_CLASSES } from "../connections/colors";
import { cloneConnection, copyName, loadConnections } from "../connections/connection-actions";
import {
  askToDelete,
  dismissActionFailure,
  openEditor,
  openGroupEditor,
  select,
  useConnectionsStore,
} from "../connections/connection-store";
import { FailureMessage } from "../ipc/FailureMessage";
import { failureText } from "../ipc/failure";
import { cn } from "../lib/utils";
import { EmptyState } from "../shell/EmptyState";
import {
  closeConnection,
  collapseRow,
  copyText,
  expandRow,
  hasStructure,
  openObject,
  refreshRow,
  reconnectConnection,
  retryRow,
  showDdl,
  showStructure,
  toggleRow,
} from "./tree-actions";
import { isExpandable, positions, type Row, visibleRows } from "./tree-model";
import { focusRow, type ObjectKindName, useTreeStore } from "./tree-store";

const KIND_ICONS: Record<ObjectKindName, typeof TableIcon> = {
  table: TableIcon,
  view: EyeIcon,
  procedure: WorkflowIcon,
  function: SquareFunctionIcon,
  trigger: ZapIcon,
  event: CalendarClockIcon,
};

const ROW_CLASS =
  "flex h-7 w-full items-center gap-1.5 rounded-sm pr-2 text-left text-sm outline-none select-none hover:bg-accent focus-visible:ring-[3px] focus-visible:ring-ring/50 aria-selected:bg-accent aria-selected:text-accent-foreground";

/** The left padding of a row at `level`, in pixels: each level is indented by the width of a chevron. */
function indent(level: number): number {
  return 4 + (level - 1) * 14;
}

function Chevron({ row }: { row: Row }) {
  if (!isExpandable(row)) {
    return <span aria-hidden="true" className="size-4 shrink-0" />;
  }
  const Icon = row.expanded ? ChevronDownIcon : ChevronRightIcon;
  return (
    <span
      aria-hidden="true"
      data-chevron=""
      className="flex size-4 shrink-0 items-center justify-center text-muted-foreground"
      onClick={(event) => {
        event.stopPropagation();
        focusRow(row.key);
        void toggleRow(row);
      }}
    >
      <Icon className="size-4" />
    </span>
  );
}

/** What a row shows after its chevron: an icon, its name and its marks. */
function RowContent({ row }: { row: Row }) {
  const { t } = useTranslation();
  switch (row.kind) {
    case "group":
      return (
        <>
          <FolderIcon aria-hidden="true" className="size-3.5 shrink-0 text-muted-foreground" />
          <span className="min-w-0 flex-1 truncate font-medium">{row.group.name}</span>
        </>
      );
    case "connection": {
      const { name, color, production } = row.connection.settings;
      const open = row.state?.kind === "open";
      const lost = row.state?.kind === "lost";
      return (
        <>
          {color === null ? (
            <ServerIcon aria-hidden="true" className="size-3.5 shrink-0 text-muted-foreground" />
          ) : (
            <span
              aria-hidden="true"
              data-color={color}
              className={cn("size-2.5 shrink-0 rounded-full", COLOR_CLASSES[color])}
            />
          )}
          <span className="min-w-0 flex-1 truncate">{name}</span>
          {open ? (
            <>
              <PlugIcon aria-hidden="true" className="size-3 shrink-0 text-muted-foreground" />
              <span className="sr-only">{t("tree.connected")}</span>
            </>
          ) : null}
          {lost ? (
            <>
              <UnplugIcon aria-hidden="true" className="size-3 shrink-0 text-destructive" />
              <span className="sr-only">{t("tree.lost")}</span>
            </>
          ) : null}
          {production ? (
            <span
              title={t("connections.production")}
              className="shrink-0 rounded-sm bg-destructive/15 px-1 text-[0.625rem] font-semibold tracking-wide text-destructive"
            >
              <span aria-hidden="true">{t("connections.productionBadge")}</span>
              <span className="sr-only">{t("connections.production")}</span>
            </span>
          ) : null}
        </>
      );
    }
    case "database":
      return (
        <>
          <DatabaseIcon
            aria-hidden="true"
            className={cn(
              "size-3.5 shrink-0",
              row.database.system ? "text-muted-foreground/60" : "text-muted-foreground",
            )}
          />
          <span
            className={cn(
              "min-w-0 flex-1 truncate",
              row.database.system && "text-muted-foreground",
            )}
          >
            {row.database.name}
          </span>
          {row.database.system ? <span className="sr-only">{t("tree.system")}</span> : null}
        </>
      );
    case "folder":
      return (
        <>
          <FolderIcon aria-hidden="true" className="size-3.5 shrink-0 text-muted-foreground" />
          <span className="min-w-0 flex-1 truncate">{t(`tree.kinds.${row.objectKind}`)}</span>
          {row.count === null ? null : (
            <span className="shrink-0 text-xs text-muted-foreground">{row.count}</span>
          )}
        </>
      );
    case "object": {
      const Icon = KIND_ICONS[row.objectKind];
      return (
        <>
          <Icon aria-hidden="true" className="size-3.5 shrink-0 text-muted-foreground" />
          <span className="min-w-0 flex-1 truncate">{row.name}</span>
        </>
      );
    }
    case "status":
      if (row.status === "lost" && row.failure !== null) {
        return (
          <>
            <UnplugIcon aria-hidden="true" className="size-3.5 shrink-0 text-destructive" />
            <span className="min-w-0 flex-1 truncate">{t("tree.status.lost")}</span>
            <span className="sr-only">{t("tree.reconnectHint")}</span>
          </>
        );
      }
      if (row.status === "failed" && row.failure !== null) {
        return (
          <>
            <TriangleAlertIcon aria-hidden="true" className="size-3.5 shrink-0 text-destructive" />
            <span className="min-w-0 flex-1 truncate">{failureText(t, row.failure)}</span>
            <span className="sr-only">{t("tree.retryHint")}</span>
          </>
        );
      }
      return (
        <>
          {row.status === "connecting" || row.status === "loading" ? (
            <LoaderIcon
              aria-hidden="true"
              className="size-3.5 shrink-0 animate-spin text-muted-foreground"
            />
          ) : null}
          <span className="min-w-0 flex-1 truncate text-muted-foreground italic">
            {t(`tree.status.${row.status}`)}
          </span>
        </>
      );
  }
}

/** The menu of a row, or `null` for a row without one. */
function RowMenu({ row }: { row: Row }): ReactNode {
  const { t } = useTranslation();
  switch (row.kind) {
    case "group":
      return (
        <>
          <ContextMenuItem
            onSelect={() => {
              openEditor({ kind: "create", groupId: row.group.id });
            }}
          >
            <PlusIcon aria-hidden="true" />
            {t("connections.menu.newConnection")}
          </ContextMenuItem>
          <ContextMenuItem
            onSelect={() => {
              openGroupEditor({ kind: "rename", group: row.group });
            }}
          >
            <PencilIcon aria-hidden="true" />
            {t("connections.menu.renameGroup")}
          </ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem
            variant="destructive"
            onSelect={() => {
              askToDelete({ kind: "group", group: row.group });
            }}
          >
            <Trash2Icon aria-hidden="true" />
            {t("connections.menu.deleteGroup")}
          </ContextMenuItem>
        </>
      );
    case "connection": {
      const { connection } = row;
      const open = row.state !== undefined;
      return (
        <>
          {row.state?.kind === "lost" ? (
            <ContextMenuItem
              onSelect={() => {
                void reconnectConnection(connection.id);
              }}
            >
              <RotateCwIcon aria-hidden="true" />
              {t("tree.menu.reconnect")}
            </ContextMenuItem>
          ) : null}
          {open ? (
            <ContextMenuItem
              onSelect={() => {
                void closeConnection(connection.id);
              }}
            >
              <UnplugIcon aria-hidden="true" />
              {t("tree.menu.disconnect")}
            </ContextMenuItem>
          ) : (
            <ContextMenuItem
              onSelect={() => {
                void expandRow(row);
              }}
            >
              <PlugIcon aria-hidden="true" />
              {t("tree.menu.connect")}
            </ContextMenuItem>
          )}
          {row.state?.kind === "open" ? (
            <ContextMenuItem
              onSelect={() => {
                void refreshRow(row);
              }}
            >
              <RefreshCwIcon aria-hidden="true" />
              {t("tree.menu.refresh")}
            </ContextMenuItem>
          ) : null}
          <ContextMenuSeparator />
          <ContextMenuItem
            onSelect={() => {
              openEditor({ kind: "edit", connection });
            }}
          >
            <PencilIcon aria-hidden="true" />
            {t("connections.menu.edit")}
          </ContextMenuItem>
          <ContextMenuItem
            onSelect={() => {
              void cloneConnection(
                connection.id,
                copyName(connection.settings.name, (base) =>
                  t("connections.copyName", { name: base }),
                ),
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
        </>
      );
    }
    case "database":
      return (
        <>
          <ContextMenuItem
            onSelect={() => {
              void refreshRow(row);
            }}
          >
            <RefreshCwIcon aria-hidden="true" />
            {t("tree.menu.refresh")}
          </ContextMenuItem>
          <ContextMenuItem
            onSelect={() => {
              void copyText(row.database.name);
            }}
          >
            <CopyIcon aria-hidden="true" />
            {t("tree.menu.copyName")}
          </ContextMenuItem>
        </>
      );
    case "folder":
      return (
        <ContextMenuItem
          onSelect={() => {
            void refreshRow(row);
          }}
        >
          <RefreshCwIcon aria-hidden="true" />
          {t("tree.menu.refresh")}
        </ContextMenuItem>
      );
    case "object":
      return (
        <>
          {hasStructure(row.objectKind) ? (
            <ContextMenuItem
              onSelect={() => {
                openObject(row);
              }}
            >
              <TableIcon aria-hidden="true" />
              {t("tree.menu.open")}
            </ContextMenuItem>
          ) : null}
          {hasStructure(row.objectKind) ? (
            <ContextMenuItem
              onSelect={() => {
                showStructure(row);
              }}
            >
              <TablePropertiesIcon aria-hidden="true" />
              {t("tree.menu.showStructure")}
            </ContextMenuItem>
          ) : null}
          <ContextMenuItem
            onSelect={() => {
              showDdl(row);
            }}
          >
            <FileCodeIcon aria-hidden="true" />
            {t("tree.menu.showDdl")}
          </ContextMenuItem>
          <ContextMenuItem
            onSelect={() => {
              void copyText(row.name);
            }}
          >
            <CopyIcon aria-hidden="true" />
            {t("tree.menu.copyName")}
          </ContextMenuItem>
        </>
      );
    case "status":
      return null;
  }
}

/** Enter or a double click: expand or collapse a node, open an object, or try a failed load again. */
function activate(row: Row, rows: Row[]): void {
  if (row.kind === "object") {
    openObject(row);
  } else if (row.kind === "status") {
    if (row.status === "failed" || row.status === "lost") {
      void retryRow(row, rows);
    }
  } else {
    void toggleRow(row);
  }
}

/** The name that Ctrl+C copies, for the rows that have one. */
function nameOf(row: Row): string | null {
  if (row.kind === "object") {
    return row.name;
  }
  return row.kind === "database" ? row.database.name : null;
}

/**
 * The sidebar's tree (MASTER.md §4.1, T2.8, ADR-0025): groups, saved connections, and for each open connection its
 * databases, a folder per kind of object, and the objects. Expanding a connection opens it; a folder lists its
 * objects when it is first expanded. The keys follow the tree pattern of the ARIA Authoring Practices: arrows, Home
 * and End move, Enter expands, opens or tries again. F2 edits a connection, Delete deletes it, F5 refreshes a node,
 * Ctrl+C copies a name. Right-click opens a row's menu; the webview raises the same event for the context menu key and
 * Shift+F10 (ADR-0025).
 */
export function ObjectTree() {
  const { t } = useTranslation();
  const status = useConnectionsStore((state) => state.status);
  const groups = useConnectionsStore((state) => state.groups);
  const connections = useConnectionsStore((state) => state.connections);
  const collapsedGroups = useConnectionsStore((state) => state.collapsedGroups);
  const actionFailure = useConnectionsStore((state) => state.actionFailure);
  const tree = useTreeStore();
  const elements = useRef(new Map<string, HTMLElement>());

  useEffect(() => {
    void loadConnections();
  }, []);

  const rows = useMemo(
    () => visibleRows({ groups, connections, collapsedGroups, tree }),
    [groups, connections, collapsedGroups, tree],
  );
  const places = useMemo(() => positions(rows), [rows]);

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

  // The row that Tab reaches: the focused one, or the first while none is, or after the focused one was hidden.
  const tabStop = rows.some((row) => row.key === tree.focused)
    ? tree.focused
    : (rows[0]?.key ?? null);

  const focusOn = (target: Row | undefined, event: KeyboardEvent) => {
    if (target === undefined) {
      return;
    }
    event.preventDefault();
    focusRow(target.key);
    elements.current.get(target.key)?.focus();
  };

  const onKeyDown = (event: KeyboardEvent, row: Row, index: number) => {
    switch (event.key) {
      case "ArrowDown":
        focusOn(rows[index + 1], event);
        return;
      case "ArrowUp":
        focusOn(rows[index - 1], event);
        return;
      case "Home":
        focusOn(rows[0], event);
        return;
      case "End":
        focusOn(rows.at(-1), event);
        return;
      case "ArrowRight":
        if (isExpandable(row)) {
          event.preventDefault();
          if (!row.expanded) {
            void expandRow(row);
          } else if (rows[index + 1]?.parent === row.key) {
            focusOn(rows[index + 1], event);
          }
        }
        return;
      case "ArrowLeft":
        if (isExpandable(row) && row.expanded) {
          event.preventDefault();
          collapseRow(row);
        } else {
          focusOn(
            rows.find((candidate) => candidate.key === row.parent),
            event,
          );
        }
        return;
      case "Enter":
        event.preventDefault();
        activate(row, rows);
        return;
      case "F2":
        if (row.kind === "connection") {
          event.preventDefault();
          openEditor({ kind: "edit", connection: row.connection });
        }
        return;
      case "Delete":
        if (row.kind === "connection") {
          event.preventDefault();
          askToDelete({ kind: "connection", connection: row.connection });
        }
        return;
      case "F5":
        event.preventDefault();
        void refreshRow(row);
        return;
      default:
        if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "c") {
          const name = nameOf(row);
          if (name !== null) {
            event.preventDefault();
            void copyText(name);
          }
        }
    }
  };

  return (
    <div className="flex flex-col gap-2 p-1">
      <div role="tree" aria-label={t("tree.label")}>
        {rows.map((row, index) => {
          const place = places.get(row.key);
          const focused = row.key === tabStop;
          const element = (
            <div
              role="treeitem"
              ref={(node) => {
                if (node === null) {
                  elements.current.delete(row.key);
                } else {
                  elements.current.set(row.key, node);
                }
              }}
              aria-level={row.level}
              aria-posinset={place?.position}
              aria-setsize={place?.size}
              aria-expanded={isExpandable(row) ? row.expanded : undefined}
              aria-selected={row.key === tree.focused}
              tabIndex={focused ? 0 : -1}
              title={
                row.kind === "status" && row.failure !== null ? row.failure.message : undefined
              }
              className={cn(ROW_CLASS, row.kind === "status" && "hover:bg-transparent")}
              style={{ paddingLeft: indent(row.level) }}
              onFocus={() => {
                if (tree.focused !== row.key) {
                  focusRow(row.key);
                }
                if (row.kind === "connection") {
                  select(row.connection.id);
                }
              }}
              onClick={() => {
                if (row.kind === "group" || row.kind === "database" || row.kind === "folder") {
                  void toggleRow(row);
                }
              }}
              onDoubleClick={() => {
                if (row.kind === "connection" || row.kind === "object" || row.kind === "status") {
                  activate(row, rows);
                }
              }}
              onKeyDown={(event) => {
                onKeyDown(event, row, index);
              }}
            >
              <Chevron row={row} />
              <RowContent row={row} />
            </div>
          );
          if (row.kind === "status") {
            return <Fragment key={row.key}>{element}</Fragment>;
          }
          return (
            <ContextMenu key={row.key}>
              <ContextMenuTrigger asChild>{element}</ContextMenuTrigger>
              <ContextMenuContent>
                <RowMenu row={row} />
              </ContextMenuContent>
            </ContextMenu>
          );
        })}
      </div>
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
