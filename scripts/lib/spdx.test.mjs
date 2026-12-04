import { describe, expect, it } from "vitest";
import { isLicenseAllowed, parseSpdx } from "./spdx.mjs";

const ALLOWED = ["MIT", "Apache-2.0", "ISC"];

describe("parseSpdx", () => {
  it("reads a single identifier", () => {
    expect(parseSpdx("MIT")).toEqual({ type: "license", id: "MIT" });
  });

  it("gives AND a higher precedence than OR", () => {
    expect(parseSpdx("MIT OR ISC AND Zlib")).toEqual({
      type: "or",
      left: { type: "license", id: "MIT" },
      right: {
        type: "and",
        left: { type: "license", id: "ISC" },
        right: { type: "license", id: "Zlib" },
      },
    });
  });

  it("keeps a WITH exception with its license", () => {
    expect(parseSpdx("Apache-2.0 WITH LLVM-exception")).toEqual({
      type: "license",
      id: "Apache-2.0 WITH LLVM-exception",
    });
  });

  it.each(["", "MIT OR", "(MIT", "MIT)", "AND MIT", "MIT ISC", "MIT WITH", "MIT and ISC"])(
    'rejects the malformed expression "%s"',
    (text) => {
      expect(() => parseSpdx(text)).toThrow();
    },
  );
});

describe("isLicenseAllowed", () => {
  it.each([
    ["MIT", true],
    ["mit", true],
    ["GPL-3.0-only", false],
    ["MIT OR GPL-3.0-only", true],
    ["GPL-3.0-only OR MIT", true],
    ["MIT AND ISC", true],
    ["MIT AND GPL-3.0-only", false],
    ["(MIT OR GPL-3.0-only) AND (ISC OR LGPL-2.1-only)", true],
    ["(MIT AND GPL-3.0-only) OR LGPL-2.1-only", false],
    ["Apache-2.0 WITH LLVM-exception", false],
    ["BlueOak-1.0.0", false],
  ])('treats "%s" as allowed: %s', (expression, expected) => {
    expect(isLicenseAllowed(expression, ALLOWED)).toBe(expected);
  });

  it("allows a WITH expression only when it is listed as a whole", () => {
    expect(
      isLicenseAllowed("Apache-2.0 WITH LLVM-exception", ["Apache-2.0 WITH LLVM-exception"]),
    ).toBe(true);
  });

  it("throws on text that is not an SPDX expression", () => {
    expect(() => isLicenseAllowed("SEE LICENSE IN LICENSE.txt", ALLOWED)).toThrow();
  });
});
