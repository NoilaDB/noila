// `pnpm check:int`: the integration tests against `noila-test` containers (docs/MASTER.md section 11.3, T2.2) and
// against the operating system's credential store (T2.4, ADR-0020). The tests themselves start and remove the
// containers (crates/test-support, ADR-0018); this file checks that Docker can run them, runs them, and checks that
// they left no container behind.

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
 * Runs the steps and prints a PASS or FAIL line for each, like `pnpm check`.
 *
 * @param {{ run: Run, log: (line: string) => void }} io
 * @returns {boolean} true when every step passed
 */
export function checkInt({ run, log }) {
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
