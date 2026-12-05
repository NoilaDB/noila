// Release checks (ADR-0014), run by .github/workflows/release.yml before anything is built or published.
// Usage: node scripts/release-info.mjs [--tag <tag>] [--notes <file>]
// - Always: the Cargo workspace, Cargo.lock, tauri.conf.json and both package.json files state one valid version.
// - With --tag: the tag is `v<version>`, and CHANGELOG.md has a non-empty section for the version.
// - With --notes: that section is written to the file, as the body of the draft release.
// In GitHub Actions, `version`, `prerelease` and `tag` are written to $GITHUB_OUTPUT.

import { appendFileSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import {
  checkTag,
  checkVersions,
  isPrerelease,
  lockedWorkspacePackages,
  releaseNotes,
  workspaceVersion,
} from "./lib/release-info.mjs";

const root = fileURLToPath(new URL("..", import.meta.url));

/**
 * @param {string} path relative to the repository root
 * @returns {string}
 */
function read(path) {
  return readFileSync(join(root, path), "utf8");
}

/**
 * @param {string} path
 * @returns {string | undefined}
 */
function jsonVersion(path) {
  const value = /** @type {{ version?: unknown }} */ (JSON.parse(read(path))).version;
  return typeof value === "string" ? value : undefined;
}

/**
 * @param {string} message
 * @returns {never}
 */
function fail(message) {
  console.error(`FAIL release: ${message}`);
  process.exit(1);
}

const { values } = parseArgs({
  options: { tag: { type: "string" }, notes: { type: "string" } },
  strict: true,
});

/** @type {Record<string, string | null | undefined>} */
const versions = {
  "Cargo.toml [workspace.package]": workspaceVersion(read("Cargo.toml")),
  "apps/desktop/src-tauri/tauri.conf.json": jsonVersion("apps/desktop/src-tauri/tauri.conf.json"),
  "package.json": jsonVersion("package.json"),
  "apps/desktop/package.json": jsonVersion("apps/desktop/package.json"),
};
const locked = lockedWorkspacePackages(read("Cargo.lock"));
if (locked.length === 0) {
  fail("Cargo.lock lists no workspace packages");
}
for (const pkg of locked) {
  versions[`Cargo.lock ${pkg.name}`] = pkg.version;
}

const checked = checkVersions(versions);
if (!checked.ok) {
  fail(checked.reason);
}
const { version } = checked;
const prerelease = isPrerelease(version);
console.log(
  `Version ${version} in ${Object.keys(versions).length} places${prerelease ? " (pre-release)" : ""}.`,
);

if (values.tag !== undefined) {
  const tag = checkTag(values.tag, version);
  if (!tag.ok) {
    fail(tag.reason);
  }
  console.log(`Tag ${values.tag} matches.`);
}

if (values.tag !== undefined || values.notes !== undefined) {
  const notes = releaseNotes(read("CHANGELOG.md"), version);
  if (!notes.ok) {
    fail(notes.reason);
  }
  console.log(`Release notes: ${notes.notes.split("\n").length} lines from CHANGELOG.md.`);
  if (values.notes !== undefined) {
    writeFileSync(values.notes, `${notes.notes}\n`);
  }
}

const output = process.env.GITHUB_OUTPUT;
if (output !== undefined && output !== "") {
  appendFileSync(output, `version=${version}\nprerelease=${String(prerelease)}\ntag=v${version}\n`);
}
console.log("PASS release");
