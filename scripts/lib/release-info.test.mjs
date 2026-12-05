import { describe, expect, it } from "vitest";
import { changelogSection } from "./changelog-gate.mjs";
import {
  checkTag,
  checkUpdaterManifest,
  checkVersions,
  formatChecksums,
  isPrerelease,
  isValidVersion,
  lockedWorkspacePackages,
  releaseNotes,
  workspaceVersion,
} from "./release-info.mjs";

const CHANGELOG = `# Changelog

## [Unreleased]

## [0.2.0-beta.1] - 2027-02-01

### Fixed

- A crash.

## [0.1.0] - 2027-01-10

### Added

- A window.

## [0.0.9] - 2027-01-01

[Unreleased]: https://github.com/noiladb/noila/compare/v0.2.0-beta.1...HEAD
[0.1.0]: https://github.com/noiladb/noila/releases/tag/v0.1.0
`;

describe("isValidVersion", () => {
  it("accepts releases and pre-releases", () => {
    for (const version of [
      "0.0.0",
      "0.1.0",
      "1.20.3",
      "0.1.0-beta.1",
      "0.1.0-rc.2",
      "0.0.1-test.1",
    ]) {
      expect(isValidVersion(version), version).toBe(true);
    }
  });

  it("rejects build metadata, leading zeros, a leading v and partial versions", () => {
    for (const version of [
      "0.1.0+build.5",
      "01.0.0",
      "0.01.0",
      "v0.1.0",
      "0.1",
      "0.1.0-",
      "0.1.0-01",
      "",
    ]) {
      expect(isValidVersion(version), version).toBe(false);
    }
  });
});

describe("isPrerelease", () => {
  it("is true only with a pre-release part", () => {
    expect(isPrerelease("0.1.0-beta.1")).toBe(true);
    expect(isPrerelease("0.1.0")).toBe(false);
  });
});

describe("workspaceVersion", () => {
  it("reads the version of [workspace.package], not of another table", () => {
    const toml = [
      "[workspace]",
      'members = ["a"]',
      "",
      "[workspace.dependencies]",
      'serde = { version = "1.0.0" }',
      "",
      "[workspace.package] # shared",
      'edition = "2024"',
      'version = "0.3.1"',
      "",
      "[profile.release]",
      'version = "9.9.9"',
    ].join("\r\n");
    expect(workspaceVersion(toml)).toBe("0.3.1");
  });

  it("returns null without [workspace.package]", () => {
    expect(workspaceVersion('[package]\nversion = "1.0.0"\n')).toBeNull();
  });
});

describe("lockedWorkspacePackages", () => {
  it("lists the packages without a source", () => {
    const lock = [
      "version = 4",
      "",
      "[[package]]",
      'name = "noila"',
      'version = "0.1.0"',
      "dependencies = [",
      ' "serde",',
      "]",
      "",
      "[[package]]",
      'name = "serde"',
      'version = "1.0.229"',
      'source = "registry+https://github.com/rust-lang/crates.io-index"',
      "",
      "[[package]]",
      'name = "noila-storage"',
      'version = "0.1.0"',
      "",
    ].join("\n");
    expect(lockedWorkspacePackages(lock)).toEqual([
      { name: "noila", version: "0.1.0" },
      { name: "noila-storage", version: "0.1.0" },
    ]);
  });
});

describe("checkVersions", () => {
  it("passes when every file has the same valid version", () => {
    expect(checkVersions({ "Cargo.toml": "0.1.0", "package.json": "0.1.0" })).toEqual({
      ok: true,
      version: "0.1.0",
    });
  });

  it("names each file and its version when they differ", () => {
    const result = checkVersions({ "Cargo.toml": "0.1.0", "tauri.conf.json": "0.1.1" });
    expect(result).toEqual({
      ok: false,
      reason: "the versions differ: Cargo.toml 0.1.0, tauri.conf.json 0.1.1",
    });
  });

  it("names the files without a version", () => {
    const result = checkVersions({
      "Cargo.toml": "0.1.0",
      "package.json": undefined,
      "Cargo.lock": null,
    });
    expect(result).toEqual({ ok: false, reason: "no version found in package.json, Cargo.lock" });
  });

  it("rejects an invalid version even when the files agree", () => {
    expect(checkVersions({ a: "0.1.0+5", b: "0.1.0+5" }).ok).toBe(false);
  });
});

describe("checkTag", () => {
  it("accepts v followed by exactly the version", () => {
    expect(checkTag("v0.1.0", "0.1.0")).toEqual({ ok: true });
    expect(checkTag("v0.2.0-beta.1", "0.2.0-beta.1")).toEqual({ ok: true });
  });

  it("rejects another version, a missing v or a suffix", () => {
    for (const tag of ["v0.1.1", "0.1.0", "v0.1.0-test", "v0.1.0 ", "release-0.1.0"]) {
      expect(checkTag(tag, "0.1.0").ok, tag).toBe(false);
    }
    expect(checkTag("v0.1.1", "0.1.0")).toEqual({
      ok: false,
      reason: 'the tag "v0.1.1" does not match the version 0.1.0; expected "v0.1.0"',
    });
  });
});

describe("changelogSection", () => {
  it("finds a dated section and stops at the next heading", () => {
    expect(changelogSection(CHANGELOG, "0.1.0")).toBe("### Added\n\n- A window.");
  });

  it("stops at the link definitions", () => {
    expect(changelogSection(CHANGELOG, "0.0.9")).toBe("");
  });

  it("does not match a version that only starts the same", () => {
    expect(changelogSection(CHANGELOG, "0.2.0")).toBeNull();
  });
});

describe("releaseNotes", () => {
  it("returns the version's section", () => {
    expect(releaseNotes(CHANGELOG, "0.2.0-beta.1")).toEqual({
      ok: true,
      notes: "### Fixed\n\n- A crash.",
    });
  });

  it("fails without a section", () => {
    expect(releaseNotes(CHANGELOG, "0.3.0")).toEqual({
      ok: false,
      reason: 'CHANGELOG.md has no "## [0.3.0]" section',
    });
  });

  it("fails on an empty section", () => {
    expect(releaseNotes(CHANGELOG, "0.0.9")).toEqual({
      ok: false,
      reason: 'the "## [0.0.9]" section of CHANGELOG.md is empty',
    });
  });
});

describe("checkUpdaterManifest", () => {
  const release = {
    version: "0.1.0",
    tag: "v0.1.0",
    repository: "NoilaDB/noila",
    assets: [
      "Noila_0.1.0_x64-setup.exe",
      "Noila_0.1.0_amd64.deb",
      "Noila-0.1.0-1.x86_64.rpm",
      "Noila_0.1.0_universal.app.tar.gz",
    ],
  };
  const url = (file) => `https://github.com/noiladb/noila/releases/download/v0.1.0/${file}`;
  const manifest = () => ({
    version: "0.1.0",
    notes: "### Added",
    platforms: {
      "windows-x86_64": { signature: "c2ln", url: url("Noila_0.1.0_x64-setup.exe") },
      "windows-x86_64-nsis": { signature: "c2ln", url: url("Noila_0.1.0_x64-setup.exe") },
      "linux-x86_64": { signature: "c2ln", url: url("Noila_0.1.0_amd64.deb") },
      "linux-x86_64-deb": { signature: "c2ln", url: url("Noila_0.1.0_amd64.deb") },
      "linux-x86_64-rpm": { signature: "c2ln", url: url("Noila-0.1.0-1.x86_64.rpm") },
      "darwin-x86_64": { signature: "c2ln", url: url("Noila_0.1.0_universal.app.tar.gz") },
      "darwin-aarch64": { signature: "c2ln", url: url("Noila_0.1.0_universal.app.tar.gz") },
    },
  });

  it("passes a complete manifest, comparing the owner without regard to case", () => {
    expect(checkUpdaterManifest(manifest(), release)).toEqual({
      ok: true,
      platforms: [
        "darwin-aarch64",
        "darwin-x86_64",
        "linux-x86_64",
        "linux-x86_64-deb",
        "linux-x86_64-rpm",
        "windows-x86_64",
        "windows-x86_64-nsis",
      ],
    });
  });

  it("requires an entry for each Linux package type", () => {
    const withoutRpm = manifest();
    delete withoutRpm.platforms["linux-x86_64-rpm"];
    expect(checkUpdaterManifest(withoutRpm, release)).toEqual({
      ok: false,
      reasons: ["platform linux-x86_64-rpm is missing"],
    });
  });

  it("lists every problem", () => {
    const broken = manifest();
    broken.version = "0.0.9";
    delete broken.platforms["darwin-aarch64"];
    broken.platforms["linux-x86_64"].signature = " ";
    broken.platforms["windows-x86_64"].url =
      "https://github.com/noiladb/noila/releases/download/v0.0.9/old.exe";
    broken.platforms["darwin-x86_64"].url = url("Noila_0.1.0_x64.app.tar.gz");
    expect(checkUpdaterManifest(broken, release)).toEqual({
      ok: false,
      reasons: [
        'version is "0.0.9", expected "0.1.0"',
        'platform windows-x86_64 URL "https://github.com/noiladb/noila/releases/download/v0.0.9/old.exe" is not under https://github.com/noiladb/noila/releases/download/v0.1.0/',
        "platform linux-x86_64 has no signature",
        "platform darwin-x86_64 points to Noila_0.1.0_x64.app.tar.gz, which is not an asset of the release",
        "platform darwin-aarch64 is missing",
      ],
    });
  });

  it("decodes escaped asset names", () => {
    const spaced = manifest();
    spaced.platforms["linux-x86_64"].url = url("Noila%200.1.0.deb");
    const result = checkUpdaterManifest(spaced, {
      ...release,
      assets: [...release.assets, "Noila 0.1.0.deb"],
    });
    expect(result.ok).toBe(true);
  });

  it("fails on something that is not a manifest", () => {
    expect(checkUpdaterManifest(null, release).ok).toBe(false);
  });
});

describe("formatChecksums", () => {
  it("writes sha256sum lines sorted by name, without the list itself", () => {
    const files = [
      { name: "latest.json", sha256: "b".repeat(64) },
      { name: "SHA256SUMS.txt", sha256: "c".repeat(64) },
      { name: "Noila_0.1.0_x64-setup.exe", sha256: "a".repeat(64) },
    ];
    expect(formatChecksums(files)).toBe(
      `${"a".repeat(64)}  Noila_0.1.0_x64-setup.exe\n${"b".repeat(64)}  latest.json\n`,
    );
  });
});
