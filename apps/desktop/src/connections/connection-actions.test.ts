import { describe, expect, it } from "vitest";
import { charCount } from "../lib/chars";
import { copyName, MAX_NAME_CHARS } from "./connection-actions";

const format = (name: string) => `${name} (copy)`;

describe("copyName", () => {
  it("adds the suffix to a short name", () => {
    expect(copyName("Orders", format)).toBe("Orders (copy)");
  });

  it("shortens a long name so that the copy stays within the limit", () => {
    const long = "ж".repeat(98) + "🙂🙂";
    const copy = copyName(long, format);
    expect(charCount(copy)).toBe(MAX_NAME_CHARS);
    expect(copy.endsWith(" (copy)")).toBe(true);
    expect(copy.startsWith("ж".repeat(93))).toBe(true);
  });
});
