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
 * Reads the asset list that the release workflow writes before it downloads the draft's assets: one
 * `<id><TAB><name>` line per asset, as `gh api …/releases/<id>/assets --jq '.[] | "\(.id)\t\(.name)"'` prints it.
 * @param {string} text
 * @returns {{ id: string, name: string }[]}
 */
export function parseAssetList(text) {
  return text
    .split(/\r?\n/)
    .filter((line) => line.trim() !== "")
    .map((line) => {
      const tab = line.indexOf("\t");
      const id = tab === -1 ? "" : line.slice(0, tab);
      if (!/^\d+$/.test(id)) {
        throw new Error(`asset list: expected "<id><TAB><name>", got ${JSON.stringify(line)}`);
      }
      return { id, name: line.slice(tab + 1) };
    });
}

/**
 * The release asset that an updater URL points to, or a reason why it points to none. tauri-action 1.0.0 writes
 * REST API asset URLs (`https://api.github.com/repos/<owner>/<name>/releases/assets/<id>`): they stay valid when
 * the draft is published, and the updater asks for them with `Accept: application/octet-stream`, which returns
 * the file (ADR-0014). Download URLs under the release's tag (`https://github.com/<owner>/<name>/releases/
 * download/<tag>/<file>`) are accepted too.
 * @param {string} url
 * @param {{ tag: string, repository: string, assets: readonly { id: string, name: string }[] }} release
 * @returns {{ asset: string } | { reason: string }}
 */
function updaterAsset(url, release) {
  const repository = release.repository.toLowerCase();
  const api = /^https:\/\/api\.github\.com\/repos\/([^/]+\/[^/]+)\/releases\/assets\/(\d+)$/i.exec(
    url,
  );
  if (api !== null) {
    const [, urlRepository, id] = api;
    if (urlRepository.toLowerCase() !== repository) {
      return {
        reason: `URL ${JSON.stringify(url)} is not in the repository ${release.repository}`,
      };
    }
    const asset = release.assets.find((candidate) => candidate.id === id);
    return asset === undefined
      ? {
          reason: `URL ${JSON.stringify(url)} names asset ${id}, which is not an asset of the release`,
        }
      : { asset: asset.name };
  }
  const prefix = `https://github.com/${repository}/releases/download/${release.tag}/`;
  if (url.toLowerCase().startsWith(prefix.toLowerCase())) {
    const name = decodeURIComponent(url.slice(prefix.length));
    return release.assets.some((candidate) => candidate.name === name)
      ? { asset: name }
      : { reason: `URL points to ${name}, which is not an asset of the release` };
  }
  return {
    reason: `URL ${JSON.stringify(url)} is neither an asset URL of ${release.repository} nor under ${prefix}`,
  };
}

/**
 * Checks the `latest.json` that tauri-action wrote to the draft release: the version, the release notes that the
 * in-app updater shows (ADR-0015), and for every required platform a URL that resolves to an asset of this release
 * and a signature that equals that asset's `.sig` file.
 * @param {unknown} manifest the parsed latest.json
 * @param {{ version: string, tag: string, repository: string, notes: string,
 *   assets: readonly { id: string, name: string }[], signatures: Readonly<Record<string, string>> }} release
 *   `repository` as `owner/name`; `notes` the version's CHANGELOG.md section; `assets` the release's assets;
 *   `signatures` the contents of its `.sig` files, by file name
 * @returns {{ ok: true, platforms: string[] } | { ok: false, reasons: string[] }}
 */
export function checkUpdaterManifest(manifest, release) {
  const reasons = [];
  const data =
    /** @type {{ version?: unknown, notes?: unknown,
     *   platforms?: Record<string, { signature?: unknown, url?: unknown }> }} */ (manifest ?? {});
  if (data.version !== release.version) {
    reasons.push(`version is ${JSON.stringify(data.version)}, expected "${release.version}"`);
  }
  // tauri-action trims its inputs, so the notes are compared without surrounding white space.
  const notes = typeof data.notes === "string" ? data.notes.trim() : "";
  if (notes === "") {
    reasons.push("notes are empty, expected the CHANGELOG.md section");
  } else if (notes !== release.notes.trim()) {
    reasons.push("notes differ from the CHANGELOG.md section");
  }
  const platforms = data.platforms ?? {};
  for (const name of UPDATER_PLATFORMS) {
    const entry = platforms[name];
    if (entry === undefined) {
      reasons.push(`platform ${name} is missing`);
      continue;
    }
    const signature = typeof entry.signature === "string" ? entry.signature.trim() : "";
    if (signature === "") {
      reasons.push(`platform ${name} has no signature`);
    }
    const resolved = updaterAsset(typeof entry.url === "string" ? entry.url : "", release);
    if ("reason" in resolved) {
      reasons.push(`platform ${name} ${resolved.reason}`);
      continue;
    }
    const sigFile = `${resolved.asset}.sig`;
    const expected = release.signatures[sigFile];
    if (expected === undefined) {
      reasons.push(`platform ${name} points to ${resolved.asset}, which has no ${sigFile}`);
    } else if (signature !== "" && signature !== expected.trim()) {
      reasons.push(`platform ${name} has a signature that differs from ${sigFile}`);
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
