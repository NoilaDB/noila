import { describe, expect, it } from "vitest";
import {
  SKIP_LABEL,
  evaluateChangelog,
  hasSkipTrailer,
  unreleasedSection,
} from "./changelog-gate.mjs";

const BEFORE = `# Changelog

Intro text.

## [Unreleased]

### Added

- A window.

## [0.1.0] - 2027-01-10

### Added

- Something old.

[Unreleased]: https://github.com/noiladb/noila/compare/v0.1.0...HEAD
`;

const WITH_ENTRY = BEFORE.replace("- A window.\n", "- A window.\n- A help menu.\n");
const OLD_SECTION_CHANGED = BEFORE.replace("- Something old.", "- Something old, reworded.");

describe("unreleasedSection", () => {
  it("returns the lines up to the next version heading", () => {
    expect(unreleasedSection(BEFORE)).toBe("### Added\n\n- A window.");
  });

  it("stops at link reference definitions when no version follows", () => {
    const text = "## [Unreleased]\n\n- One.\n\n[Unreleased]: https://example.com/commits/main\n";
    expect(unreleasedSection(text)).toBe("- One.");
  });

  it("ignores Windows line endings", () => {
    expect(unreleasedSection(BEFORE.replace(/\n/g, "\r\n"))).toBe("### Added\n\n- A window.");
  });

  it("returns null without an [Unreleased] heading", () => {
    expect(unreleasedSection("# Changelog\n\n## [0.1.0]\n")).toBeNull();
  });
});

describe("hasSkipTrailer", () => {
  it("finds the trailer on a line of its own, in any commit", () => {
    expect(
      hasSkipTrailer(["feat: a\n\nTask: T1.7", "docs: b\n\nTask: T1.7\nChangelog: skip\n"]),
    ).toBe(true);
    expect(hasSkipTrailer(["docs: b\n\nchangelog:  SKIP"])).toBe(true);
  });

  it("does not take the words elsewhere for the trailer", () => {
    expect(hasSkipTrailer(["docs: explain the Changelog: skip trailer"])).toBe(false);
    expect(hasSkipTrailer(["docs: b\n\nChangelog: skipped because"])).toBe(false);
    expect(hasSkipTrailer([])).toBe(false);
  });
});

describe("evaluateChangelog", () => {
  const noSkip = { commitMessages: ["feat: add a help menu\n\nTask: T1.5"], labels: [] };

  it("passes when the [Unreleased] section changed", () => {
    expect(
      evaluateChangelog({ baseChangelog: BEFORE, headChangelog: WITH_ENTRY, ...noSkip }),
    ).toEqual({
      ok: true,
      reason: "the [Unreleased] section of CHANGELOG.md changed",
    });
  });

  it("fails when nothing changed and nothing says skip", () => {
    const result = evaluateChangelog({ baseChangelog: BEFORE, headChangelog: BEFORE, ...noSkip });
    expect(result.ok).toBe(false);
    expect(result.reason).toContain("no entry under [Unreleased]");
  });

  it("fails when only a released version's section changed", () => {
    const result = evaluateChangelog({
      baseChangelog: BEFORE,
      headChangelog: OLD_SECTION_CHANGED,
      ...noSkip,
    });
    expect(result.ok).toBe(false);
  });

  it("passes with the skip trailer", () => {
    const result = evaluateChangelog({
      baseChangelog: BEFORE,
      headChangelog: BEFORE,
      commitMessages: ["ci: add CI\n\nTask: T1.7\nChangelog: skip"],
      labels: [],
    });
    expect(result).toEqual({ ok: true, reason: 'a commit has the trailer "Changelog: skip"' });
  });

  it("passes with the skip label", () => {
    const result = evaluateChangelog({
      baseChangelog: BEFORE,
      headChangelog: BEFORE,
      commitMessages: noSkip.commitMessages,
      labels: ["documentation", SKIP_LABEL],
    });
    expect(result.ok).toBe(true);
    expect(result.reason).toContain(SKIP_LABEL);
  });

  it("passes when the pull request creates the changelog", () => {
    expect(
      evaluateChangelog({ baseChangelog: null, headChangelog: WITH_ENTRY, ...noSkip }).ok,
    ).toBe(true);
  });

  it("fails when the head has no [Unreleased] section", () => {
    for (const headChangelog of [null, "# Changelog\n"]) {
      const result = evaluateChangelog({ baseChangelog: BEFORE, headChangelog, ...noSkip });
      expect(result).toEqual({
        ok: false,
        reason: "CHANGELOG.md has no [Unreleased] section at the pull request's head",
      });
    }
  });
});
