import { act, renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { canvasColor, oklchToRgba } from "./grid-colors";
import { gridTheme, useGridTheme } from "./grid-theme";

describe("the grid's colors", () => {
  it("converts OKLCH to sRGB", () => {
    expect(oklchToRgba("oklch(1 0 0)")).toEqual({ r: 255, g: 255, b: 255, a: 1 });
    expect(oklchToRgba("oklch(0 0 0)")).toEqual({ r: 0, g: 0, b: 0, a: 1 });
    // sRGB red, green and blue, as CSS Color 4 gives them in OKLCH.
    expect(oklchToRgba("oklch(0.627955 0.257683 29.2339)")).toEqual({ r: 255, g: 0, b: 0, a: 1 });
    expect(oklchToRgba("oklch(0.86644 0.294827 142.4953)")).toEqual({ r: 0, g: 255, b: 0, a: 1 });
    expect(oklchToRgba("oklch(0.452014 0.313214 264.052)")).toEqual({ r: 0, g: 0, b: 255, a: 1 });
    expect(oklchToRgba("oklch(50% 0 0deg / 50%)")).toEqual({ r: 99, g: 99, b: 99, a: 0.5 });
    expect(oklchToRgba("#ffffff")).toBeNull();
  });

  it("writes colors as the canvas parser of the grid reads them", () => {
    expect(canvasColor("oklch(1 0 0)")).toBe("rgb(255, 255, 255)");
    expect(canvasColor(" oklch(0 0 0) ", 0.16)).toBe("rgba(0, 0, 0, 0.16)");
    expect(canvasColor("#4f5dff")).toBe("#4f5dff");
  });
});

describe("the grid's theme", () => {
  const LIGHT: Record<string, string> = {
    background: "oklch(1 0 0)",
    foreground: "oklch(0 0 0)",
    primary: "oklch(0.627955 0.257683 29.2339)",
    changed: "oklch(1 0 0)",
    inserted: "oklch(0 0 0)",
    destructive: "oklch(0.627955 0.257683 29.2339)",
  };

  it("comes from the app's tokens", () => {
    const theme = gridTheme((name) => LIGHT[name] ?? "oklch(0.5 0 0)", "Test Sans");
    expect(theme.bgCell).toBe("rgb(255, 255, 255)");
    expect(theme.textDark).toBe("rgb(0, 0, 0)");
    expect(theme.accentColor).toBe("rgb(255, 0, 0)");
    expect(theme.accentLight).toBe("rgba(255, 0, 0, 0.16)");
    expect(theme.borderColor).toBe("rgb(99, 99, 99)");
    expect(theme.fontFamily).toBe("Test Sans");
    // The marks of staged edits (T3.4).
    expect(theme.bgChanged).toBe("rgba(255, 255, 255, 0.28)");
    expect(theme.bgInserted).toBe("rgba(0, 0, 0, 0.22)");
    expect(theme.bgDeleted).toBe("rgba(255, 0, 0, 0.18)");
    for (const value of Object.values(theme)) {
      expect(value).not.toMatch(/oklch/);
    }
  });

  it("is read again when the theme changes", async () => {
    const root = document.documentElement;
    root.style.setProperty("--background", "oklch(1 0 0)");
    const { result } = renderHook(() => useGridTheme());
    expect(result.current.bgCell).toBe("rgb(255, 255, 255)");
    await act(async () => {
      root.style.setProperty("--background", "oklch(0 0 0)");
      root.classList.add("dark");
      // The MutationObserver reports after the current task.
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    expect(result.current.bgCell).toBe("rgb(0, 0, 0)");
    root.style.removeProperty("--background");
  });
});
