import { CircleQuestionMarkIcon, FolderOpenIcon } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "../components/ui/dropdown-menu";
import { commands } from "../ipc/bindings";
import { isCommandError } from "../ipc/command-error";

/**
 * The help menu in the status bar. "Open log folder" shows the folder of the log file (MASTER.md §7.10) in the
 * file manager. If that fails, a short message appears next to the menu until it is opened again.
 */
export function HelpMenu() {
  const { t } = useTranslation();
  const [failure, setFailure] = useState<{ detail?: string } | null>(null);

  return (
    <>
      {failure !== null && (
        <span role="alert" className="text-destructive" title={failure.detail}>
          {t("help.openLogFolderFailed")}
        </span>
      )}
      {/* Not modal: a modal menu locks page scrolling by injecting a <style> element, which the CSP blocks. */}
      <DropdownMenu
        modal={false}
        onOpenChange={(open) => {
          if (open) {
            setFailure(null);
          }
        }}
      >
        <DropdownMenuTrigger asChild>
          <Button variant="ghost" size="icon-xs" aria-label={t("help.menu")} title={t("help.menu")}>
            <CircleQuestionMarkIcon aria-hidden="true" />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" side="top">
          <DropdownMenuItem
            onSelect={() => {
              commands.openLogFolder().catch((error: unknown) => {
                setFailure(
                  isCommandError(error) && error.detail !== undefined
                    ? { detail: error.detail }
                    : {},
                );
              });
            }}
          >
            <FolderOpenIcon aria-hidden="true" />
            {t("help.openLogFolder")}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </>
  );
}
