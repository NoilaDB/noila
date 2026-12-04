// JS license check (MASTER.md R2, ADR-0009), part of `pnpm check`.
// Every installed npm package of every workspace project must have a license expression that the allow list
// satisfies. A development dependency may instead match an exception in scripts/js-license-policy.json.
// Production dependencies never use exceptions. An exception that matches no package also fails the check.
// pnpm reports only the packages installed on this machine, so platform-specific optional packages
// for other operating systems are checked on those systems (CI, T1.7).

import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { evaluatePolicy } from "./lib/license-policy.mjs";
import { pnpmCommand } from "./lib/pnpm.mjs";

/**
 * @param {string[]} extraArgs
 * @returns {import("./lib/license-policy.mjs").PnpmPackage[]}
 */
function listPackages(extraArgs) {
  const pnpm = pnpmCommand(["--recursive", "licenses", "list", "--json", ...extraArgs]);
  if (pnpm === null) {
    throw new Error("Cannot find pnpm: run this script through `pnpm check`.");
  }
  const run = spawnSync(pnpm.command, pnpm.args, { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
  if (run.status !== 0) {
    throw new Error(`pnpm licenses failed with exit code ${String(run.status)}:\n${run.stderr}`);
  }
  /** @type {Record<string, import("./lib/license-policy.mjs").PnpmPackage[]>} */
  const groups = JSON.parse(run.stdout);
  return Object.values(groups).flat();
}

function main() {
  /** @type {import("./lib/license-policy.mjs").Policy} */
  const policy = JSON.parse(
    readFileSync(new URL("js-license-policy.json", import.meta.url), "utf8"),
  );
  const allPackages = listPackages([]);
  const productionPackages = listPackages(["--prod"]);
  const { problems, exceptionsUsed } = evaluatePolicy(allPackages, productionPackages, policy);
  console.log(
    `Checked ${String(allPackages.length)} npm packages (${String(productionPackages.length)} in production).`,
  );
  if (exceptionsUsed.length > 0) {
    console.log(`Development-only exceptions used: ${exceptionsUsed.join(", ")}.`);
  }
  for (const problem of problems) {
    console.error(`FAIL ${problem}`);
  }
  process.exitCode = problems.length === 0 ? 0 : 1;
}

try {
  main();
} catch (error) {
  console.error(`FAIL ${error instanceof Error ? error.message : String(error)}`);
  process.exitCode = 1;
}
