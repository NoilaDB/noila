// R1 name check (MASTER.md R1), part of `pnpm check`.
// Fails if one of the two restricted names appears in any tracked or new (not ignored) file other than
// README.md and docs/MASTER.md. Binary files are skipped. Commit messages are not checked.

import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { findRestrictedNames } from "./lib/restricted-names.mjs";

const ALLOWED_FILES = new Set(["README.md", "docs/MASTER.md"]);
const root = fileURLToPath(new URL("..", import.meta.url));

const git = spawnSync("git", ["ls-files", "-z", "--cached", "--others", "--exclude-standard"], {
  cwd: root,
  encoding: "utf8",
  maxBuffer: 64 * 1024 * 1024,
});
if (git.status !== 0) {
  console.error(`git ls-files failed: ${git.stderr}`);
  process.exit(1);
}

const files = [...new Set(git.stdout.split("\0").filter((file) => file !== ""))];
let scanned = 0;
const problems = [];
for (const file of files) {
  if (ALLOWED_FILES.has(file)) {
    continue;
  }
  let content;
  try {
    content = readFileSync(join(root, file));
  } catch (error) {
    // A tracked file deleted in the working tree has nothing left to check.
    if (/** @type {NodeJS.ErrnoException} */ (error).code === "ENOENT") {
      continue;
    }
    throw error;
  }
  if (content.includes(0)) {
    continue;
  }
  scanned++;
  for (const line of findRestrictedNames(content.toString("utf8"))) {
    problems.push(`${file}:${String(line)}`);
  }
}

console.log(`Scanned ${String(scanned)} text files for the names restricted by R1.`);
for (const problem of problems) {
  console.error(`FAIL ${problem}: a name restricted by MASTER.md R1 (allowed only in README.md)`);
}
process.exitCode = problems.length === 0 ? 0 : 1;
