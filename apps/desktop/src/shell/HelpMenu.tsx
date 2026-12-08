import {
  CircleQuestionMarkIcon,
  FolderOpenIcon,
  RefreshCwIcon,
  ScrollTextIcon,
} from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "../components/ui/dropdown-menu";
import { commands } from "../ipc/bindings";
import { isCommandError } from "../ipc/command-error";
import { checkNow, setCheckAutomatically } from "../updater/update-actions";
import { useUpdateStore } from "../updater/update-store";

type Failure = {
  message: "help.openLogFolderFailed" | "help.releaseNotesFailed" | "update.settingFailed";
  detail?: string;
};

/** The release notes of every version, on the repository's releases page. */
const RELEASES_URL = "https://github.com/noiladb/noila/releases";

/**
 * The help menu in the status bar.
 * - "Check for updates…" opens the update dialog and checks (MASTER.md §9.2).
 * - "Check for updates automatically" is the setting for the daily check.
 * - "Release notes" opens the releases page in the system browser.
 * - "Open log folder" shows the folder of the log file (MASTER.md §7.10) in the file manager.
 *
 * If an action fails, a short message appears next to the menu until it is opened again.
 */
export function HelpMenu() {
  const { t } = useTranslation();
  const [failure, setFailure] = useState<Failure | null>(null);
  const checkAutomatically = useUpdateStore((state) => state.checkAutomatically);

  return (
    <>
      {failure !== null && (
        <span role="alert" className="text-destructive" title={failure.detail}>
          {t(failure.message)}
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
              void checkNow();
            }}
          >
            <RefreshCwIcon aria-hidden="true" />
            {t("update.check")}
          </DropdownMenuItem>
          <DropdownMenuCheckboxItem
            checked={checkAutomatically === true}
            disabled={checkAutomatically === null}
            onCheckedChange={(checked) => {
              void setCheckAutomatically(checked).then((failed) => {
                if (failed !== null) {
                  setFailure(
                    failed.detail === undefined
                      ? { message: "update.settingFailed" }
                      : { message: "update.settingFailed", detail: failed.detail },
                  );
                }
              });
            }}
          >
            {t("update.checkAutomatically")}
          </DropdownMenuCheckboxItem>
          <DropdownMenuItem
            title={RELEASES_URL}
            onSelect={() => {
              commands.openExternalLink(RELEASES_URL).catch((error: unknown) => {
                setFailure(
                  isCommandError(error) && error.detail !== undefined
                    ? { message: "help.releaseNotesFailed", detail: error.detail }
                    : { message: "help.releaseNotesFailed" },
                );
              });
            }}
          >
            <ScrollTextIcon aria-hidden="true" />
            {t("help.releaseNotes")}
          </DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem
            onSelect={() => {
              commands.openLogFolder().catch((error: unknown) => {
                setFailure(
                  isCommandError(error) && error.detail !== undefined
                    ? { message: "help.openLogFolderFailed", detail: error.detail }
                    : { message: "help.openLogFolderFailed" },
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
