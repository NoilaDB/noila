// `pnpm check`: the checks every commit must pass (docs/MASTER.md section 11.3).
// Every step runs, even after a failure, so one run shows all problems. The exit code is 1 if any step failed.

import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { pnpmCommand } from "./lib/pnpm.mjs";

const root = fileURLToPath(new URL("..", import.meta.url));

// The cargo-deny version that deny.toml is written for (ADR-0009).
const CARGO_DENY_VERSION = "0.22.3";

/**
 * @param {string} command
 * @param {string[]} args
 * @returns {boolean}
 */
function run(command, args) {
  const result = spawnSync(command, args, { cwd: root, stdio: "inherit" });
  if (result.error) {
    console.error(`Could not start ${command}: ${result.error.message}`);
  }
  return result.status === 0;
}

/**
 * @param {string[]} args
 * @returns {boolean}
 */
function runPnpm(args) {
  const pnpm = pnpmCommand(args);
  if (pnpm === null) {
    console.error("Cannot find pnpm: run this script through `pnpm check`.");
    return false;
  }
  return run(pnpm.command, pnpm.args);
}

function cargoDeny() {
  const version = spawnSync("cargo", ["deny", "--version"], { cwd: root, encoding: "utf8" });
  const found = version.status === 0 ? version.stdout.trim() : "not installed";
  if (found !== `cargo-deny ${CARGO_DENY_VERSION}`) {
    console.error(
      `Need cargo-deny ${CARGO_DENY_VERSION}, found: ${found}.\n` +
        `Install it with: cargo install cargo-deny --locked --version ${CARGO_DENY_VERSION}`,
    );
    return false;
  }
  return run("cargo", ["deny", "--locked", "check"]);
}

/** @type {{ name: string, run: () => boolean }[]} */
const steps = [
  { name: "rustfmt", run: () => run("cargo", ["fmt", "--all", "--check"]) },
  {
    name: "clippy",
    run: () =>
      run("cargo", ["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"]),
  },
  { name: "cargo test", run: () => run("cargo", ["test", "--workspace", "--locked"]) },
  { name: "cargo deny", run: cargoDeny },
  { name: "prettier", run: () => runPnpm(["exec", "prettier", "--check", "."]) },
  { name: "eslint", run: () => runPnpm(["exec", "eslint", "--max-warnings", "0", "."]) },
  {
    name: "typecheck",
    run: () => runPnpm(["--recursive", "--if-present", "run", "typecheck"]),
  },
  { name: "vitest", run: () => runPnpm(["exec", "vitest", "run"]) },
  { name: "js licenses", run: () => run(process.execPath, ["scripts/check-js-licenses.mjs"]) },
  { name: "r1 names", run: () => run(process.execPath, ["scripts/check-names.mjs"]) },
];

const results = [];
for (const step of steps) {
  console.log(`\n=== ${step.name} ===`);
  results.push({ name: step.name, ok: step.run() });
}

console.log("\n=== summary ===");
for (const result of results) {
  console.log(`${result.ok ? "PASS" : "FAIL"}  ${result.name}`);
}
process.exitCode = results.every((result) => result.ok) ? 0 : 1;
