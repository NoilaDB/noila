// The data tab's Copy menu: the formats that the selected cells are copied in (T3.6, ADR-0034).

import { CopyIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "../components/ui/dropdown-menu";
import type { CopyFormatItem } from "../ipc/bindings";
import { COPY_FORMATS } from "./copy-model";

export function CopyMenu({
  disabled,
  onCopy,
}: {
  disabled: boolean;
  onCopy: (format: CopyFormatItem) => void;
}) {
  const { t } = useTranslation();
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="outline" size="xs" disabled={disabled}>
          <CopyIcon aria-hidden="true" />
          {t("data.copy.menu")}
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        {COPY_FORMATS.map((format) => (
          <DropdownMenuItem
            key={format}
            onSelect={() => {
              onCopy(format);
            }}
          >
            {t(`data.copy.formats.${format}`)}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
