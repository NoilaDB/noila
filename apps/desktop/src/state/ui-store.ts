// UI preferences (MASTER.md §5: Zustand for UI state): theme, AI panel visibility and panel widths.
// They persist in the webview's localStorage, which loads synchronously, so the first render already uses
// the saved theme and layout (ADR-0010). Nothing secret is ever stored here (R6).
// Window size and position are kept by the window-state plugin on the Rust side, not here.

import { create } from "zustand";
import { createJSONStorage, persist } from "zustand/middleware";

export type ThemePreference = "light" | "dark" | "system";

export const THEME_PREFERENCES: readonly ThemePreference[] = ["light", "dark", "system"];

/** Panel sizes in percent of the panel group, by panel id. */
export type PanelLayout = Record<string, number>;

/** The shell has one stored layout with the AI panel open and one without it. */
export type LayoutKey = "with-ai" | "without-ai";

export interface UiPreferences {
  theme: ThemePreference;
  aiPanelOpen: boolean;
  layouts: Partial<Record<LayoutKey, PanelLayout>>;
}

export interface UiState extends UiPreferences {
  setTheme: (theme: ThemePreference) => void;
  setAiPanelOpen: (open: boolean) => void;
  setLayout: (key: LayoutKey, layout: PanelLayout) => void;
}

export const UI_STORAGE_KEY = "noila.ui";
export const UI_STORAGE_VERSION = 1;

export const DEFAULT_UI_PREFERENCES: UiPreferences = {
  theme: "system",
  aiPanelOpen: true,
  layouts: {},
};

export function isThemePreference(value: unknown): value is ThemePreference {
  return typeof value === "string" && (THEME_PREFERENCES as readonly string[]).includes(value);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function sanitizeLayout(value: unknown): PanelLayout | undefined {
  if (!isRecord(value)) {
    return undefined;
  }
  const layout: PanelLayout = {};
  for (const [panelId, size] of Object.entries(value)) {
    if (typeof size !== "number" || !Number.isFinite(size) || size < 0 || size > 100) {
      return undefined;
    }
    layout[panelId] = size;
  }
  return Object.keys(layout).length > 0 ? layout : undefined;
}

/**
 * Keeps only the stored values that have the expected shape. Storage can hold data from an older version or
 * edited by hand; anything unexpected falls back to the default instead of breaking the UI.
 */
export function sanitizePreferences(stored: unknown): Partial<UiPreferences> {
  if (!isRecord(stored)) {
    return {};
  }
  const preferences: Partial<UiPreferences> = {};
  if (isThemePreference(stored.theme)) {
    preferences.theme = stored.theme;
  }
  if (typeof stored.aiPanelOpen === "boolean") {
    preferences.aiPanelOpen = stored.aiPanelOpen;
  }
  if (isRecord(stored.layouts)) {
    const layouts: Partial<Record<LayoutKey, PanelLayout>> = {};
    for (const key of ["with-ai", "without-ai"] as const) {
      const layout = sanitizeLayout(stored.layouts[key]);
      if (layout !== undefined) {
        layouts[key] = layout;
      }
    }
    preferences.layouts = layouts;
  }
  return preferences;
}

export const useUiStore = create<UiState>()(
  persist(
    (set) => ({
      ...DEFAULT_UI_PREFERENCES,
      setTheme: (theme) => {
        set({ theme });
      },
      setAiPanelOpen: (aiPanelOpen) => {
        set({ aiPanelOpen });
      },
      setLayout: (key, layout) => {
        set((state) => ({ layouts: { ...state.layouts, [key]: layout } }));
      },
    }),
    {
      name: UI_STORAGE_KEY,
      version: UI_STORAGE_VERSION,
      storage: createJSONStorage(() => localStorage),
      partialize: (state): UiPreferences => ({
        theme: state.theme,
        aiPanelOpen: state.aiPanelOpen,
        layouts: state.layouts,
      }),
      merge: (stored, current) => ({ ...current, ...sanitizePreferences(stored) }),
    },
  ),
);
