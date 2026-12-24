import {
  FileCodeIcon,
  LayoutPanelTopIcon,
  type LucideIcon,
  TableIcon,
  TablePropertiesIcon,
  XIcon,
} from "lucide-react";
import { type KeyboardEvent, useRef } from "react";
import { useTranslation } from "react-i18next";
import { cn } from "../lib/utils";
import { TabContent } from "../workspace/ObjectTabs";
import { ConfirmDialog } from "../components/ConfirmDialog";
import {
  cancelCloseTab,
  closeTab,
  requestCloseTab,
  selectTab,
  type Tab,
  type TabView,
  useTabsStore,
} from "../workspace/tabs-store";
import { EmptyState } from "./EmptyState";

const TAB_ICONS: Record<TabView, LucideIcon> = {
  data: TableIcon,
  structure: TablePropertiesIcon,
  ddl: FileCodeIcon,
};

function tabElementId(index: number): string {
  return `noila-tab-${String(index)}`;
}

function panelElementId(index: number): string {
  return `noila-tab-panel-${String(index)}`;
}

/**
 * The tab strip, as in the tabs pattern of the ARIA Authoring Practices: the arrows, Home and End move between tabs
 * and select them, Delete or a middle click closes one. A tab with edits that are not applied or an open transaction
 * asks first, and a dot marks an open transaction (T3.5).
 */
function TabStrip({ tabs, activeId }: { tabs: Tab[]; activeId: string | null }) {
  const { t } = useTranslation();
  const elements = useRef(new Map<string, HTMLButtonElement>());
  const transactions = useTabsStore((state) => state.transactions);

  const moveTo = (tab: Tab | undefined, event: KeyboardEvent) => {
    if (tab === undefined) {
      return;
    }
    event.preventDefault();
    selectTab(tab.id);
    elements.current.get(tab.id)?.focus();
  };

  return (
    <div
      role="tablist"
      aria-label={t("workspace.tabs")}
      className="flex h-9 shrink-0 items-stretch overflow-x-auto border-b bg-muted/40"
    >
      {tabs.map((tab, index) => {
        const active = tab.id === activeId;
        const Icon = TAB_ICONS[tab.view];
        const title =
          tab.view === "data"
            ? tab.target.name
            : t(tab.view === "ddl" ? "workspace.ddlTitle" : "workspace.structureTitle", {
                name: tab.target.name,
              });
        return (
          <div
            key={tab.id}
            className={cn(
              "flex max-w-56 shrink-0 items-center border-r",
              active ? "bg-background" : "hover:bg-accent/60",
            )}
          >
            <button
              type="button"
              role="tab"
              id={tabElementId(index)}
              aria-controls={panelElementId(index)}
              aria-selected={active}
              tabIndex={active ? 0 : -1}
              title={`${tab.target.database}.${tab.target.name}`}
              ref={(node) => {
                if (node === null) {
                  elements.current.delete(tab.id);
                } else {
                  elements.current.set(tab.id, node);
                }
              }}
              className="flex h-full min-w-0 items-center gap-1.5 pr-1 pl-3 text-sm outline-none select-none focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:ring-inset"
              onClick={() => {
                selectTab(tab.id);
              }}
              onAuxClick={(event) => {
                if (event.button === 1) {
                  requestCloseTab(tab.id);
                }
              }}
              onKeyDown={(event) => {
                switch (event.key) {
                  case "ArrowRight":
                    moveTo(tabs[index + 1] ?? tabs[0], event);
                    return;
                  case "ArrowLeft":
                    moveTo(tabs[index - 1] ?? tabs.at(-1), event);
                    return;
                  case "Home":
                    moveTo(tabs[0], event);
                    return;
                  case "End":
                    moveTo(tabs.at(-1), event);
                    return;
                  case "Delete":
                    event.preventDefault();
                    requestCloseTab(tab.id);
                    return;
                  default:
                    return;
                }
              }}
            >
              <Icon aria-hidden="true" className="size-3.5 shrink-0 text-muted-foreground" />
              <span className="truncate">{title}</span>
              {transactions[tab.id] === "open" ? (
                <span
                  role="img"
                  aria-label={t("workspace.transactionOpen")}
                  title={t("workspace.transactionOpen")}
                  className="size-2 shrink-0 rounded-full bg-amber-500"
                />
              ) : null}
            </button>
            <button
              type="button"
              tabIndex={-1}
              aria-label={t("workspace.closeTab", { name: title })}
              title={t("workspace.closeTab", { name: title })}
              className="mr-1 flex size-5 shrink-0 items-center justify-center rounded-sm text-muted-foreground hover:bg-accent hover:text-accent-foreground"
              onClick={() => {
                requestCloseTab(tab.id);
              }}
            >
              <XIcon aria-hidden="true" className="size-3.5" />
            </button>
          </div>
        );
      })}
    </div>
  );
}

/**
 * Center: the tabbed workspace (MASTER.md §4.1). Since T2.8 a table's or a view's structure and an object's DDL open
 * here as tabs, and since T3.2 its rows; query editors and tools follow in later tasks. Every open tab stays mounted, hidden while another is
 * selected, so that it keeps what it loaded.
 */
export function Workspace() {
  const { t } = useTranslation();
  const tabs = useTabsStore((state) => state.tabs);
  const activeId = useTabsStore((state) => state.activeId);
  const closing = useTabsStore((state) => state.closing);
  const unapplied = useTabsStore((state) => state.unapplied);
  const transactions = useTabsStore((state) => state.transactions);
  if (tabs.length === 0) {
    return (
      <main className="flex h-full flex-col bg-background">
        <div aria-hidden="true" className="h-9 shrink-0 border-b bg-muted/40" />
        <div className="min-h-0 flex-1 overflow-auto">
          <EmptyState
            icon={LayoutPanelTopIcon}
            title={t("workspace.empty.title")}
            detail={t("workspace.empty.detail")}
          />
        </div>
      </main>
    );
  }
  // A tab with an open transaction asks itself (T3.5).
  const closingTab = tabs.find((tab) => tab.id === closing && transactions[tab.id] !== "open");
  return (
    <main className="flex h-full flex-col bg-background">
      <ConfirmDialog
        open={closingTab !== undefined}
        title={t("data.edit.discardTitle")}
        message={t("data.edit.discardMessage", {
          count: closingTab === undefined ? 0 : (unapplied[closingTab.id] ?? 0),
          name: closingTab?.target.name ?? "",
        })}
        confirmLabel={t("data.edit.discardAndClose")}
        onConfirm={() => {
          if (closingTab !== undefined) {
            closeTab(closingTab.id);
          }
          return Promise.resolve(null);
        }}
        onClose={cancelCloseTab}
      />
      <TabStrip tabs={tabs} activeId={activeId} />
      {tabs.map((tab, index) => (
        <div
          key={tab.id}
          role="tabpanel"
          id={panelElementId(index)}
          aria-labelledby={tabElementId(index)}
          hidden={tab.id !== activeId}
          className="min-h-0 flex-1"
        >
          <TabContent tab={tab} />
        </div>
      ))}
    </main>
  );
}
