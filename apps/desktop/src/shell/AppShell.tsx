import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "../components/ui/resizable";
import { type LayoutKey, useUiStore } from "../state/ui-store";
import { AiPanel } from "./AiPanel";
import { Sidebar } from "./Sidebar";
import { StatusBar } from "./StatusBar";
import { Workspace } from "./Workspace";

export const PANEL_IDS = {
  sidebar: "noila-sidebar",
  workspace: "noila-workspace",
  ai: "noila-ai",
} as const;

/** The panel group for one layout key. It reads its stored sizes once, when it mounts. */
function ShellPanels({ layoutKey }: { layoutKey: LayoutKey }) {
  const { t } = useTranslation();
  const setLayout = useUiStore((state) => state.setLayout);
  const [initialLayout] = useState(() => useUiStore.getState().layouts[layoutKey]);
  const withAi = layoutKey === "with-ai";

  return (
    <ResizablePanelGroup
      id={`noila-shell-${layoutKey}`}
      orientation="horizontal"
      className="min-h-0 flex-1"
      defaultLayout={initialLayout}
      onLayoutChanged={(layout, meta) => {
        // The requested layout is the user's choice before the current window size constrained it.
        setLayout(layoutKey, meta.requestedLayout ?? layout);
      }}
    >
      <ResizablePanel id={PANEL_IDS.sidebar} defaultSize="22%" minSize={180} maxSize="40%">
        <Sidebar />
      </ResizablePanel>
      <ResizableHandle aria-label={t("layout.resizeSidebar")} />
      <ResizablePanel id={PANEL_IDS.workspace} minSize="30%">
        <Workspace />
      </ResizablePanel>
      {withAi ? (
        <>
          <ResizableHandle aria-label={t("layout.resizeAiPanel")} />
          <ResizablePanel id={PANEL_IDS.ai} defaultSize="26%" minSize={240} maxSize="45%">
            <AiPanel />
          </ResizablePanel>
        </>
      ) : null}
    </ResizablePanelGroup>
  );
}

/**
 * The window layout (MASTER.md §4.1): sidebar, tabbed workspace and AI panel side by side, status bar below.
 * Opening or closing the AI panel switches between two stored layouts, so each keeps its own panel widths.
 */
export function AppShell() {
  const aiPanelOpen = useUiStore((state) => state.aiPanelOpen);
  const layoutKey: LayoutKey = aiPanelOpen ? "with-ai" : "without-ai";
  return (
    <div className="flex h-full flex-col">
      <ShellPanels key={layoutKey} layoutKey={layoutKey} />
      <StatusBar />
    </div>
  );
}
