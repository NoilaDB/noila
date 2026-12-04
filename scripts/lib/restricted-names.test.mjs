import { describe, expect, it } from "vitest";
import { RESTRICTED_NAME_DIGESTS, digestOf, findRestrictedNames } from "./restricted-names.mjs";

// The real names must not appear in this file (R1), so the finder is tested with harmless words.
const DIGESTS = [digestOf("example"), digestOf("sample")];

describe("findRestrictedNames", () => {
  it("finds a name regardless of case and reports its line", () => {
    expect(findRestrictedNames("first\nan EXAMPLE here\nlast", DIGESTS)).toEqual([2]);
  });

  it("finds a name inside a longer word", () => {
    expect(findRestrictedNames("counterexamples", DIGESTS)).toEqual([1]);
  });

  it("reports each line once, in order", () => {
    expect(findRestrictedNames("sample\nnone\nexample sample example", DIGESTS)).toEqual([1, 3]);
  });

  it("finds nothing in text without the names", () => {
    expect(findRestrictedNames("exampl samp le", DIGESTS)).toEqual([]);
  });
});

describe("RESTRICTED_NAME_DIGESTS", () => {
  it("holds the two names restricted by R1, as digests only", () => {
    expect(RESTRICTED_NAME_DIGESTS.map((digest) => digest.length)).toEqual([7, 11]);
    for (const digest of RESTRICTED_NAME_DIGESTS) {
      expect(digest.sha256).toMatch(/^[0-9a-f]{64}$/);
    }
  });

  it("uses the same digest form as digestOf", () => {
    const digest = digestOf("Example");
    expect(digest).toEqual(digestOf("example"));
    expect(digest.length).toBe(7);
  });
});
