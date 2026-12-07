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
  parseAssetList,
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

describe("parseAssetList", () => {
  it("reads id and name per line, keeping tabs and spaces in names", () => {
    expect(
      parseAssetList("844920040\tNoila_0.1.0_amd64.deb\r\n844931456\tlatest.json\n\n7\ta\tb c\n"),
    ).toEqual([
      { id: "844920040", name: "Noila_0.1.0_amd64.deb" },
      { id: "844931456", name: "latest.json" },
      { id: "7", name: "a\tb c" },
    ]);
  });

  it("rejects a line without a numeric id", () => {
    expect(() => parseAssetList("latest.json\n")).toThrow('got "latest.json"');
    expect(() => parseAssetList("x1\tlatest.json\n")).toThrow("asset list");
  });
});

describe("checkUpdaterManifest", () => {
  // The shape of the latest.json that tauri-action 1.0.0 wrote for the test pre-release v0.0.1-test.1 (ADR-0014).
  const assets = [
    { id: "101", name: "Noila_0.1.0_x64-setup.exe" },
    { id: "102", name: "Noila_0.1.0_x64-setup.exe.sig" },
    { id: "201", name: "Noila_0.1.0_amd64.deb" },
    { id: "202", name: "Noila_0.1.0_amd64.deb.sig" },
    { id: "301", name: "Noila-0.1.0-1.x86_64.rpm" },
    { id: "302", name: "Noila-0.1.0-1.x86_64.rpm.sig" },
    { id: "401", name: "Noila_0.1.0_universal.app.tar.gz" },
    { id: "402", name: "Noila_0.1.0_universal.app.tar.gz.sig" },
    { id: "501", name: "Noila_0.1.0_universal.dmg" },
    { id: "601", name: "latest.json" },
  ];
  const signatures = {
    "Noila_0.1.0_x64-setup.exe.sig": "c2lnLWV4ZQ==",
    "Noila_0.1.0_amd64.deb.sig": "c2lnLWRlYg==\n",
    "Noila-0.1.0-1.x86_64.rpm.sig": "c2lnLXJwbQ==",
    "Noila_0.1.0_universal.app.tar.gz.sig": "c2lnLWFwcA==",
  };
  const notes = "### Added\n- In-app updates.\n";
  const release = {
    version: "0.1.0",
    tag: "v0.1.0",
    repository: "noiladb/noila",
    notes,
    assets,
    signatures,
  };
  const api = (id) => `https://api.github.com/repos/NoilaDB/noila/releases/assets/${id}`;
  const manifest = () => ({
    version: "0.1.0",
    notes: "### Added\n- In-app updates.",
    platforms: {
      "linux-x86_64": { signature: "c2lnLWRlYg==", url: api(201) },
      "linux-x86_64-deb": { signature: "c2lnLWRlYg==", url: api(201) },
      "linux-x86_64-rpm": { signature: "c2lnLXJwbQ==", url: api(301) },
      "windows-x86_64": { signature: "c2lnLWV4ZQ==", url: api(101) },
      "windows-x86_64-nsis": { signature: "c2lnLWV4ZQ==", url: api(101) },
      "darwin-aarch64": { signature: "c2lnLWFwcA==", url: api(401) },
      "darwin-x86_64": { signature: "c2lnLWFwcA==", url: api(401) },
      "darwin-universal": { signature: "c2lnLWFwcA==", url: api(401) },
    },
  });

  it("passes a complete manifest with asset URLs, comparing the repository without regard to case", () => {
    expect(checkUpdaterManifest(manifest(), release)).toEqual({
      ok: true,
      platforms: [
        "darwin-aarch64",
        "darwin-universal",
        "darwin-x86_64",
        "linux-x86_64",
        "linux-x86_64-deb",
        "linux-x86_64-rpm",
        "windows-x86_64",
        "windows-x86_64-nsis",
      ],
    });
  });

  it("accepts download URLs under the release's tag, decoding escaped names", () => {
    const download = manifest();
    download.platforms["windows-x86_64"].url =
      "https://github.com/noiladb/noila/releases/download/v0.1.0/Noila_0.1.0_x64-setup.exe";
    download.platforms["linux-x86_64"].url =
      "https://github.com/NoilaDB/noila/releases/download/v0.1.0/Noila%200.1.0.deb";
    const result = checkUpdaterManifest(download, {
      ...release,
      assets: [...assets, { id: "701", name: "Noila 0.1.0.deb" }],
      signatures: { ...signatures, "Noila 0.1.0.deb.sig": "c2lnLWRlYg==" },
    });
    expect(result.ok).toBe(true);
  });

  it("requires the CHANGELOG.md section as the notes, which the in-app updater shows", () => {
    const empty = manifest();
    empty.notes = "";
    expect(checkUpdaterManifest(empty, release)).toEqual({
      ok: false,
      reasons: ["notes are empty, expected the CHANGELOG.md section"],
    });
    const missing = manifest();
    delete missing.notes;
    expect(checkUpdaterManifest(missing, release).ok).toBe(false);
    const other = manifest();
    other.notes = "### Added\n- Something else.";
    expect(checkUpdaterManifest(other, release)).toEqual({
      ok: false,
      reasons: ["notes differ from the CHANGELOG.md section"],
    });
    const padded = manifest();
    padded.notes = "\n### Added\n- In-app updates.\n\n";
    expect(checkUpdaterManifest(padded, release).ok).toBe(true);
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
    broken.notes = "### Old";
    delete broken.platforms["darwin-aarch64"];
    broken.platforms["linux-x86_64"].signature = " ";
    broken.platforms["linux-x86_64-rpm"].signature = "c2lnLWRlYg==";
    broken.platforms["windows-x86_64"].url =
      "https://github.com/noiladb/noila/releases/download/v0.0.9/old.exe";
    broken.platforms["darwin-x86_64"].url = api(999);
    broken.platforms["linux-x86_64-deb"].url =
      "https://api.github.com/repos/someone/else/releases/assets/201";
    broken.platforms["windows-x86_64-nsis"].url = api(501);
    expect(checkUpdaterManifest(broken, release)).toEqual({
      ok: false,
      reasons: [
        'version is "0.0.9", expected "0.1.0"',
        "notes differ from the CHANGELOG.md section",
        'platform windows-x86_64 URL "https://github.com/noiladb/noila/releases/download/v0.0.9/old.exe" is neither an asset URL of noiladb/noila nor under https://github.com/noiladb/noila/releases/download/v0.1.0/',
        "platform linux-x86_64 has no signature",
        'platform linux-x86_64-deb URL "https://api.github.com/repos/someone/else/releases/assets/201" is not in the repository noiladb/noila',
        "platform linux-x86_64-rpm has a signature that differs from Noila-0.1.0-1.x86_64.rpm.sig",
        'platform darwin-x86_64 URL "https://api.github.com/repos/NoilaDB/noila/releases/assets/999" names asset 999, which is not an asset of the release',
        "platform darwin-aarch64 is missing",
      ],
    });
  });

  it("requires a .sig file next to the asset a platform points to", () => {
    const toDmg = manifest();
    toDmg.platforms["darwin-x86_64"].url = api(501);
    expect(checkUpdaterManifest(toDmg, release)).toEqual({
      ok: false,
      reasons: [
        "platform darwin-x86_64 points to Noila_0.1.0_universal.dmg, which has no Noila_0.1.0_universal.dmg.sig",
      ],
    });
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
