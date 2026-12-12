import { describe, expect, it } from "vitest";
import { CARGO_TEST_ARGS, checkInt, harnessContainers } from "./check-int.mjs";

/**
 * A fake `run`: answers from a table keyed by the command line, and records every call.
 *
 * @param {Record<string, { status: number | null, stdout?: string } | { status: number | null, stdout?: string }[]>} answers
 */
function fakeRun(answers) {
  /** @type {string[]} */
  const calls = [];
  /** @type {Record<string, number>} */
  const seen = {};
  /** @type {import("./check-int.mjs").Run} */
  const run = (command, args) => {
    const line = [command, ...args].join(" ");
    calls.push(line);
    const answer = answers[line];
    if (answer === undefined) {
      throw new Error(`unexpected command: ${line}`);
    }
    const index = seen[line] ?? 0;
    seen[line] = index + 1;
    const result = Array.isArray(answer) ? answer[Math.min(index, answer.length - 1)] : answer;
    return { status: result.status, stdout: result.stdout ?? "" };
  };
  return { run, calls };
}

const VERSION = "docker version --format {{.Server.Os}}";
const LIST = "docker ps --all --filter label=noila-test=harness --format {{.Names}}";
const CARGO = ["cargo", ...CARGO_TEST_ARGS].join(" ");

function check(answers) {
  const fake = fakeRun(answers);
  /** @type {string[]} */
  const lines = [];
  const ok = checkInt({ run: fake.run, log: (line) => lines.push(line) });
  return { ok, calls: fake.calls, output: lines.join("\n") };
}

describe("checkInt", () => {
  it("runs the ignored tests of every int_* target and passes when nothing is left behind", () => {
    const result = check({
      [VERSION]: { status: 0, stdout: "linux\n" },
      [LIST]: { status: 0 },
      [CARGO]: { status: 0 },
    });
    expect(result.ok).toBe(true);
    expect(result.calls).toEqual([VERSION, LIST, CARGO, LIST]);
    expect(CARGO).toBe("cargo test --workspace --locked --test int_* -- --ignored");
    expect(result.output).toContain(
      "PASS  docker\nPASS  integration tests\nPASS  leftover containers",
    );
  });

  it("stops before the tests when Docker is not reachable", () => {
    const result = check({ [VERSION]: { status: 1 } });
    expect(result.ok).toBe(false);
    expect(result.calls).toEqual([VERSION]);
    expect(result.output).toContain("Docker is not reachable");
    expect(result.output).toContain("FAIL  docker");
  });

  it("stops before the tests when Docker runs Windows containers", () => {
    const result = check({ [VERSION]: { status: 0, stdout: "windows\n" } });
    expect(result.ok).toBe(false);
    expect(result.calls).toEqual([VERSION]);
    expect(result.output).toContain(
      "Docker runs the windows engine; the test images need the Linux engine.",
    );
  });

  it("fails when the tests fail", () => {
    const result = check({
      [VERSION]: { status: 0, stdout: "linux" },
      [LIST]: { status: 0 },
      [CARGO]: { status: 101 },
    });
    expect(result.ok).toBe(false);
    expect(result.output).toContain("FAIL  integration tests\nPASS  leftover containers");
  });

  it("fails and names the containers that the tests left behind, but not older ones", () => {
    const result = check({
      [VERSION]: { status: 0, stdout: "linux" },
      [LIST]: [
        { status: 0, stdout: "noila-test-mysql-8.0-old\n" },
        { status: 0, stdout: "noila-test-mysql-8.0-old\r\nnoila-test-mariadb-11.8-0a1b2c3d\n" },
      ],
      [CARGO]: { status: 0 },
    });
    expect(result.ok).toBe(false);
    expect(result.output).toContain(
      "Containers of an earlier run are still there: noila-test-mysql-8.0-old",
    );
    expect(result.output).toContain(
      "The tests left these containers behind: noila-test-mariadb-11.8-0a1b2c3d",
    );
    expect(result.output).toContain(
      "docker rm --force --volumes noila-test-mariadb-11.8-0a1b2c3d\n",
    );
    expect(result.output).toContain("FAIL  leftover containers");
  });

  it("fails when Docker cannot list the containers after the tests", () => {
    const result = check({
      [VERSION]: { status: 0, stdout: "linux" },
      [LIST]: [{ status: 0 }, { status: 1 }],
      [CARGO]: { status: 0 },
    });
    expect(result.ok).toBe(false);
    expect(result.output).toContain("FAIL  leftover containers");
  });
});

describe("harnessContainers", () => {
  it("lists only the harness's label and returns null when Docker fails", () => {
    expect(harnessContainers(fakeRun({ [LIST]: { status: 0, stdout: "a\n\nb\r\n" } }).run)).toEqual(
      ["a", "b"],
    );
    expect(harnessContainers(fakeRun({ [LIST]: { status: 1 } }).run)).toBeNull();
  });
});
