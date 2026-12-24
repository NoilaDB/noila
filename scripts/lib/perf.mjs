// `pnpm perf` (docs/MASTER.md section 11.5, T3.7): builds the app in release for WebDriver, runs the benchmark
// `perf_app` and the streaming test `int_execute` against it, and then builds the installer and prints its size. The
// installer comes last, so that target/release ends with the app itself and not with the build for WebDriver.
// `pnpm check:int` builds its own debug app again before its tests.

import { buildSmokeApp } from "./check-int.mjs";

/**
 * @typedef {import("./check-int.mjs").CheckIntIo & {
 *   list: (path: string) => string[],
 *   size: (path: string) => number,
 * }} PerfIo `list` names the files in a directory, none if it is not there; `size` is a file's bytes
 */

/** Where Tauri puts the Windows installer. */
export const INSTALLER_DIR = "target/release/bundle/nsis";

/**
 * The arguments that run one benchmark of the app and show its numbers.
 *
 * @param {string} target the name of the test target
 */
export function benchmarkArgs(target) {
  return ["test", "-p", "noila", "--locked", "--test", target, "--", "--ignored", "--nocapture"];
}

/**
 * Runs the steps and prints a PASS or FAIL line for each, like `pnpm check`. A step that fails ends the run.
 *
 * @param {PerfIo} io
 * @returns {boolean} true when every step ran
 */
export function perf(io) {
  const { run, log } = io;
  if (io.platform !== "win32") {
    log("pnpm perf measures the Windows build and runs only on Windows.");
    return false;
  }
  const steps = {
    "release app": () => buildSmokeApp(io, { release: true }),
    "budgets (perf_app)": () => run("cargo", benchmarkArgs("perf_app")).status === 0,
    "streaming (int_execute)": () => run("cargo", benchmarkArgs("int_execute")).status === 0,
    installer: () => {
      for (const name of io.list(INSTALLER_DIR)) {
        io.remove(`${INSTALLER_DIR}/${name}`);
      }
      const pnpm = io.pnpm(["tauri", "build", "--no-sign"]);
      if (run(pnpm.command, pnpm.args).status !== 0) {
        return false;
      }
      const installers = io.list(INSTALLER_DIR).filter((name) => name.endsWith(".exe"));
      for (const name of installers) {
        log(`${name}: ${(io.size(`${INSTALLER_DIR}/${name}`) / 1e6).toFixed(1)} MB`);
      }
      return installers.length === 1;
    },
  };
  /** @type {string[]} */
  const summary = [];
  let ok = true;
  for (const [name, step] of Object.entries(steps)) {
    if (!ok) {
      summary.push(`NOT RUN  ${name}`);
      continue;
    }
    log(`\n=== ${name} ===`);
    ok = step();
    summary.push(`${ok ? "PASS" : "FAIL"}  ${name}`);
  }
  log(["\n=== summary ===", ...summary].join("\n"));
  return ok;
}
