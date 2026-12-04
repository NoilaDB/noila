// `pnpm check`: the checks every commit must pass (docs/MASTER.md section 11.3).
// T1.1 runs what exists so far. T1.2 adds ESLint, Prettier, Vitest, `cargo deny` and the JS license check.
// Every step runs, even after a failure, so one run shows all problems. The exit code is 1 if any step failed.

import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));

// pnpm sets npm_execpath to its own entry point. Calling it through Node avoids a shell, which Windows
// otherwise needs for pnpm's .cmd wrapper.
function pnpm(args) {
  const execPath = process.env.npm_execpath;
  if (!execPath) {
    return null;
  }
  return /\.[cm]?js$/.test(execPath)
    ? { command: process.execPath, args: [execPath, ...args] }
    : { command: execPath, args };
}

const steps = [
  { name: "rustfmt", command: "cargo", args: ["fmt", "--all", "--check"] },
  {
    name: "clippy",
    command: "cargo",
    args: ["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"],
  },
  { name: "cargo test", command: "cargo", args: ["test", "--workspace", "--locked"] },
  { name: "typecheck", ...pnpm(["--recursive", "--if-present", "run", "typecheck"]) },
];

const results = [];
for (const step of steps) {
  console.log(`\n=== ${step.name} ===`);
  if (!step.command) {
    console.error("Cannot find pnpm: run this script through `pnpm check`.");
    results.push({ name: step.name, ok: false });
    continue;
  }
  const run = spawnSync(step.command, step.args, { cwd: root, stdio: "inherit" });
  if (run.error) {
    console.error(`Could not start ${step.command}: ${run.error.message}`);
  }
  results.push({ name: step.name, ok: run.status === 0 });
}

console.log("\n=== summary ===");
for (const result of results) {
  console.log(`${result.ok ? "PASS" : "FAIL"}  ${result.name}`);
}
process.exitCode = results.every((result) => result.ok) ? 0 : 1;
