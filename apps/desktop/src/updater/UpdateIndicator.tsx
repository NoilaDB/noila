import { CircleArrowDownIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import { openDialog } from "./update-actions";
import { updateOf, useUpdateStore } from "./update-store";

/** In the status bar while an update is available: opens the update dialog. */
export function UpdateIndicator() {
  const { t } = useTranslation();
  const update = useUpdateStore((state) => updateOf(state.phase));
  if (update === undefined) {
    return null;
  }
  return (
    <Button
      variant="ghost"
      size="xs"
      className="text-primary"
      title={t("update.indicatorTitle", { version: update.version })}
      onClick={() => {
        openDialog();
      }}
    >
      <CircleArrowDownIcon aria-hidden="true" />
      {t("update.indicator")}
    </Button>
  );
}
