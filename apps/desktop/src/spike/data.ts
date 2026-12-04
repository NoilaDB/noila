// Spike T1.6b: synthetic rows computed from the row index, so no grid holds a copy of the data.
// Throwaway code on the spike branch; only ADR-0005 is merged.

export const ROW_COUNT = 1_000_000;
export const ROW_HEIGHT = 34;

export interface SpikeColumn {
  readonly id: string;
  readonly title: string;
  readonly width: number;
}

export const COLUMNS: readonly SpikeColumn[] = [
  { id: "id", title: "id BIGINT", width: 90 },
  { id: "name", title: "name VARCHAR", width: 140 },
  { id: "city", title: "city VARCHAR", width: 120 },
  { id: "note", title: "note TEXT", width: 220 },
  { id: "amount", title: "amount DECIMAL", width: 120 },
  { id: "qty", title: "qty INT", width: 80 },
  { id: "big", title: "big BIGINT UNSIGNED", width: 190 },
  { id: "created", title: "created DATETIME", width: 170 },
  { id: "birthday", title: "birthday DATE", width: 110 },
  { id: "active", title: "active TINYINT(1)", width: 120 },
  { id: "email", title: "email VARCHAR", width: 200 },
  { id: "payload", title: "payload JSON", width: 260 },
];

const NAMES = ["Oʻgʻiloy", "Gʻayrat", "Shahnoza", "Jasur", "Dilnoza", "Sherzod", "Mohira", "Oybek"];
const CITIES = ["Тошкент", "Самарқанд", "Бухоро", "Москва", "Санкт-Петербург", "Хива"];
const NOTES = [
  "",
  "Salom dunyo 👋",
  "Привет, мир",
  "emoji 🚀🔥✅ and text",
  "Ўзбекистон — Oʻzbekiston",
  "A long note that does not fit in the column, so the grid has to clip it at the cell edge without wrapping or growing the row height at all.",
];

function hash(i: number): number {
  let h = Math.imul(i ^ 0x9e3779b9, 0x85ebca6b);
  h ^= h >>> 13;
  h = Math.imul(h, 0xc2b2ae35);
  h ^= h >>> 16;
  return h >>> 0;
}

function pick<T>(list: readonly T[], n: number): T {
  const value = list[n % list.length];
  if (value === undefined) {
    throw new Error("empty list");
  }
  return value;
}

function pad(n: number, width: number): string {
  return String(n).padStart(width, "0");
}

/** The text of one cell, or null for SQL NULL. */
export function cellText(row: number, col: number): string | null {
  const h = hash(row);
  switch (col) {
    case 0:
      return String(row + 1);
    case 1:
      return `${pick(NAMES, h)} ${String(row)}`;
    case 2:
      return pick(CITIES, h >>> 3);
    case 3:
      return pick(NOTES, h >>> 5);
    case 4:
      return `${String((h % 10_000_000) - 5_000_000)}.${pad(h % 100, 2)}`;
    case 5:
      return String((h % 2001) - 1000);
    case 6:
      return (18_446_744_073_709_551_615n - BigInt(row)).toString();
    case 7:
      return `20${pad(10 + (h % 17), 2)}-${pad(1 + (h % 12), 2)}-${pad(1 + (h % 28), 2)} ${pad(h % 24, 2)}:${pad(h % 60, 2)}:${pad((h >>> 7) % 60, 2)}`;
    case 8:
      return row % 5 === 0
        ? null
        : `19${pad(50 + (h % 50), 2)}-${pad(1 + (h % 12), 2)}-${pad(1 + (h % 28), 2)}`;
    case 9:
      return String(h % 2);
    case 10:
      if (row % 3 === 0) return null;
      if (row % 11 === 0) return "";
      return `user${String(row)}@example.test`;
    case 11:
      return `{"k": ${String(row)}, "tags": ["a", "b"], "ok": ${h % 2 === 0 ? "true" : "false"}}`;
    default:
      return null;
  }
}
