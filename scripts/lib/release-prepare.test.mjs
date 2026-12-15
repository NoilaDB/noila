import { describe, expect, it } from "vitest";
import { changelogSection } from "./changelog-gate.mjs";
import { lockedWorkspacePackages, releaseNotes, workspaceVersion } from "./release-info.mjs";
import {
  checkNextVersion,
  compareVersions,
  knownIssuesSection,
  openKnownIssues,
  releaseChangelog,
  setJsonVersion,
  setLockedVersions,
  setWorkspaceVersion,
} from "./release-prepare.mjs";

describe("compareVersions", () => {
  it("orders versions by Semantic Versioning precedence", () => {
    // The example order from §11 of the specification, plus numeric fields with several digits.
    const ordered = [
      "0.0.0",
      "0.1.0",
      "0.9.0",
      "0.10.0",
      "1.0.0-alpha",
      "1.0.0-alpha.1",
      "1.0.0-alpha.beta",
      "1.0.0-beta",
      "1.0.0-beta.2",
      "1.0.0-beta.11",
      "1.0.0-rc.1",
      "1.0.0",
      "1.0.1",
      "1.1.0",
      "2.0.0",
    ];
    for (let i = 0; i < ordered.length; i += 1) {
      for (let j = 0; j < ordered.length; j += 1) {
        expect(Math.sign(compareVersions(ordered[i], ordered[j]))).toBe(Math.sign(i - j));
      }
    }
  });
});

describe("checkNextVersion", () => {
  it("accepts a newer release or pre-release", () => {
    expect(checkNextVersion("0.0.0", "0.1.0")).toEqual({ ok: true });
    expect(checkNextVersion("0.1.0", "0.1.1")).toEqual({ ok: true });
    expect(checkNextVersion("0.1.0", "0.2.0-beta.1")).toEqual({ ok: true });
    expect(checkNextVersion("0.2.0-beta.1", "0.2.0")).toEqual({ ok: true });
  });

  it("refuses the same, an older or an invalid version", () => {
    expect(checkNextVersion("0.1.0", "0.1.0")).toEqual({
      ok: false,
      reason: "0.1.0 is not newer than the current version 0.1.0",
    });
    expect(checkNextVersion("0.1.0", "0.1.0-rc.1")).toEqual({
      ok: false,
      reason: "0.1.0-rc.1 is not newer than the current version 0.1.0",
    });
    for (const version of ["v0.1.0", "0.1", "0.1.0+build.1", "01.0.0", ""]) {
      const result = checkNextVersion("0.0.0", version);
      expect(result.ok).toBe(false);
    }
  });
});

describe("setWorkspaceVersion", () => {
  const cargoToml = `[workspace]
members = ["a"]

[workspace.package]
version = "0.0.0"
edition = "2024"

[workspace.dependencies]
serde = { version = "1.0.0" }
`;

  it("changes only the workspace version", () => {
    const result = setWorkspaceVersion(cargoToml, "0.1.0");
    expect(workspaceVersion(result)).toBe("0.1.0");
    expect(result).toBe(cargoToml.replace('version = "0.0.0"', 'version = "0.1.0"'));
  });

  it("fails without a workspace version", () => {
    expect(() => setWorkspaceVersion("[workspace]\n", "0.1.0")).toThrow(
      "Cargo.toml: no version in [workspace.package]",
    );
  });
});

describe("setJsonVersion", () => {
  it("changes only the top-level version and keeps the formatting", () => {
    const json =
      '{\n  "name": "x",\n  "version": "0.0.0",\n  "dependencies": { "y": "1.0.0" }\n}\n';
    expect(setJsonVersion(json, "0.1.0", "package.json")).toBe(
      json.replace('"version": "0.0.0"', '"version": "0.1.0"'),
    );
  });

  it("fails when the first version key is not the top-level one", () => {
    const json = '{ "a": { "version": "9.9.9" }, "version": "0.0.0" }';
    expect(() => setJsonVersion(json, "0.1.0", "x.json")).toThrow(
      'x.json: the top-level "version" could not be set',
    );
    expect(() => setJsonVersion('{ "name": "x" }', "0.1.0", "x.json")).toThrow(
      'x.json: no top-level "version"',
    );
  });
});

describe("setLockedVersions", () => {
  const lock = `version = 4

[[package]]
name = "noila"
version = "0.0.0"
dependencies = [
 "noila-storage",
]

[[package]]
name = "noila-storage"
version = "0.0.0"

[[package]]
name = "serde"
version = "0.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
`;

  it("changes the workspace packages and nothing else", () => {
    const result = setLockedVersions(lock, ["noila", "noila-storage"], "0.1.0");
    expect(lockedWorkspacePackages(result)).toEqual([
      { name: "noila", version: "0.1.0" },
      { name: "noila-storage", version: "0.1.0" },
    ]);
    expect(result).toContain(
      'name = "serde"\nversion = "0.0.0"\nsource = "registry+https://github.com/rust-lang/crates.io-index"',
    );
    expect(result.split("\n")).toHaveLength(lock.split("\n").length);
  });

  it("fails when a workspace package is missing", () => {
    expect(() => setLockedVersions(lock, ["noila", "other"], "0.1.0")).toThrow(
      "Cargo.lock: no entry for other",
    );
  });
});

const KNOWN_ISSUES = `# Known issues

Intro.

Last reviewed: 2027-01-01.

## Open

### KI-1: The application has no features yet
- Area: whole product
- Since: 2026-12-04
- Detail: Only the window exists.
- Closed by: the first release.

### KI-4: Something ends with a question?
- Area: security
- Detail: A detail
  that continues on the next line.
- Closed by: a test.

### KI-5: A list and a paragraph after it
- Detail: It cannot:
  - do one thing;
  - do another.

  A paragraph that belongs to the detail.
- Closed by: both.

### KI-6: Text after a blank line that is not indented
- Detail: The detail.

Not part of it.

### KI-7: No detail here
- Area: tooling

## Closed

### KI-3: An old issue
- Detail: Fixed.
`;

describe("openKnownIssues", () => {
  it("reads the open entries with their detail", () => {
    expect(openKnownIssues(KNOWN_ISSUES)).toEqual([
      {
        id: "KI-1",
        title: "The application has no features yet",
        detail: "Only the window exists.",
      },
      {
        id: "KI-4",
        title: "Something ends with a question?",
        detail: "A detail that continues on the next line.",
      },
      {
        id: "KI-5",
        title: "A list and a paragraph after it",
        detail: "It cannot: - do one thing; - do another. A paragraph that belongs to the detail.",
      },
      {
        id: "KI-6",
        title: "Text after a blank line that is not indented",
        detail: "The detail.",
      },
      { id: "KI-7", title: "No detail here", detail: null },
    ]);
  });

  it("fails without an Open section", () => {
    expect(() => openKnownIssues("# Known issues\n")).toThrow(
      'KNOWN_ISSUES.md has no "## Open" section',
    );
  });
});

describe("knownIssuesSection", () => {
  it("lists each issue with its title and detail", () => {
    expect(knownIssuesSection(openKnownIssues(KNOWN_ISSUES))).toBe(
      [
        "### Known issues",
        "",
        "Copied from `KNOWN_ISSUES.md` at release time.",
        "",
        "- **KI-1: The application has no features yet.** Only the window exists.",
        "- **KI-4: Something ends with a question?** A detail that continues on the next line.",
        "- **KI-5: A list and a paragraph after it.** It cannot: - do one thing; - do another. A paragraph that belongs to the detail.",
        "- **KI-6: Text after a blank line that is not indented.** The detail.",
        "- **KI-7: No detail here.**",
      ].join("\n"),
    );
  });

  it("says when there are none", () => {
    expect(knownIssuesSection([])).toBe("### Known issues\n\nNone are known.");
  });
});

const FIRST = `# Changelog

Every user-visible change updates the \`[Unreleased]\` section.

## [Unreleased]

### Added

- A window.

[Unreleased]: https://github.com/noiladb/noila/commits/main
`;

const ISSUES = "### Known issues\n\n- **KI-1: One.** Detail.";

describe("releaseChangelog", () => {
  it("releases the first version", () => {
    const result = releaseChangelog(FIRST, {
      version: "0.1.0",
      date: "2027-01-10",
      knownIssues: ISSUES,
    });
    expect(result).toBe(`# Changelog

Every user-visible change updates the \`[Unreleased]\` section.

## [Unreleased]

## [0.1.0] - 2027-01-10

### Added

- A window.

### Known issues

- **KI-1: One.** Detail.

[Unreleased]: https://github.com/noiladb/noila/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/noiladb/noila/releases/tag/v0.1.0
`);
    // The release workflow finds the section and an empty [Unreleased].
    expect(releaseNotes(result, "0.1.0")).toEqual({
      ok: true,
      notes: "### Added\n\n- A window.\n\n### Known issues\n\n- **KI-1: One.** Detail.",
    });
    expect(changelogSection(result, "Unreleased")).toBe("");
  });

  it("releases a later version and links it to the previous one", () => {
    const first = releaseChangelog(FIRST, {
      version: "0.1.0",
      date: "2027-01-10",
      knownIssues: ISSUES,
    });
    const withEntry = first.replace(
      "## [Unreleased]\n",
      "## [Unreleased]\n\n### Fixed\n\n- The update dialog.\n",
    );
    const result = releaseChangelog(withEntry, {
      version: "0.1.1",
      date: "2027-01-20",
      knownIssues: "### Known issues\n\nNone are known.",
    });
    expect(changelogSection(result, "0.1.1")).toBe(
      "### Fixed\n\n- The update dialog.\n\n### Known issues\n\nNone are known.",
    );
    expect(changelogSection(result, "0.1.0")).toBe(changelogSection(first, "0.1.0"));
    expect(result).toContain(
      [
        "[Unreleased]: https://github.com/noiladb/noila/compare/v0.1.1...HEAD",
        "[0.1.1]: https://github.com/noiladb/noila/compare/v0.1.0...v0.1.1",
        "[0.1.0]: https://github.com/noiladb/noila/releases/tag/v0.1.0",
      ].join("\n"),
    );
    expect(result.indexOf("## [0.1.1] - 2027-01-20")).toBeLessThan(result.indexOf("## [0.1.0]"));
  });

  it("refuses an empty [Unreleased] section, an existing version and a bad date", () => {
    const released = releaseChangelog(FIRST, {
      version: "0.1.0",
      date: "2027-01-10",
      knownIssues: ISSUES,
    });
    expect(() =>
      releaseChangelog(released, { version: "0.1.1", date: "2027-01-20", knownIssues: ISSUES }),
    ).toThrow("the [Unreleased] section of CHANGELOG.md is empty: there is nothing to release");
    expect(() =>
      releaseChangelog(released.replace("## [Unreleased]\n", "## [Unreleased]\n\n- x\n"), {
        version: "0.1.0",
        date: "2027-01-20",
        knownIssues: ISSUES,
      }),
    ).toThrow('CHANGELOG.md already has a "## [0.1.0]" section');
    expect(() =>
      releaseChangelog(FIRST, { version: "0.1.0", date: "10.01.2027", knownIssues: ISSUES }),
    ).toThrow('the date "10.01.2027" is not YYYY-MM-DD');
  });

  it("needs a GitHub link reference for [Unreleased]", () => {
    expect(() =>
      releaseChangelog(FIRST.replace(/^\[Unreleased\]:.*$/m, ""), {
        version: "0.1.0",
        date: "2027-01-10",
        knownIssues: ISSUES,
      }),
    ).toThrow("CHANGELOG.md has no [Unreleased] link reference");
  });
});
