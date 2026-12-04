import { LayoutPanelTopIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { EmptyState } from "./EmptyState";

/**
 * Center: the tabbed workspace (MASTER.md §4.1). Table views, query editors and tools open here as tabs in
 * later tasks; until then the tab strip is empty.
 */
export function Workspace() {
  const { t } = useTranslation();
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
