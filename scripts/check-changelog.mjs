// The changelog gate for a pull request (MASTER.md §10.2, ADR-0013), run by .github/workflows/changelog.yml.
// Inputs from the environment: BASE_SHA and HEAD_SHA, the pull request's base and head commits, and PR_LABELS, a
// JSON array of its label names. Locally: `node scripts/check-changelog.mjs <base> <head>`, without labels.

import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { evaluateChangelog } from "./lib/changelog-gate.mjs";

const root = fileURLToPath(new URL("..", import.meta.url));

/**
 * @param {string[]} args
 * @returns {import("node:child_process").SpawnSyncReturns<string>}
 */
function git(args) {
  return spawnSync("git", args, { cwd: root, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
}

/**
 * @param {string[]} args
 * @returns {string}
 */
function gitOutput(args) {
  const result = git(args);
  if (result.status !== 0) {
    console.error(`FAIL git ${args.join(" ")}: ${result.stderr.trim()}`);
    process.exit(1);
  }
  return result.stdout;
}

/**
 * CHANGELOG.md at `commit`, or null if the file does not exist there.
 * @param {string} commit
 * @returns {string | null}
 */
function changelogAt(commit) {
  if (git(["cat-file", "-e", `${commit}:CHANGELOG.md`]).status !== 0) {
    return null;
  }
  return gitOutput(["show", `${commit}:CHANGELOG.md`]);
}

/**
 * @param {string | undefined} json
 * @returns {string[]}
 */
function parseLabels(json) {
  if (json === undefined || json.trim() === "") {
    return [];
  }
  const labels = /** @type {unknown} */ (JSON.parse(json));
  if (!Array.isArray(labels) || !labels.every((label) => typeof label === "string")) {
    console.error("FAIL PR_LABELS must be a JSON array of label names.");
    process.exit(1);
  }
  return labels;
}

const [baseArg, headArg] = process.argv.slice(2);
const base = baseArg ?? process.env.BASE_SHA;
const head = headArg ?? process.env.HEAD_SHA;
if (!base || !head) {
  console.error(
    "FAIL Usage: node scripts/check-changelog.mjs <base> <head>, or set BASE_SHA and HEAD_SHA.",
  );
  process.exit(1);
}

const headCommit = gitOutput(["rev-parse", "--verify", `${head}^{commit}`]).trim();
gitOutput(["rev-parse", "--verify", `${base}^{commit}`]);
// Compare with the commit the pull request branched off, so that entries added to main meanwhile do not count.
const mergeBase = gitOutput(["merge-base", base, headCommit]).trim();
const commitMessages = gitOutput(["log", "--format=%B%x00", `${mergeBase}..${headCommit}`])
  .split("\0")
  .map((message) => message.trim())
  .filter((message) => message !== "");

const result = evaluateChangelog({
  baseChangelog: changelogAt(mergeBase),
  headChangelog: changelogAt(headCommit),
  commitMessages,
  labels: parseLabels(process.env.PR_LABELS),
});

console.log(
  `Checked ${String(commitMessages.length)} commits from ${mergeBase.slice(0, 7)} to ${headCommit.slice(0, 7)}.`,
);
if (result.ok) {
  console.log(`PASS changelog: ${result.reason}.`);
} else {
  console.error(`FAIL changelog: ${result.reason}.`);
}
process.exitCode = result.ok ? 0 : 1;
