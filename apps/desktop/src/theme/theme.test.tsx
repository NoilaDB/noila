import { act, fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { App } from "../App";
import { UI_STORAGE_KEY, UI_STORAGE_VERSION, useUiStore } from "../state/ui-store";
import { setSystemDark, systemDarkListenerCount } from "../test/stubs";
import { applyTheme, resolveTheme } from "./theme";

const root = document.documentElement;

function storedTheme(): unknown {
  const raw = localStorage.getItem(UI_STORAGE_KEY);
  return raw === null ? null : (JSON.parse(raw) as { state: { theme: unknown } }).state.theme;
}

describe("resolveTheme", () => {
  it("uses an explicit choice as it is", () => {
    expect(resolveTheme("light", true)).toBe("light");
    expect(resolveTheme("dark", false)).toBe("dark");
  });

  it("follows the system in system mode", () => {
    expect(resolveTheme("system", true)).toBe("dark");
    expect(resolveTheme("system", false)).toBe("light");
  });
});

describe("applyTheme", () => {
  it("sets and clears the dark class on <html>", () => {
    applyTheme("dark");
    expect(root.classList.contains("dark")).toBe(true);
    expect(root.dataset.theme).toBe("dark");
    applyTheme("light");
    expect(root.classList.contains("dark")).toBe(false);
    expect(root.dataset.theme).toBe("light");
  });
});

describe("theme in the app", () => {
  it("applies the stored dark theme on start", async () => {
    localStorage.setItem(
      UI_STORAGE_KEY,
      JSON.stringify({ state: { theme: "dark" }, version: UI_STORAGE_VERSION }),
    );
    await useUiStore.persist.rehydrate();

    render(<App />);

    expect(root.classList.contains("dark")).toBe(true);
  });

  it("follows the system color scheme in system mode, also when it changes", () => {
    setSystemDark(true);
    render(<App />);
    expect(root.classList.contains("dark")).toBe(true);

    act(() => {
      setSystemDark(false);
    });
    expect(root.classList.contains("dark")).toBe(false);

    act(() => {
      setSystemDark(true);
    });
    expect(root.classList.contains("dark")).toBe(true);
  });

  it("ignores the system color scheme once light or dark is chosen", () => {
    setSystemDark(true);
    render(<App />);

    act(() => {
      useUiStore.getState().setTheme("light");
    });
    expect(root.classList.contains("dark")).toBe(false);
    expect(systemDarkListenerCount()).toBe(0);

    act(() => {
      setSystemDark(false);
      setSystemDark(true);
    });
    expect(root.classList.contains("dark")).toBe(false);
  });

  it("switches the theme from the theme menu and stores the choice", async () => {
    render(<App />);
    expect(root.classList.contains("dark")).toBe(false);

    const trigger = screen.getByRole("button", { name: "Theme" });
    fireEvent.keyDown(trigger, { key: "Enter" });
    const dark = await screen.findByRole("menuitemradio", { name: "Dark" });
    expect(screen.getByRole("menuitemradio", { name: "System" }).getAttribute("aria-checked")).toBe(
      "true",
    );
    fireEvent.click(dark);

    expect(useUiStore.getState().theme).toBe("dark");
    expect(storedTheme()).toBe("dark");
    expect(root.classList.contains("dark")).toBe(true);
  });
});
