// Light, dark and system themes (MASTER.md §13 T1.3). The `dark` class on <html> switches the palette in
// index.css. In system mode the webview's `prefers-color-scheme` decides, and changes apply at once.
// Inside Tauri the native window theme follows too, so the title bar matches the content.
// On Linux, Tauri's `dbus` feature is off, so the system preference may not reach the webview (KI-5).

import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect } from "react";
import { type ThemePreference, useUiStore } from "../state/ui-store";

export type ResolvedTheme = "light" | "dark";

export const DARK_SCHEME_QUERY = "(prefers-color-scheme: dark)";

export function resolveTheme(preference: ThemePreference, systemIsDark: boolean): ResolvedTheme {
  if (preference === "system") {
    return systemIsDark ? "dark" : "light";
  }
  return preference;
}

export function systemPrefersDark(): boolean {
  return window.matchMedia(DARK_SCHEME_QUERY).matches;
}

export function applyTheme(
  theme: ResolvedTheme,
  root: HTMLElement = document.documentElement,
): void {
  root.classList.toggle("dark", theme === "dark");
  root.dataset.theme = theme;
}

/** Sets the native window theme; `null` follows the operating system. */
async function applyNativeTheme(preference: ThemePreference): Promise<void> {
  if (!isTauri()) {
    return;
  }
  try {
    await getCurrentWindow().setTheme(preference === "system" ? null : preference);
  } catch (error) {
    // The content theme is already applied; only the title bar may not match.
    console.warn("Could not set the native window theme.", error);
  }
}

/** Applies the stored theme preference and keeps it applied while the preference or the system changes. */
export function useThemeSync(): void {
  const preference = useUiStore((state) => state.theme);

  useEffect(() => {
    const media = window.matchMedia(DARK_SCHEME_QUERY);
    const update = (): void => {
      applyTheme(resolveTheme(preference, media.matches));
    };
    update();
    void applyNativeTheme(preference);
    if (preference !== "system") {
      return undefined;
    }
    media.addEventListener("change", update);
    return () => {
      media.removeEventListener("change", update);
    };
  }, [preference]);
}
