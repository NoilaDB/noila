// Applies the JS license policy (MASTER.md R2, ADR-0009) to the packages pnpm reports.
// Used by scripts/check-js-licenses.mjs; kept separate so that tests can import it.

import { isLicenseAllowed } from "./spdx.mjs";

/**
 * @typedef {{ name: string, versions: string[], license: string }} PnpmPackage
 * @typedef {{ package: string, license: string, reason: string, adr: string }} Exception
 * @typedef {{ allow: string[], devOnlyExceptions: Exception[] }} Policy
 */

/**
 * Checks packages against the policy and returns the problems found, one message each.
 * @param {PnpmPackage[]} allPackages every installed package
 * @param {PnpmPackage[]} productionPackages the packages reachable from `dependencies`
 * @param {Policy} policy
 * @returns {{ problems: string[], exceptionsUsed: string[] }}
 */
export function evaluatePolicy(allPackages, productionPackages, policy) {
  const production = new Set(
    productionPackages.flatMap((pkg) => pkg.versions.map((version) => `${pkg.name}@${version}`)),
  );
  const problems = [];
  const used = new Set();
  for (const pkg of allPackages) {
    let allowed;
    try {
      allowed = isLicenseAllowed(pkg.license, policy.allow);
    } catch (error) {
      problems.push(`${pkg.name}: cannot read license "${pkg.license}": ${String(error)}`);
      continue;
    }
    if (allowed) {
      continue;
    }
    const exception = policy.devOnlyExceptions.find(
      (candidate) => candidate.package === pkg.name && candidate.license === pkg.license,
    );
    if (exception === undefined) {
      problems.push(
        `${pkg.name}@${pkg.versions.join(", ")}: license "${pkg.license}" is not allowed (R2: stop and ask)`,
      );
      continue;
    }
    const inProduction = pkg.versions.filter((version) => production.has(`${pkg.name}@${version}`));
    if (inProduction.length > 0) {
      problems.push(
        `${pkg.name}@${inProduction.join(", ")}: license "${pkg.license}" has a development-only exception, but the package is a production dependency`,
      );
      continue;
    }
    used.add(exception);
  }
  for (const exception of policy.devOnlyExceptions) {
    if (!used.has(exception)) {
      problems.push(
        `unused exception for ${exception.package} (${exception.license}): remove it from scripts/js-license-policy.json`,
      );
    }
  }
  return {
    problems,
    exceptionsUsed: [...used].map((exception) => `${exception.package} (${exception.license})`),
  };
}
