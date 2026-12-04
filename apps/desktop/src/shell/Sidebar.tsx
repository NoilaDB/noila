import { DatabaseIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { EmptyState } from "./EmptyState";

/** Left sidebar: connections and the object tree (MASTER.md §4.1). Both arrive in Phase 2. */
export function Sidebar() {
  const { t } = useTranslation();
  return (
    <nav aria-labelledby="noila-sidebar-title" className="flex h-full flex-col bg-sidebar">
      <header className="flex h-9 shrink-0 items-center border-b px-3">
        <h2
          id="noila-sidebar-title"
          className="text-xs font-semibold tracking-wide text-muted-foreground uppercase"
        >
          {t("sidebar.title")}
        </h2>
      </header>
      <div className="min-h-0 flex-1 overflow-auto">
        <EmptyState
          icon={DatabaseIcon}
          title={t("sidebar.empty.title")}
          detail={t("sidebar.empty.detail")}
        />
      </div>
    </nav>
  );
}
