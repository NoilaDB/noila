// Checks for a release (MASTER.md §9.3, §10.3, ADR-0014): one version number in every file that carries it, a
// tag that names exactly that version, and release notes from the version's CHANGELOG.md section. Pure functions;
// scripts/release-info.mjs reads the files and the tag.

import { changelogSection } from "./changelog-gate.mjs";

// Semantic Versioning 2.0.0, without build metadata (`+…`): Cargo and the installers would drop it.
const SEMVER =
  /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-((?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*))?$/;

/**
 * @param {string} version
 * @returns {boolean}
 */
export function isValidVersion(version) {
  return SEMVER.test(version);
}

/**
 * A version with a pre-release part (`0.1.0-beta.1`) is published as a GitHub pre-release.
 * @param {string} version
 * @returns {boolean}
 */
export function isPrerelease(version) {
  return version.includes("-");
}

/**
 * The `version` of `[workspace.package]` in the root Cargo.toml.
 * @param {string} cargoToml
 * @returns {string | null}
 */
export function workspaceVersion(cargoToml) {
  let inSection = false;
  for (const line of cargoToml.replace(/\r\n/g, "\n").split("\n")) {
    const header = /^\s*\[([^\]]+)\]\s*(?:#.*)?$/.exec(line);
    if (header) {
      inSection = header[1].trim() === "workspace.package";
      continue;
    }
    const version = inSection ? /^\s*version\s*=\s*"([^"]*)"/.exec(line) : null;
    if (version) {
      return version[1];
    }
  }
  return null;
}

/**
 * The versions of the workspace's own packages in Cargo.lock: the packages without a `source`.
 * @param {string} cargoLock
 * @returns {{ name: string, version: string }[]}
 */
export function lockedWorkspacePackages(cargoLock) {
  return cargoLock
    .replace(/\r\n/g, "\n")
    .split(/^\[\[package\]\]$/m)
    .slice(1)
    .map((block) => ({
      name: /^name = "([^"]*)"$/m.exec(block)?.[1],
      version: /^version = "([^"]*)"$/m.exec(block)?.[1],
      external: /^source = /m.test(block),
    }))
    .filter((pkg) => !pkg.external && pkg.name !== undefined && pkg.version !== undefined)
    .map(({ name, version }) => ({ name: String(name), version: String(version) }));
}

/**
 * Checks that every file states the same valid version.
 * @param {Record<string, string | null | undefined>} versions file label → version found there
 * @returns {{ ok: true, version: string } | { ok: false, reason: string }}
 */
export function checkVersions(versions) {
  const entries = Object.entries(versions);
  const missing = entries.filter(([, version]) => typeof version !== "string" || version === "");
  if (missing.length > 0) {
    return { ok: false, reason: `no version found in ${missing.map(([file]) => file).join(", ")}` };
  }
  const distinct = [...new Set(entries.map(([, version]) => String(version)))];
  if (distinct.length !== 1) {
    const list = entries.map(([file, version]) => `${file} ${String(version)}`).join(", ");
    return { ok: false, reason: `the versions differ: ${list}` };
  }
  const [version] = distinct;
  if (!isValidVersion(version)) {
    return {
      ok: false,
      reason: `"${version}" is not a Semantic Versioning version without build metadata`,
    };
  }
  return { ok: true, version };
}

/**
 * A release tag is `v` followed by exactly the version in the files.
 * @param {string} tag
 * @param {string} version
 * @returns {{ ok: true } | { ok: false, reason: string }}
 */
export function checkTag(tag, version) {
  if (tag === `v${version}`) {
    return { ok: true };
  }
  return {
    ok: false,
    reason: `the tag "${tag}" does not match the version ${version}; expected "v${version}"`,
  };
}

/**
 * The release notes: the version's section of CHANGELOG.md, which must exist and must not be empty.
 * @param {string} changelog
 * @param {string} version
 * @returns {{ ok: true, notes: string } | { ok: false, reason: string }}
 */
export function releaseNotes(changelog, version) {
  const section = changelogSection(changelog, version);
  if (section === null) {
    return { ok: false, reason: `CHANGELOG.md has no "## [${version}]" section` };
  }
  if (section === "") {
    return { ok: false, reason: `the "## [${version}]" section of CHANGELOG.md is empty` };
  }
  return { ok: true, notes: section };
}

// The updater platforms that every release must serve (MASTER.md §9.1, ADR-0014): Windows on x86-64; Linux on
// x86-64, as the generic entry and one entry per package type (releases ship the .deb and the .rpm, no AppImage);
// macOS on both architectures, which the universal build covers.
export const UPDATER_PLATFORMS = [
  "windows-x86_64",
  "linux-x86_64",
  "linux-x86_64-deb",
  "linux-x86_64-rpm",
  "darwin-x86_64",
  "darwin-aarch64",
];

/**
 * Checks the `latest.json` that tauri-action wrote to the draft release: the version, a signature and a URL for
 * every required platform, and URLs that name an asset of this release under its tag.
 * @param {unknown} manifest the parsed latest.json
 * @param {{ version: string, tag: string, repository: string, assets: readonly string[] }} release
 *   `repository` as `owner/name`; `assets` the file names in the release
 * @returns {{ ok: true, platforms: string[] } | { ok: false, reasons: string[] }}
 */
export function checkUpdaterManifest(manifest, release) {
  const reasons = [];
  const data =
    /** @type {{ version?: unknown, platforms?: Record<string, { signature?: unknown, url?: unknown }> }} */ (
      manifest ?? {}
    );
  if (data.version !== release.version) {
    reasons.push(`version is ${JSON.stringify(data.version)}, expected "${release.version}"`);
  }
  const platforms = data.platforms ?? {};
  const prefix =
    `https://github.com/${release.repository}/releases/download/${release.tag}/`.toLowerCase();
  for (const name of UPDATER_PLATFORMS) {
    const entry = platforms[name];
    if (entry === undefined) {
      reasons.push(`platform ${name} is missing`);
      continue;
    }
    if (typeof entry.signature !== "string" || entry.signature.trim() === "") {
      reasons.push(`platform ${name} has no signature`);
    }
    const url = typeof entry.url === "string" ? entry.url : "";
    if (!url.toLowerCase().startsWith(prefix)) {
      reasons.push(`platform ${name} URL ${JSON.stringify(url)} is not under ${prefix}`);
      continue;
    }
    const asset = decodeURIComponent(url.slice(prefix.length));
    if (!release.assets.includes(asset)) {
      reasons.push(`platform ${name} points to ${asset}, which is not an asset of the release`);
    }
  }
  return reasons.length === 0
    ? { ok: true, platforms: Object.keys(platforms).sort() }
    : { ok: false, reasons };
}

export const CHECKSUMS_FILE = "SHA256SUMS.txt";

/**
 * A checksum list in the format of `sha256sum`, which `sha256sum --check` and PowerShell users can verify: one
 * `<hex>  <file>` line per file, sorted by file name, without the list itself.
 * @param {readonly { name: string, sha256: string }[]} files
 * @returns {string}
 */
export function formatChecksums(files) {
  return files
    .filter((file) => file.name !== CHECKSUMS_FILE)
    .toSorted((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0))
    .map((file) => `${file.sha256}  ${file.name}\n`)
    .join("");
}
