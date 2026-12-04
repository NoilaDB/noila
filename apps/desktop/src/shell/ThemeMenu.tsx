import { MonitorIcon, MoonIcon, SunIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from "../components/ui/dropdown-menu";
import { isThemePreference, THEME_PREFERENCES, useUiStore } from "../state/ui-store";

const THEME_ICONS = {
  light: SunIcon,
  dark: MoonIcon,
  system: MonitorIcon,
} as const;

/** Chooses the light, dark or system theme. The choice is stored with the other UI preferences. */
export function ThemeMenu() {
  const { t } = useTranslation();
  const theme = useUiStore((state) => state.theme);
  const setTheme = useUiStore((state) => state.setTheme);
  const CurrentIcon = THEME_ICONS[theme];

  return (
    // Not modal: a modal menu locks page scrolling by injecting a <style> element, which the CSP blocks.
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger asChild>
        <Button variant="ghost" size="icon-xs" aria-label={t("theme.menu")} title={t("theme.menu")}>
          <CurrentIcon aria-hidden="true" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" side="top">
        <DropdownMenuLabel>{t("theme.menu")}</DropdownMenuLabel>
        <DropdownMenuRadioGroup
          value={theme}
          onValueChange={(value) => {
            if (isThemePreference(value)) {
              setTheme(value);
            }
          }}
        >
          {THEME_PREFERENCES.map((preference) => {
            const Icon = THEME_ICONS[preference];
            return (
              <DropdownMenuRadioItem key={preference} value={preference}>
                <Icon aria-hidden="true" />
                {t(`theme.${preference}`)}
              </DropdownMenuRadioItem>
            );
          })}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
