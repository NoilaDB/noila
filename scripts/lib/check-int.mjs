// `pnpm check:int`: the integration tests against `noila-test` containers (docs/MASTER.md section 11.3, T2.2),
// against the operating system's credential store (T2.4, ADR-0020), and the app's WebDriver smoke test (T2.8,
// ADR-0025). The tests themselves start and remove the containers (crates/test-support, ADR-0018); this file checks
// that Docker can run them, builds the app for the smoke test, runs them, and checks that they left no container
// behind.

import {
  APP_CONFIG,
  edgeDriverVersion,
  SMOKE_BUILD_ARGS,
  SMOKE_CONFIG,
  smokeConfig,
  webdriverPaths,
  webView2Version,
} from "./webdriver.mjs";

/**
 * Every integration-test target named `int_*`, with its ignored tests: the tests that need Docker or the
 * operating system's credential store.
 * `pnpm check` compiles them and reports them as ignored.
 */
export const CARGO_TEST_ARGS = [
  "test",
  "--workspace",
  "--locked",
  "--test",
  "int_*",
  "--",
  "--ignored",
];

/** The label and value on every container of the test harness (crates/test-support/src/server.rs). */
export const HARNESS_LABEL = "noila-test=harness";

/**
 * @typedef {{ status: number | null, stdout: string }} RunResult
 * @typedef {(command: string, args: string[], options?: { capture?: boolean }) => RunResult} Run
 * @typedef {object} CheckIntIo
 * @property {Run} run runs a program from the repository root
 * @property {(line: string) => void} log
 * @property {string} platform a `process.platform` value
 * @property {(args: string[]) => { command: string, args: string[] }} pnpm the command line that runs pnpm
 * @property {(path: string) => boolean} exists
 * @property {(path: string) => void} remove removes a file, if it is there
 * @property {(from: string, to: string) => void} copy
 * @property {(path: string) => string} read reads a UTF-8 file
 * @property {(path: string, text: string) => void} write writes a UTF-8 file
 */

/**
 * The names of the harness's containers, running or not; null if Docker could not list them.
 *
 * @param {Run} run
 * @returns {string[] | null}
 */
export function harnessContainers(run) {
  const args = ["ps", "--all", "--filter", `label=${HARNESS_LABEL}`, "--format", "{{.Names}}"];
  const result = run("docker", args, { capture: true });
  if (result.status !== 0) {
    return null;
  }
  return result.stdout
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line !== "");
}

/**
 * Builds the app for the smoke test into target/webdriver, after checking that `pnpm webdriver:setup` installed
 * the drivers and, on Windows, that Microsoft Edge WebDriver still has the WebView2 Runtime's version: the runtime
 * updates itself. An old copy of the app is removed first, so that a failed build leaves none to test.
 *
 * @param {CheckIntIo} io
 * @param {{ release?: boolean }} options `release` for the optimized build that `pnpm perf` measures
 * @returns {boolean}
 */
export function buildSmokeApp(io, { release = false } = {}) {
  const { run, log } = io;
  const paths = webdriverPaths(io.platform);
  const missing = [paths.tauriDriver, paths.edgeDriver].filter(
    (path) => path !== null && !io.exists(path),
  );
  if (missing.length > 0) {
    log(`Missing: ${missing.join(", ")}. Run pnpm webdriver:setup, then pnpm check:int again.`);
    return false;
  }
  if (paths.edgeDriver !== null) {
    const runtime = webView2Version(run);
    const driver = edgeDriverVersion(run, paths.edgeDriver);
    if (runtime === null || driver !== runtime) {
      log(
        `Microsoft Edge WebDriver is ${driver ?? "unknown"}, the WebView2 Runtime ${runtime ?? "not installed"}. ` +
          "Run pnpm webdriver:setup again, then pnpm check:int.",
      );
      return false;
    }
    log(`Microsoft Edge WebDriver and the WebView2 Runtime are both ${runtime}.`);
  }
  io.remove(paths.app);
  io.write(
    SMOKE_CONFIG,
    `${JSON.stringify(smokeConfig(JSON.parse(io.read(APP_CONFIG))), null, 2)}\n`,
  );
  const pnpm = io.pnpm(
    release ? SMOKE_BUILD_ARGS.filter((arg) => arg !== "--debug") : SMOKE_BUILD_ARGS,
  );
  if (run(pnpm.command, pnpm.args).status !== 0) {
    return false;
  }
  io.copy(release ? paths.builtRelease : paths.builtApp, paths.app);
  log(`Built ${paths.app}.`);
  return true;
}

/**
 * Runs the steps and prints a PASS or FAIL line for each, like `pnpm check`.
 *
 * @param {CheckIntIo} io
 * @returns {boolean} true when every step passed
 */
export function checkInt(io) {
  const { run, log } = io;
  /** @type {{ name: string, ok: boolean }[]} */
  const results = [];
  const summary = () => {
    log("\n=== summary ===");
    for (const result of results) {
      log(`${result.ok ? "PASS" : "FAIL"}  ${result.name}`);
    }
    return results.every((result) => result.ok);
  };

  log("=== docker ===");
  const version = run("docker", ["version", "--format", "{{.Server.Os}}"], { capture: true });
  const engine = version.status === 0 ? version.stdout.trim() : "";
  if (engine !== "linux") {
    log(
      version.status === 0
        ? `Docker runs the ${engine || "unknown"} engine; the test images need the Linux engine.`
        : "Docker is not reachable: start Docker Desktop or the Docker daemon, then run pnpm check:int again.",
    );
    results.push({ name: "docker", ok: false });
    return summary();
  }
  log("The Docker daemon runs the Linux engine.");
  results.push({ name: "docker", ok: true });

  const before = harnessContainers(run) ?? [];
  if (before.length > 0) {
    log(`Containers of an earlier run are still there: ${before.join(", ")}`);
  }

  // A failed build fails the run, but the other integration tests still run.
  log("\n=== smoke app ===");
  results.push({ name: "smoke app", ok: buildSmokeApp(io) });

  log("\n=== integration tests ===");
  results.push({ name: "integration tests", ok: run("cargo", CARGO_TEST_ARGS).status === 0 });

  log("\n=== leftover containers ===");
  const after = harnessContainers(run);
  if (after === null) {
    log("Docker could not list the containers.");
    results.push({ name: "leftover containers", ok: false });
    return summary();
  }
  const left = after.filter((name) => !before.includes(name));
  if (left.length > 0) {
    log(`The tests left these containers behind: ${left.join(", ")}`);
    log(`Remove them with: docker rm --force --volumes ${left.join(" ")}`);
  } else {
    log("None.");
  }
  results.push({ name: "leftover containers", ok: left.length === 0 });
  return summary();
}
