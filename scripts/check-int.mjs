// `pnpm check:int`: the integration tests against `noila-test` containers (docs/MASTER.md section 11.3) and the
// operating system's credential store (ADR-0020).
// Needs Docker with the Linux engine; the steps are in lib/check-int.mjs (ADR-0018).
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { checkInt } from "./lib/check-int.mjs";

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

process.exitCode = checkInt({ run, log: (line) => console.log(line) }) ? 0 : 1;
