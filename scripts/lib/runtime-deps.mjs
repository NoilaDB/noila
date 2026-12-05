// The runtime-dependency gate (MASTER.md §9.1, ADR-0014): the dynamic libraries that the built binary asks for
// must all be listed in docs/runtime-deps.md. Pure functions; scripts/runtime-deps.mjs runs the platform tools.

/** @typedef {"windows" | "linux" | "macos"} Platform */

/** @type {Record<Platform, string>} */
export const SECTION_TITLES = { windows: "Windows", linux: "Linux", macos: "macOS" };

/**
 * DLL names from `dumpbin /dependents`: the lines of its "dependencies" and "delay load dependencies" lists.
 * @param {string} output
 * @returns {string[]}
 */
export function parseDumpbin(output) {
  const names = [];
  let inList = false;
  for (const raw of output.replace(/\r\n/g, "\n").split("\n")) {
    const line = raw.trim();
    if (/^Image has the following (?:delay load )?dependencies:$/.test(line)) {
      inList = true;
      continue;
    }
    if (/^Summary$/.test(line)) {
      inList = false;
      continue;
    }
    if (inList && line !== "") {
      names.push(line);
    }
  }
  return names;
}

/**
 * Library names from the `(NEEDED)` entries of `readelf --dynamic`.
 * @param {string} output
 * @returns {string[]}
 */
export function parseReadelf(output) {
  return [...output.matchAll(/\(NEEDED\)\s+Shared library: \[([^\]]+)\]/g)].map(
    (match) => match[1],
  );
}

/**
 * Library paths from `otool -L`; for a universal binary, the union over its architectures.
 * @param {string} output
 * @returns {string[]}
 */
export function parseOtool(output) {
  return [...output.matchAll(/^\s+(\S.*?) \(compatibility version [^)]*\)\s*$/gm)].map(
    (match) => match[1],
  );
}

/**
 * The allowed libraries per platform: the first cell of each table row whose first cell is code (`` `name` ``), in
 * the `## Windows`, `## Linux` and `## macOS` sections of docs/runtime-deps.md.
 * @param {string} markdown
 * @returns {Record<Platform, string[]>}
 */
export function parseAllowlist(markdown) {
  /** @type {Record<Platform, string[]>} */
  const allowed = { windows: [], linux: [], macos: [] };
  /** @type {Platform | null} */
  let section = null;
  for (const line of markdown.replace(/\r\n/g, "\n").split("\n")) {
    const heading = /^## (.+?)\s*$/.exec(line);
    if (heading) {
      const entry = Object.entries(SECTION_TITLES).find(([, title]) => title === heading[1]);
      section = entry ? /** @type {Platform} */ (entry[0]) : null;
      continue;
    }
    const row = /^\|\s*`([^`]+)`\s*\|/.exec(line);
    if (section !== null && row) {
      allowed[section].push(row[1]);
    }
  }
  return allowed;
}

/**
 * Windows compares DLL names without regard to case; Linux and macOS compare exactly.
 * @param {Platform} platform
 * @param {string} name
 * @returns {string}
 */
function key(platform, name) {
  return platform === "windows" ? name.toLowerCase() : name;
}

/**
 * Compares the binary's dependencies with the allowlist.
 * @param {Platform} platform
 * @param {readonly string[]} dependencies as reported by the tool, possibly repeated
 * @param {readonly string[]} allowlist
 * @returns {{ ok: boolean, dependencies: string[], unexpected: string[], unused: string[] }}
 *   `dependencies` without repeats, in the tool's order; `unused`: allowed but not asked for (informational)
 */
export function checkDependencies(platform, dependencies, allowlist) {
  const seen = new Map();
  for (const name of dependencies) {
    if (!seen.has(key(platform, name))) {
      seen.set(key(platform, name), name);
    }
  }
  const allowed = new Set(allowlist.map((name) => key(platform, name)));
  const unique = [...seen.values()];
  const unexpected = unique.filter((name) => !allowed.has(key(platform, name)));
  const unused = allowlist.filter((name) => !seen.has(key(platform, name)));
  return {
    ok: unique.length > 0 && unexpected.length === 0,
    dependencies: unique,
    unexpected,
    unused,
  };
}
