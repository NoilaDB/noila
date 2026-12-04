import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { evaluatePolicy } from "./license-policy.mjs";

/** @param {string} name @param {string} license @param {string} version */
const pkg = (name, license, version = "1.0.0") => ({ name, license, versions: [version] });

const POLICY = {
  allow: ["MIT", "Apache-2.0"],
  devOnlyExceptions: [
    { package: "dev-tool", license: "BlueOak-1.0.0", reason: "test", adr: "ADR-0000" },
  ],
};

describe("evaluatePolicy", () => {
  it("passes when every license is allowed and every exception is used", () => {
    const all = [
      pkg("a", "MIT"),
      pkg("b", "MIT OR GPL-3.0-only"),
      pkg("dev-tool", "BlueOak-1.0.0"),
    ];
    const result = evaluatePolicy(all, [pkg("a", "MIT")], POLICY);
    expect(result.problems).toEqual([]);
    expect(result.exceptionsUsed).toEqual(["dev-tool (BlueOak-1.0.0)"]);
  });

  it("fails on a license outside the allow list", () => {
    const all = [pkg("gpl-thing", "GPL-3.0-only"), pkg("dev-tool", "BlueOak-1.0.0")];
    const { problems } = evaluatePolicy(all, [], POLICY);
    expect(problems).toHaveLength(1);
    expect(problems[0]).toContain("gpl-thing");
  });

  it("fails when a development-only exception is used by a production dependency", () => {
    const tool = pkg("dev-tool", "BlueOak-1.0.0");
    const { problems } = evaluatePolicy([tool], [tool], POLICY);
    expect(problems).toHaveLength(2);
    expect(problems[0]).toContain("production dependency");
    expect(problems[1]).toContain("unused exception");
  });

  it("does not apply an exception to a different license of the same package", () => {
    const { problems } = evaluatePolicy([pkg("dev-tool", "CC-BY-4.0")], [], POLICY);
    expect(problems.some((problem) => problem.includes('"CC-BY-4.0" is not allowed'))).toBe(true);
  });

  it("fails on an unused exception", () => {
    const { problems } = evaluatePolicy([pkg("a", "MIT")], [], POLICY);
    expect(problems).toEqual([
      "unused exception for dev-tool (BlueOak-1.0.0): remove it from scripts/js-license-policy.json",
    ]);
  });

  it("fails on a license value that is not an SPDX expression", () => {
    const all = [pkg("odd", "SEE LICENSE IN LICENSE"), pkg("dev-tool", "BlueOak-1.0.0")];
    const { problems } = evaluatePolicy(all, [], POLICY);
    expect(problems).toHaveLength(1);
    expect(problems[0]).toContain("cannot read license");
  });
});

describe("scripts/js-license-policy.json", () => {
  const policy = JSON.parse(
    readFileSync(new URL("../js-license-policy.json", import.meta.url), "utf8"),
  );

  it("allows exactly the licenses that deny.toml allows", () => {
    const denyToml = readFileSync(new URL("../../deny.toml", import.meta.url), "utf8");
    const allowBlock = /\[licenses\][\s\S]*?\nallow = \[([\s\S]*?)\n\]/.exec(denyToml);
    expect(allowBlock).not.toBeNull();
    const rustAllow = [...(allowBlock?.[1] ?? "").matchAll(/^\s*"([^"]+)",?\s*$/gm)].map(
      (match) => match[1],
    );
    expect(rustAllow.length).toBeGreaterThan(0);
    expect([...policy.allow].sort()).toEqual([...rustAllow].sort());
  });

  it("records a reason and an ADR for every exception", () => {
    for (const exception of policy.devOnlyExceptions) {
      expect(exception.reason).toMatch(/\S/);
      expect(exception.adr).toMatch(/^ADR-\d{4}$/);
    }
  });
});
