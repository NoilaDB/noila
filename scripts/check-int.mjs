// `pnpm check:int`: the integration tests against `noila-test` containers (docs/MASTER.md section 11.3), the
// operating system's credential store (ADR-0020) and the app's WebDriver smoke test (ADR-0025).
// Needs Docker with the Linux engine and the tools of `pnpm webdriver:setup`; the steps are in lib/check-int.mjs
// (ADR-0018).
import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { checkInt } from "./lib/check-int.mjs";
import { pnpmCommand } from "./lib/pnpm.mjs";

const root = fileURLToPath(new URL("..", import.meta.url));

/** @type {import("./lib/check-int.mjs").Run} */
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

process.exitCode = checkInt({
  run,
  log: (line) => console.log(line),
  platform: process.platform,
  pnpm: (args) => pnpmCommand(args) ?? { command: "pnpm", args },
  exists: (path) => existsSync(at(path)),
  remove: (path) => rmSync(at(path), { force: true }),
  copy: (from, to) => copyFileSync(at(from), at(to)),
  read: (path) => readFileSync(at(path), "utf8"),
  write: (path, text) => writeFileSync(at(path), text),
})
  ? 0
  : 1;
