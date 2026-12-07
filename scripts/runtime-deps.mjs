// The runtime-dependency gate (MASTER.md §9.1, ADR-0014), run by .github/workflows/release.yml after each build.
// Usage: node scripts/runtime-deps.mjs [--target <rust target triple>] [--binary <path>]
// Lists the dynamic libraries that the release binary asks for directly (`dumpbin /dependents` on Windows,
// `readelf --dynamic` on Linux, `otool -L` on macOS) and fails on any library that docs/runtime-deps.md does not
// allow. The binary defaults to target/[<target>/]release/noila[.exe]. In GitHub Actions the report is also
// written to the job summary.

import { spawnSync } from "node:child_process";
import { appendFileSync, existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import {
  SECTION_TITLES,
  checkDependencies,
  parseAllowlist,
  parseDumpbin,
  parseOtool,
  parseReadelf,
} from "./lib/runtime-deps.mjs";

const root = fileURLToPath(new URL("..", import.meta.url));

/**
 * @param {string} message
 * @returns {never}
 */
function fail(message) {
  console.error(`FAIL runtime-deps: ${message}`);
  process.exit(1);
}

/**
 * @param {string} command
 * @param {string[]} args
 * @returns {string}
 */
function run(command, args) {
  const result = spawnSync(command, args, { encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
  if (result.error) {
    fail(`${command} could not be started: ${result.error.message}`);
  }
  if (result.status !== 0) {
    fail(
      `${command} ${args.join(" ")} exited with ${String(result.status)}: ${result.stderr.trim()}`,
    );
  }
  return result.stdout;
}

/**
 * dumpbin.exe from the newest Visual Studio installation with the C++ tools, found with vswhere (the same lookup
 * that Rust's MSVC linker detection uses). DUMPBIN overrides it.
 * @returns {string}
 */
function findDumpbin() {
  const override = process.env.DUMPBIN;
  if (override !== undefined && override !== "") {
    return override;
  }
  const programFiles = process.env["ProgramFiles(x86)"] ?? "C:\\Program Files (x86)";
  const vswhere = join(programFiles, "Microsoft Visual Studio", "Installer", "vswhere.exe");
  if (!existsSync(vswhere)) {
    fail(`vswhere.exe not found at ${vswhere}; set DUMPBIN to the path of dumpbin.exe`);
  }
  const found = run(vswhere, [
    "-latest",
    "-products",
    "*",
    "-requires",
    "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
    "-find",
    "VC\\Tools\\MSVC\\**\\bin\\Hostx64\\x64\\dumpbin.exe",
  ])
    .split(/\r?\n/)
    .filter((line) => line.trim() !== "");
  if (found.length === 0) {
    fail("vswhere found no dumpbin.exe; install the C++ build tools or set DUMPBIN");
  }
  return found[0].trim();
}

const { values } = parseArgs({
  options: { target: { type: "string" }, binary: { type: "string" } },
  strict: true,
});

/** @type {import("./lib/runtime-deps.mjs").Platform} */
const platform =
  process.platform === "win32"
    ? "windows"
    : process.platform === "linux"
      ? "linux"
      : process.platform === "darwin"
        ? "macos"
        : fail(`unsupported platform ${process.platform}`);

const binary =
  values.binary ??
  join(
    root,
    "target",
    ...(values.target ? [values.target] : []),
    "release",
    platform === "windows" ? "noila.exe" : "noila",
  );
if (!existsSync(binary)) {
  fail(`binary not found: ${binary}`);
}

/** @type {{ command: string, output: string, dependencies: string[] }} */
let report;
if (platform === "windows") {
  const command = "dumpbin /dependents";
  const output = run(findDumpbin(), ["/nologo", "/dependents", binary]);
  report = { command, output, dependencies: parseDumpbin(output) };
} else if (platform === "linux") {
  const command = "readelf --dynamic";
  const output = run("readelf", ["--dynamic", "--wide", binary]);
  report = { command, output, dependencies: parseReadelf(output) };
} else {
  const command = "otool -L";
  const output = run("otool", ["-L", binary]);
  report = { command, output, dependencies: parseOtool(output) };
}

const allowlist = parseAllowlist(readFileSync(join(root, "docs", "runtime-deps.md"), "utf8"))[
  platform
];
const result = checkDependencies(platform, report.dependencies, allowlist);

console.log(`${report.command} ${binary}`);
console.log(report.output.trimEnd());
console.log("");
console.log(
  `${result.dependencies.length} direct dependencies, ${allowlist.length} allowed for ${SECTION_TITLES[platform]}.`,
);
for (const name of result.dependencies) {
  console.log(`  ${result.unexpected.includes(name) ? "NOT ALLOWED" : "allowed    "}  ${name}`);
}
if (result.unused.length > 0) {
  console.log(`Allowed but not used by this binary: ${result.unused.join(", ")}`);
}

const summary = process.env.GITHUB_STEP_SUMMARY;
if (summary !== undefined && summary !== "") {
  const rows = result.dependencies.map(
    (name) =>
      `| \`${name}\` | ${result.unexpected.includes(name) ? "**not allowed**" : "allowed"} |`,
  );
  appendFileSync(
    summary,
    [
      `### Runtime dependencies (${SECTION_TITLES[platform]}): ${result.ok ? "PASS" : "FAIL"}`,
      "",
      `\`${report.command}\` on \`${binary.replace(root, "")}\`: ${result.dependencies.length} direct dependencies.`,
      "",
      "| Library | Gate |",
      "|---|---|",
      ...rows,
      "",
      result.unused.length > 0
        ? `Allowed but not used: ${result.unused.map((name) => `\`${name}\``).join(", ")}`
        : "",
      "",
    ].join("\n"),
  );
}

if (result.dependencies.length === 0) {
  fail(`${report.command} reported no dependencies; the output format may have changed`);
}
if (!result.ok) {
  fail(
    `not in docs/runtime-deps.md (${SECTION_TITLES[platform]}): ${result.unexpected.join(", ")}`,
  );
}
console.log("PASS runtime-deps");
