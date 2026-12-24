// What the scripts use of the computer, from the repository's root: programs, files and the terminal. The scripts'
// logic takes it as an argument, so that tests can give it another one.
import { spawnSync } from "node:child_process";
import {
  copyFileSync,
  existsSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { pnpmCommand } from "./pnpm.mjs";

const root = fileURLToPath(new URL("../..", import.meta.url));

/** @type {import("./check-int.mjs").Run} */
function run(command, args, options = {}) {
  const result = spawnSync(command, args, {
    cwd: root,
    encoding: "utf8",
    stdio: options.capture ? ["ignore", "pipe", "inherit"] : "inherit",
  });
  if (result.error) {
    console.error(`Could not start ${command}: ${result.error.message}`);
  }
  return { status: result.status, stdout: result.stdout ?? "" };
}

const at = (/** @type {string} */ path) => join(root, path);

/** @type {import("./perf.mjs").PerfIo} */
export const repoIo = {
  run,
  log: (line) => console.log(line),
  platform: process.platform,
  pnpm: (args) => pnpmCommand(args) ?? { command: "pnpm", args },
  exists: (path) => existsSync(at(path)),
  remove: (path) => rmSync(at(path), { force: true }),
  copy: (from, to) => copyFileSync(at(from), at(to)),
  read: (path) => readFileSync(at(path), "utf8"),
  write: (path, text) => writeFileSync(at(path), text),
  list: (path) => (existsSync(at(path)) ? readdirSync(at(path)) : []),
  size: (path) => statSync(at(path)).size,
};
