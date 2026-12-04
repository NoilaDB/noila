import { SparklesIcon, XIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import { useUiStore } from "../state/ui-store";
import { EmptyState } from "./EmptyState";

export const AI_PANEL_ID = "noila-ai-panel";

/** Right: the collapsible AI panel (MASTER.md §4.1). The assistant itself arrives in Phase 5. */
export function AiPanel() {
  const { t } = useTranslation();
  const setAiPanelOpen = useUiStore((state) => state.setAiPanelOpen);
  return (
    <aside
      id={AI_PANEL_ID}
      aria-labelledby="noila-ai-title"
      className="flex h-full flex-col bg-panel"
    >
      <header className="flex h-9 shrink-0 items-center justify-between border-b pr-1 pl-3">
        <h2
          id="noila-ai-title"
          className="text-xs font-semibold tracking-wide text-muted-foreground uppercase"
        >
          {t("ai.title")}
        </h2>
        <Button
          variant="ghost"
          size="icon-xs"
          aria-label={t("ai.close")}
          title={t("ai.close")}
          onClick={() => {
            setAiPanelOpen(false);
          }}
        >
          <XIcon aria-hidden="true" />
        </Button>
      </header>
      <div className="min-h-0 flex-1 overflow-auto">
        <EmptyState icon={SparklesIcon} title={t("ai.title")} detail={t("ai.empty.detail")} />
      </div>
    </aside>
  );
}
