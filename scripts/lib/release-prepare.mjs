// `pnpm release:prepare <version>` (MASTER.md §10.3, ADR-0016): sets the new version in every file that carries
// it, moves the `[Unreleased]` section of CHANGELOG.md under the new version with the date, and appends the open
// entries of KNOWN_ISSUES.md as the version's "Known issues". Pure functions on file contents;
// scripts/release-prepare.mjs reads and writes the files.

import { changelogSection } from "./changelog-gate.mjs";
import { isValidVersion, workspaceVersion } from "./release-info.mjs";

/**
 * @param {string} identifier
 * @returns {boolean}
 */
function isNumeric(identifier) {
  return /^\d+$/.test(identifier);
}

/**
 * Compares two versions by Semantic Versioning precedence (§11 of the specification): major, minor and patch as
 * numbers; a version with a pre-release part comes before the same version without one; pre-release identifiers
 * compare one by one, numbers as numbers and below text.
 * @param {string} a
 * @param {string} b
 * @returns {number} negative when a comes first, 0 when equal, positive when b comes first
 */
export function compareVersions(a, b) {
  const split = (/** @type {string} */ version) => {
    const dash = version.indexOf("-");
    const core = (dash === -1 ? version : version.slice(0, dash)).split(".").map(BigInt);
    const pre = dash === -1 ? [] : version.slice(dash + 1).split(".");
    return { core, pre };
  };
  const left = split(a);
  const right = split(b);
  for (let i = 0; i < 3; i += 1) {
    if (left.core[i] !== right.core[i]) {
      return left.core[i] < right.core[i] ? -1 : 1;
    }
  }
  if (left.pre.length === 0 || right.pre.length === 0) {
    return right.pre.length - left.pre.length;
  }
  for (let i = 0; i < Math.min(left.pre.length, right.pre.length); i += 1) {
    const x = left.pre[i];
    const y = right.pre[i];
    if (x === y) {
      continue;
    }
    if (isNumeric(x) && isNumeric(y)) {
      return BigInt(x) < BigInt(y) ? -1 : 1;
    }
    if (isNumeric(x) !== isNumeric(y)) {
      return isNumeric(x) ? -1 : 1;
    }
    return x < y ? -1 : 1;
  }
  return left.pre.length - right.pre.length;
}

/**
 * Checks that `next` may follow `current`: a valid version without build metadata, and newer.
 * @param {string} current
 * @param {string} next
 * @returns {{ ok: true } | { ok: false, reason: string }}
 */
export function checkNextVersion(current, next) {
  if (!isValidVersion(next)) {
    return {
      ok: false,
      reason: `"${next}" is not a Semantic Versioning version without build metadata (for example 0.1.0)`,
    };
  }
  if (compareVersions(next, current) <= 0) {
    return { ok: false, reason: `${next} is not newer than the current version ${current}` };
  }
  return { ok: true };
}

/**
 * Sets `version` in `[workspace.package]` of the root Cargo.toml. Only that line changes.
 * @param {string} cargoToml
 * @param {string} version
 * @returns {string}
 */
export function setWorkspaceVersion(cargoToml, version) {
  const lines = cargoToml.split("\n");
  let inSection = false;
  for (let i = 0; i < lines.length; i += 1) {
    const header = /^\s*\[([^\]]+)\]\s*(?:#.*)?\r?$/.exec(lines[i]);
    if (header) {
      inSection = header[1].trim() === "workspace.package";
      continue;
    }
    if (inSection && /^\s*version\s*=\s*"[^"]*"/.test(lines[i])) {
      lines[i] = lines[i].replace(/"[^"]*"/, `"${version}"`);
      const result = lines.join("\n");
      if (workspaceVersion(result) !== version) {
        throw new Error("Cargo.toml: the workspace version could not be set");
      }
      return result;
    }
  }
  throw new Error("Cargo.toml: no version in [workspace.package]");
}

/**
 * Sets the top-level `"version"` of a JSON file (package.json, tauri.conf.json) without reformatting it.
 * @param {string} json
 * @param {string} version
 * @param {string} file for error messages
 * @returns {string}
 */
export function setJsonVersion(json, version, file) {
  const current = /** @type {{ version?: unknown }} */ (JSON.parse(json)).version;
  if (typeof current !== "string") {
    throw new Error(`${file}: no top-level "version"`);
  }
  // The top-level key is the first "version" key in these files; the parse below proves it.
  const result = json.replace(/("version"\s*:\s*)"[^"]*"/, `$1"${version}"`);
  const updated = /** @type {{ version?: unknown }} */ (JSON.parse(result)).version;
  if (updated !== version) {
    throw new Error(`${file}: the top-level "version" could not be set`);
  }
  return result;
}

/**
 * Sets the version of the workspace's own packages (the entries without a `source`) in Cargo.lock.
 * @param {string} cargoLock
 * @param {readonly string[]} names the workspace packages
 * @param {string} version
 * @returns {string}
 */
export function setLockedVersions(cargoLock, names, version) {
  const parts = cargoLock.split(/(?=^\[\[package\]\]\r?$)/m);
  const found = new Set();
  const result = parts.map((part) => {
    const name = /^name = "([^"]*)"\r?$/m.exec(part)?.[1];
    if (name === undefined || !names.includes(name) || /^source = /m.test(part)) {
      return part;
    }
    found.add(name);
    return part.replace(/^version = "[^"]*"(\r?)$/m, `version = "${version}"$1`);
  });
  const missing = names.filter((name) => !found.has(name));
  if (missing.length > 0) {
    throw new Error(`Cargo.lock: no entry for ${missing.join(", ")}`);
  }
  return result.join("");
}

/**
 * The open entries of KNOWN_ISSUES.md: each `### KI-<n>: <title>` under `## Open`, with its `- Detail:` text. The
 * detail goes on to the next field or entry, across blank lines when the next paragraph is indented, as a paragraph
 * after a list inside the item is.
 * @param {string} knownIssues
 * @returns {{ id: string, title: string, detail: string | null }[]}
 */
export function openKnownIssues(knownIssues) {
  const lines = knownIssues.replace(/\r\n/g, "\n").split("\n");
  const start = lines.findIndex((line) => /^## Open\s*$/.test(line));
  if (start === -1) {
    throw new Error('KNOWN_ISSUES.md has no "## Open" section');
  }
  /** @type {{ id: string, title: string, detail: string | null }[]} */
  const issues = [];
  /** @type {{ id: string, title: string, detail: string | null } | null} */
  let current = null;
  let inDetail = false;
  let afterBlank = false;
  for (const line of lines.slice(start + 1)) {
    if (/^## /.test(line)) {
      break;
    }
    const heading = /^### (KI-\d+):\s*(.+?)\s*$/.exec(line);
    if (heading) {
      current = { id: heading[1], title: heading[2], detail: null };
      issues.push(current);
      inDetail = false;
      afterBlank = false;
      continue;
    }
    if (current === null) {
      continue;
    }
    if (line.trim() === "") {
      afterBlank = true;
      continue;
    }
    const field = /^- ([A-Z][A-Za-z ]*):\s*(.*)$/.exec(line);
    if (field) {
      inDetail = field[1] === "Detail";
      if (inDetail) {
        current.detail = field[2].trim();
      }
    } else if (afterBlank && !/^\s/.test(line)) {
      inDetail = false;
    } else if (inDetail && current.detail !== null) {
      current.detail = `${current.detail} ${line.trim()}`;
    }
    afterBlank = false;
  }
  return issues;
}

/**
 * The "Known issues" subsection of a released version.
 * @param {readonly { id: string, title: string, detail: string | null }[]} issues
 * @returns {string}
 */
export function knownIssuesSection(issues) {
  if (issues.length === 0) {
    return "### Known issues\n\nNone are known.";
  }
  const items = issues.map(({ id, title, detail }) => {
    const heading = /[.!?]$/.test(title) ? title : `${title}.`;
    return detail === null || detail === ""
      ? `- **${id}: ${heading}**`
      : `- **${id}: ${heading}** ${detail}`;
  });
  return `### Known issues\n\nCopied from \`KNOWN_ISSUES.md\` at release time.\n\n${items.join("\n")}`;
}

/**
 * Moves the `[Unreleased]` section under `## [<version>] - <date>`, appends the known issues, leaves an empty
 * `[Unreleased]` section, and updates the link references at the end of the file.
 * @param {string} changelog
 * @param {{ version: string, date: string, knownIssues: string }} release
 * @returns {string}
 */
export function releaseChangelog(changelog, { version, date, knownIssues }) {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) {
    throw new Error(`the date "${date}" is not YYYY-MM-DD`);
  }
  const text = changelog.replace(/\r\n/g, "\n");
  if (changelogSection(text, version) !== null) {
    throw new Error(`CHANGELOG.md already has a "## [${version}]" section`);
  }
  const unreleased = changelogSection(text, "Unreleased");
  if (unreleased === null) {
    throw new Error('CHANGELOG.md has no "## [Unreleased]" section');
  }
  if (unreleased === "") {
    throw new Error(
      "the [Unreleased] section of CHANGELOG.md is empty: there is nothing to release",
    );
  }

  const lines = text.split("\n");
  const start = lines.findIndex((line) => /^## \[Unreleased\]\s*$/i.test(line));
  let end = start + 1;
  while (end < lines.length && !/^## /.test(lines[end]) && !/^\[[^\]]+\]:\s/.test(lines[end])) {
    end += 1;
  }
  const previous = lines
    .slice(end)
    .map((line) => /^## \[([^\]]+)\]/.exec(line)?.[1])
    .find((name) => name !== undefined);

  const section = [
    "## [Unreleased]",
    "",
    `## [${version}] - ${date}`,
    "",
    unreleased,
    "",
    knownIssues,
    "",
  ];
  const rest = lines.slice(end);
  const updated = [...lines.slice(0, start), ...section, ...rest];

  const linkIndex = updated.findIndex((line) => /^\[Unreleased\]:\s/i.test(line));
  if (linkIndex === -1) {
    throw new Error("CHANGELOG.md has no [Unreleased] link reference");
  }
  const repository = /^\[Unreleased\]:\s+(https:\/\/github\.com\/[^/\s]+\/[^/\s]+)/i.exec(
    updated[linkIndex],
  )?.[1];
  if (repository === undefined) {
    throw new Error("the [Unreleased] link reference does not point to a GitHub repository");
  }
  const versionLink =
    previous === undefined
      ? `[${version}]: ${repository}/releases/tag/v${version}`
      : `[${version}]: ${repository}/compare/v${previous}...v${version}`;
  updated.splice(
    linkIndex,
    1,
    `[Unreleased]: ${repository}/compare/v${version}...HEAD`,
    versionLink,
  );
  return updated.join("\n");
}
