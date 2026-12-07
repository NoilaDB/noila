import { PanelRightCloseIcon, PanelRightOpenIcon, PlugZapIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import { useUiStore } from "../state/ui-store";
import { UpdateDialog } from "../updater/UpdateDialog";
import { UpdateIndicator } from "../updater/UpdateIndicator";
import { useAutomaticUpdateChecks } from "../updater/use-automatic-update-checks";
import { AI_PANEL_ID } from "./AiPanel";
import { HelpMenu } from "./HelpMenu";
import { ThemeMenu } from "./ThemeMenu";

/**
 * Bottom: the status bar (MASTER.md §4.1). Server flavor and version, session time zone, row count and timing
 * appear here once a connection is open (Phase 2 onward); the app version is always shown. It also runs the
 * automatic update check and shows what it finds (MASTER.md §9.2).
 */
export function StatusBar() {
  const { t } = useTranslation();
  useAutomaticUpdateChecks();
  const aiPanelOpen = useUiStore((state) => state.aiPanelOpen);
  const setAiPanelOpen = useUiStore((state) => state.setAiPanelOpen);
  const toggleLabel = aiPanelOpen ? t("ai.hide") : t("ai.show");
  const ToggleIcon = aiPanelOpen ? PanelRightCloseIcon : PanelRightOpenIcon;

  return (
    <footer
      aria-label={t("status.label")}
      className="flex h-7 shrink-0 items-center gap-2 border-t bg-statusbar px-2 text-xs text-muted-foreground"
    >
      <span className="flex items-center gap-1.5">
        <PlugZapIcon aria-hidden="true" className="size-3.5" />
        {t("status.notConnected")}
      </span>
      <span className="flex-1" />
      <UpdateIndicator />
      <span className="select-text">{t("status.version", { version: __APP_VERSION__ })}</span>
      <HelpMenu />
      <ThemeMenu />
      <Button
        variant="ghost"
        size="icon-xs"
        aria-label={toggleLabel}
        title={toggleLabel}
        aria-expanded={aiPanelOpen}
        aria-controls={aiPanelOpen ? AI_PANEL_ID : undefined}
        onClick={() => {
          setAiPanelOpen(!aiPanelOpen);
        }}
      >
        <ToggleIcon aria-hidden="true" />
      </Button>
      <UpdateDialog />
    </footer>
  );
}
