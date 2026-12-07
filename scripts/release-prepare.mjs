// Prepares a release (MASTER.md §10.3, ADR-0016). Usage: pnpm release:prepare <version> [--date YYYY-MM-DD]
// - Refuses unless the working tree is clean, all files state one version, and <version> is newer.
// - Sets <version> in Cargo.toml [workspace.package], Cargo.lock (the workspace packages), tauri.conf.json and
//   both package.json files.
// - Moves the [Unreleased] section of CHANGELOG.md under "## [<version>] - <date>" (today in UTC by default), adds
//   the open entries of KNOWN_ISSUES.md as "### Known issues", and updates the link references.
// - Checks the result as the release workflow will (one version everywhere, a non-empty section) and that
//   Cargo.lock needs no other change. It does not commit: the agent reviews the diff and commits it as
//   `chore(release): v<version>`.

import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import {
  checkVersions,
  lockedWorkspacePackages,
  releaseNotes,
  workspaceVersion,
} from "./lib/release-info.mjs";
import {
  checkNextVersion,
  knownIssuesSection,
  openKnownIssues,
  releaseChangelog,
  setJsonVersion,
  setLockedVersions,
  setWorkspaceVersion,
} from "./lib/release-prepare.mjs";

const root = fileURLToPath(new URL("..", import.meta.url));

const JSON_FILES = [
  "apps/desktop/src-tauri/tauri.conf.json",
  "package.json",
  "apps/desktop/package.json",
];

/**
 * @param {string} path relative to the repository root
 * @returns {string}
 */
function read(path) {
  return readFileSync(join(root, path), "utf8");
}

/**
 * @param {string} message
 * @returns {never}
 */
function fail(message) {
  console.error(`FAIL release:prepare: ${message}`);
  process.exit(1);
}

/**
 * @param {string} command
 * @param {readonly string[]} args
 * @returns {string}
 */
function run(command, args) {
  return execFileSync(command, args, {
    cwd: root,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  });
}

/**
 * The versions that the release workflow checks (scripts/release-info.mjs), from the given file contents.
 * @param {Record<string, string>} files
 * @returns {Record<string, string | null | undefined>}
 */
function versionsOf(files) {
  /** @type {Record<string, string | null | undefined>} */
  const versions = { "Cargo.toml [workspace.package]": workspaceVersion(files["Cargo.toml"]) };
  for (const file of JSON_FILES) {
    const value = /** @type {{ version?: unknown }} */ (JSON.parse(files[file])).version;
    versions[file] = typeof value === "string" ? value : undefined;
  }
  for (const pkg of lockedWorkspacePackages(files["Cargo.lock"])) {
    versions[`Cargo.lock ${pkg.name}`] = pkg.version;
  }
  return versions;
}

const { values, positionals } = parseArgs({
  options: { date: { type: "string" } },
  allowPositionals: true,
  strict: true,
});
if (positionals.length !== 1) {
  fail("expected one argument, the new version, for example: pnpm release:prepare 0.1.0");
}
const [version] = positionals;
const date = values.date ?? new Date().toISOString().slice(0, 10);

const status = run("git", ["status", "--porcelain"]);
if (status.trim() !== "") {
  fail(`the working tree has changes; commit or stash them first:\n${status}`);
}

/** @type {Record<string, string>} */
const files = {};
for (const file of ["Cargo.toml", "Cargo.lock", ...JSON_FILES, "CHANGELOG.md", "KNOWN_ISSUES.md"]) {
  files[file] = read(file);
}

const current = checkVersions(versionsOf(files));
if (!current.ok) {
  fail(current.reason);
}
const next = checkNextVersion(current.version, version);
if (!next.ok) {
  fail(next.reason);
}

/** @type {Record<string, string>} */
const updated = {};
try {
  updated["Cargo.toml"] = setWorkspaceVersion(files["Cargo.toml"], version);
  const workspacePackages = lockedWorkspacePackages(files["Cargo.lock"]).map((pkg) => pkg.name);
  updated["Cargo.lock"] = setLockedVersions(files["Cargo.lock"], workspacePackages, version);
  for (const file of JSON_FILES) {
    updated[file] = setJsonVersion(files[file], version, file);
  }
  const issues = openKnownIssues(files["KNOWN_ISSUES.md"]);
  updated["CHANGELOG.md"] = releaseChangelog(files["CHANGELOG.md"], {
    version,
    date,
    knownIssues: knownIssuesSection(issues),
  });
  console.log(`Known issues: ${issues.length} open entries copied from KNOWN_ISSUES.md.`);
} catch (error) {
  fail(error instanceof Error ? error.message : String(error));
}

// The same checks as the release workflow's first job, on the new contents.
const after = checkVersions(versionsOf({ ...files, ...updated }));
if (!after.ok || after.version !== version) {
  fail(after.ok ? `the files state ${after.version}, not ${version}` : after.reason);
}
const notes = releaseNotes(updated["CHANGELOG.md"], version);
if (!notes.ok) {
  fail(notes.reason);
}

for (const [file, content] of Object.entries(updated)) {
  writeFileSync(join(root, file), content);
  console.log(`Updated ${file}`);
}

// Cargo.lock must need no other change; `--locked` fails if Cargo would rewrite it. The output (over 1 MB of
// JSON) is not needed, only the exit status.
try {
  execFileSync("cargo", ["metadata", "--locked", "--offline", "--format-version", "1"], {
    cwd: root,
    encoding: "utf8",
    stdio: ["ignore", "ignore", "pipe"],
  });
} catch (error) {
  const stderr = /** @type {{ stderr?: unknown }} */ (error).stderr;
  fail(`cargo metadata --locked failed after the version change:\n${String(stderr ?? error)}`);
}

console.log(`Release notes for ${version}: ${notes.notes.split("\n").length} lines.`);
console.log(
  [
    `PASS release:prepare ${version} (${date})`,
    "Next: review the diff (git diff), run pnpm check, commit it as",
    `"chore(release): v${version}", open a pull request and merge it. The maintainer then tags`,
    `the merge commit v${version} and pushes the tag (docs/manual-tests/v0.1.md for v0.1).`,
  ].join("\n"),
);
