// The data grid's theme, from the app's light and dark tokens (src/index.css, T3.2, ADR-0005, ADR-0030). The grid
// draws on a canvas, so it gets colors and fonts as values, read again whenever the theme changes.

import { useEffect, useState } from "react";
import { canvasColor } from "./grid-colors";

/** The part of the grid library's theme that Noila sets: the names are the library's, the values ours. */
export interface GridTheme {
  accentColor: string;
  accentFg: string;
  accentLight: string;
  textDark: string;
  textMedium: string;
  textLight: string;
  textBubble: string;
  bgIconHeader: string;
  fgIconHeader: string;
  textHeader: string;
  textHeaderSelected: string;
  bgCell: string;
  bgCellMedium: string;
  bgHeader: string;
  bgHeaderHasFocus: string;
  bgHeaderHovered: string;
  bgBubble: string;
  bgBubbleSelected: string;
  bgSearchResult: string;
  borderColor: string;
  horizontalBorderColor: string;
  headerBottomBorderColor: string;
  drilldownBorder: string;
  linkColor: string;
  resizeIndicatorColor: string;
  fontFamily: string;
  baseFontStyle: string;
  headerFontStyle: string;
  markerFontStyle: string;
  editorFontSize: string;
  /** The backgrounds of the marks of staged edits (T3.4): a changed cell, a new row's cell, a deleted row's. */
  bgChanged: string;
  bgInserted: string;
  bgDeleted: string;
}

/** Reads a token of the palette, such as `background`, as CSS text. */
export type TokenReader = (name: string) => string;

/** The grid's theme from the palette's tokens and the app's font. */
export function gridTheme(token: TokenReader, fontFamily: string): GridTheme {
  const color = (name: string, alpha = 1) => canvasColor(token(name), alpha);
  return {
    accentColor: color("primary"),
    accentFg: color("primary-foreground"),
    accentLight: color("primary", 0.16),
    textDark: color("foreground"),
    textMedium: color("muted-foreground"),
    textLight: color("muted-foreground", 0.8),
    textBubble: color("foreground"),
    bgIconHeader: color("muted-foreground"),
    fgIconHeader: color("background"),
    textHeader: color("foreground"),
    textHeaderSelected: color("primary-foreground"),
    bgCell: color("background"),
    bgCellMedium: color("muted"),
    bgHeader: color("panel"),
    bgHeaderHasFocus: color("accent"),
    bgHeaderHovered: color("accent"),
    bgBubble: color("secondary"),
    bgBubbleSelected: color("background"),
    bgSearchResult: color("accent"),
    borderColor: color("border"),
    horizontalBorderColor: color("border"),
    headerBottomBorderColor: color("border"),
    drilldownBorder: "rgba(0, 0, 0, 0)",
    linkColor: color("primary"),
    resizeIndicatorColor: color("ring"),
    fontFamily,
    baseFontStyle: "13px",
    headerFontStyle: "600 12px",
    markerFontStyle: "11px",
    editorFontSize: "13px",
    bgChanged: color("changed", 0.28),
    bgInserted: color("inserted", 0.22),
    bgDeleted: color("destructive", 0.18),
  };
}

/** The monospaced font of the app, for binary values; Tailwind's `--font-mono`. */
export function monoFontFamily(root: HTMLElement = document.documentElement): string {
  const mono = getComputedStyle(root).getPropertyValue("--font-mono").trim();
  return mono === "" ? "ui-monospace, monospace" : mono;
}

function currentTheme(): GridTheme {
  const root = document.documentElement;
  const style = getComputedStyle(root);
  const font = getComputedStyle(document.body).fontFamily.trim();
  return gridTheme(
    (name) => style.getPropertyValue(`--${name}`),
    font === "" ? "ui-sans-serif, system-ui, sans-serif" : font,
  );
}

/** The grid's theme, read again when the `dark` class on <html> changes (src/theme/theme.ts). */
export function useGridTheme(): GridTheme {
  const [theme, setTheme] = useState(currentTheme);
  useEffect(() => {
    const observer = new MutationObserver(() => {
      setTheme(currentTheme());
    });
    observer.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["class", "data-theme"],
    });
    return () => {
      observer.disconnect();
    };
  }, []);
  return theme;
}
