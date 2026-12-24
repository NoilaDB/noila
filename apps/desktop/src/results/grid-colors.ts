// Colors for the data grid (T3.2, ADR-0030). The app's palette is written in OKLCH (src/index.css), but the grid
// draws on a canvas and blends colors with its own parser, which reads only `rgb()` and hex colors. So each token is
// converted to sRGB here, with the conversion of the CSS Color 4 specification.

/** An sRGB color with 8-bit channels and an alpha between 0 and 1. */
export interface Rgba {
  r: number;
  g: number;
  b: number;
  a: number;
}

const OKLCH = /^oklch\(\s*([\d.]+%?)\s+([\d.]+%?)\s+([\d.]+)(?:deg)?\s*(?:\/\s*([\d.]+%?)\s*)?\)$/i;

function amount(text: string, percentOf: number): number {
  return text.endsWith("%") ? (Number.parseFloat(text) / 100) * percentOf : Number.parseFloat(text);
}

/** A linear-light sRGB channel, gamma-encoded and clamped to 0..255. */
function encode(linear: number): number {
  const encoded = linear <= 0.0031308 ? 12.92 * linear : 1.055 * Math.pow(linear, 1 / 2.4) - 0.055;
  return Math.round(Math.min(1, Math.max(0, encoded)) * 255);
}

/** Converts `oklch(L C H)` or `oklch(L C H / A)` to sRGB, or returns `null` for any other text. */
export function oklchToRgba(text: string): Rgba | null {
  const match = OKLCH.exec(text.trim());
  if (match === null) {
    return null;
  }
  const [, lightness = "0", chroma = "0", hue = "0", alpha] = match;
  const l = amount(lightness, 1);
  const c = amount(chroma, 0.4);
  const h = (Number.parseFloat(hue) * Math.PI) / 180;
  const a = c * Math.cos(h);
  const b = c * Math.sin(h);
  const lms = [
    (l + 0.3963377774 * a + 0.2158037573 * b) ** 3,
    (l - 0.1055613458 * a - 0.0638541728 * b) ** 3,
    (l - 0.0894841775 * a - 1.291485548 * b) ** 3,
  ] as const;
  const [long, medium, short] = lms;
  return {
    r: encode(4.0767416621 * long - 3.3077115913 * medium + 0.2309699292 * short),
    g: encode(-1.2684380046 * long + 2.6097574011 * medium - 0.3413193965 * short),
    b: encode(-0.0041960863 * long - 0.7034186147 * medium + 1.707614701 * short),
    a: alpha === undefined ? 1 : Math.min(1, Math.max(0, amount(alpha, 1))),
  };
}

/** `color` as `rgb()` or `rgba()` text if it is OKLCH, with `alpha` applied; other colors are returned as they are. */
export function canvasColor(color: string, alpha = 1): string {
  const rgba = oklchToRgba(color);
  if (rgba === null) {
    return color.trim();
  }
  const opacity = Math.round(rgba.a * alpha * 1000) / 1000;
  return opacity === 1
    ? `rgb(${String(rgba.r)}, ${String(rgba.g)}, ${String(rgba.b)})`
    : `rgba(${String(rgba.r)}, ${String(rgba.g)}, ${String(rgba.b)}, ${String(opacity)})`;
}
