// Parts that every tab of an object shows: its heading, its Refresh button and its loading line.

import { RefreshCwIcon } from "lucide-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import { useConnectionsStore } from "../connections/connection-store";
import type { TabTarget } from "./tabs-store";

/** The tab's heading: the object, its kind, database and connection, and the tab's buttons. */
export function Heading({ target, children }: { target: TabTarget; children: ReactNode }) {
  const { t } = useTranslation();
  const connection = useConnectionsStore((state) =>
    state.connections.find((saved) => saved.id === target.connectionId),
  );
  return (
    <header className="flex shrink-0 items-center gap-2 border-b px-3 py-2">
      <div className="min-w-0 flex-1">
        <h2 className="truncate text-sm font-semibold select-text">{target.name}</h2>
        <p className="truncate text-xs text-muted-foreground">
          {t(`tree.kind.${target.kind}`)} · {target.database}
          {connection === undefined ? null : ` · ${connection.settings.name}`}
        </p>
      </div>
      {children}
    </header>
  );
}

export function RefreshButton({
  onClick,
  disabled = false,
}: {
  onClick: () => void;
  disabled?: boolean;
}) {
  const { t } = useTranslation();
  return (
    <Button variant="outline" size="xs" disabled={disabled} onClick={onClick}>
      <RefreshCwIcon aria-hidden="true" />
      {t("tree.menu.refresh")}
    </Button>
  );
}

export function Loading() {
  const { t } = useTranslation();
  return (
    <p role="status" className="p-3 text-xs text-muted-foreground">
      {t("tree.status.loading")}
    </p>
  );
}
