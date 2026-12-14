import { describe, expect, it } from "vitest";
import { charCount, takeChars } from "./chars";

describe("character counts", () => {
  it("counts code points as Rust's chars() does", () => {
    expect(charCount("")).toBe(0);
    expect(charCount("Orders")).toBe(6);
    expect(charCount("Buxoro — склад")).toBe(14);
    // An emoji outside the Basic Multilingual Plane is one code point, two UTF-16 units.
    expect("🙂".length).toBe(2);
    expect(charCount("a🙂b")).toBe(3);
  });

  it("takes whole code points", () => {
    expect(takeChars("a🙂b", 2)).toBe("a🙂");
    expect(takeChars("abc", 0)).toBe("");
    expect(takeChars("abc", 10)).toBe("abc");
  });
});
