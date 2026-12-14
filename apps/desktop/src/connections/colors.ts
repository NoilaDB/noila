// The color marks of connections. Our own palette (MASTER.md R1): mid tones that stand out on the light and the
// dark sidebar alike. Tailwind finds the class names here, so they are written out in full.
import type { ConnectionColor } from "../ipc/bindings";

export const CONNECTION_COLORS: readonly ConnectionColor[] = [
  "red",
  "orange",
  "yellow",
  "green",
  "teal",
  "blue",
  "purple",
  "pink",
];

export const COLOR_CLASSES: Record<ConnectionColor, string> = {
  red: "bg-red-500",
  orange: "bg-orange-500",
  yellow: "bg-yellow-400",
  green: "bg-green-600",
  teal: "bg-teal-500",
  blue: "bg-blue-500",
  purple: "bg-purple-500",
  pink: "bg-pink-500",
};
