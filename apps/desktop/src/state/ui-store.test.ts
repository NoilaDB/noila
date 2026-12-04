import { describe, expect, it } from "vitest";
import {
  DEFAULT_UI_PREFERENCES,
  sanitizePreferences,
  UI_STORAGE_KEY,
  UI_STORAGE_VERSION,
  useUiStore,
} from "./ui-store";

function storedPreferences(): unknown {
  const raw = localStorage.getItem(UI_STORAGE_KEY);
  return raw === null ? null : JSON.parse(raw);
}

function seedStorage(state: unknown, version = UI_STORAGE_VERSION): void {
  localStorage.setItem(UI_STORAGE_KEY, JSON.stringify({ state, version }));
}

describe("UI preferences store", () => {
  it("starts with the system theme, the AI panel open and no stored layouts", () => {
    const { theme, aiPanelOpen, layouts } = useUiStore.getState();
    expect({ theme, aiPanelOpen, layouts }).toEqual(DEFAULT_UI_PREFERENCES);
  });

  it("writes every change to localStorage", () => {
    useUiStore.getState().setTheme("dark");
    useUiStore.getState().setAiPanelOpen(false);
    useUiStore.getState().setLayout("without-ai", { "noila-sidebar": 30, "noila-workspace": 70 });

    expect(storedPreferences()).toEqual({
      state: {
        theme: "dark",
        aiPanelOpen: false,
        layouts: { "without-ai": { "noila-sidebar": 30, "noila-workspace": 70 } },
      },
      version: UI_STORAGE_VERSION,
    });
  });

  it("stores only preferences, not functions or other state", () => {
    useUiStore.getState().setTheme("light");
    const stored = storedPreferences() as { state: Record<string, unknown> };
    expect(Object.keys(stored.state).sort()).toEqual(["aiPanelOpen", "layouts", "theme"]);
  });

  it("restores the stored preferences", async () => {
    seedStorage({
      theme: "light",
      aiPanelOpen: false,
      layouts: { "with-ai": { "noila-sidebar": 25, "noila-workspace": 50, "noila-ai": 25 } },
    });

    await useUiStore.persist.rehydrate();

    const { theme, aiPanelOpen, layouts } = useUiStore.getState();
    expect(theme).toBe("light");
    expect(aiPanelOpen).toBe(false);
    expect(layouts).toEqual({
      "with-ai": { "noila-sidebar": 25, "noila-workspace": 50, "noila-ai": 25 },
    });
  });

  it("falls back to the defaults for stored values of the wrong shape", async () => {
    seedStorage({
      theme: "purple",
      aiPanelOpen: "yes",
      layouts: { "with-ai": { "noila-sidebar": 150 }, unknown: { a: 1 } },
    });

    await useUiStore.persist.rehydrate();

    const { theme, aiPanelOpen, layouts } = useUiStore.getState();
    expect(theme).toBe(DEFAULT_UI_PREFERENCES.theme);
    expect(aiPanelOpen).toBe(DEFAULT_UI_PREFERENCES.aiPanelOpen);
    expect(layouts).toEqual({});
  });
});

describe("sanitizePreferences", () => {
  it("keeps valid values", () => {
    expect(
      sanitizePreferences({
        theme: "dark",
        aiPanelOpen: true,
        layouts: { "without-ai": { a: 40, b: 60 } },
      }),
    ).toEqual({ theme: "dark", aiPanelOpen: true, layouts: { "without-ai": { a: 40, b: 60 } } });
  });

  it("drops anything that is not an object", () => {
    expect(sanitizePreferences(null)).toEqual({});
    expect(sanitizePreferences("dark")).toEqual({});
    expect(sanitizePreferences([1, 2])).toEqual({});
  });

  it("drops layouts with sizes outside 0 to 100 or that are not numbers", () => {
    expect(
      sanitizePreferences({
        layouts: {
          "with-ai": { a: -1, b: 101 },
          "without-ai": { a: "50", b: 50 },
        },
      }),
    ).toEqual({ layouts: {} });
    expect(sanitizePreferences({ layouts: { "with-ai": { a: Number.NaN } } })).toEqual({
      layouts: {},
    });
  });
});
