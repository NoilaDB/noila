import { describe, expect, it } from "vitest";
import { buildSmokeApp, CARGO_TEST_ARGS, checkInt, harnessContainers } from "./check-int.mjs";
import {
  SMOKE_BROWSER_ARGS,
  SMOKE_BUILD_ARGS,
  SMOKE_CAPABILITY,
  WEBVIEW2_KEYS,
} from "./webdriver.mjs";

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
const BUILD = ["pnpm", ...SMOKE_BUILD_ARGS].join(" ");
const WEBVIEW2 = `reg query ${WEBVIEW2_KEYS[0] ?? ""} /v pv`;
const EDGE_DRIVER = "target/webdriver/msedgedriver.exe --version";
const WRITE_CONFIG = `write target/webdriver/tauri.webdriver.conf.json ${JSON.stringify({
  identifier: "dev.noiladb.noila.webdriver",
  app: {
    appDirectoriesOverride: "./noila-data",
    windows: [{ label: "main", additionalBrowserArgs: SMOKE_BROWSER_ARGS }],
    security: { capabilities: ["main", SMOKE_CAPABILITY] },
  },
})}`;

/**
 * The rest of check:int's io, with every file there unless `missing` names it.
 *
 * @param {string} platform
 * @param {string[]} missing
 */
function files(platform, missing = []) {
  /** @type {string[]} */
  const changes = [];
  return {
    changes,
    io: {
      platform,
      pnpm: (/** @type {string[]} */ args) => ({ command: "pnpm", args }),
      exists: (/** @type {string} */ path) => !missing.includes(path),
      remove: (/** @type {string} */ path) => changes.push(`remove ${path}`),
      copy: (/** @type {string} */ from, /** @type {string} */ to) =>
        changes.push(`copy ${from} ${to}`),
      read: () =>
        JSON.stringify({ identifier: "dev.noiladb.noila", app: { windows: [{ label: "main" }] } }),
      write: (/** @type {string} */ path, /** @type {string} */ text) =>
        changes.push(`write ${path} ${JSON.stringify(JSON.parse(text))}`),
    },
  };
}

function check(answers, platform = "linux", missing = []) {
  const fake = fakeRun(answers);
  const fs = files(platform, missing);
  /** @type {string[]} */
  const lines = [];
  const ok = checkInt({ run: fake.run, log: (line) => lines.push(line), ...fs.io });
  return { ok, calls: fake.calls, output: lines.join("\n"), changes: fs.changes };
}

describe("checkInt", () => {
  it("runs the ignored tests of every int_* target and passes when nothing is left behind", () => {
    const result = check({
      [VERSION]: { status: 0, stdout: "linux\n" },
      [LIST]: { status: 0 },
      [BUILD]: { status: 0 },
      [CARGO]: { status: 0 },
    });
    expect(result.ok).toBe(true);
    expect(result.calls).toEqual([VERSION, LIST, BUILD, CARGO, LIST]);
    expect(CARGO).toBe("cargo test --workspace --locked --test int_* -- --ignored");
    expect(BUILD).toBe(
      "pnpm tauri build --debug --no-bundle --config ../../target/webdriver/tauri.webdriver.conf.json",
    );
    expect(result.changes).toEqual([
      "remove target/webdriver/noila",
      WRITE_CONFIG,
      "copy target/debug/noila target/webdriver/noila",
    ]);
    expect(result.output).toContain(
      "PASS  docker\nPASS  smoke app\nPASS  integration tests\nPASS  leftover containers",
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
      [BUILD]: { status: 0 },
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
      [BUILD]: { status: 0 },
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
      [BUILD]: { status: 0 },
      [CARGO]: { status: 0 },
    });
    expect(result.ok).toBe(false);
    expect(result.output).toContain("FAIL  leftover containers");
  });
});

describe("buildSmokeApp", () => {
  function build(answers, platform, missing = []) {
    const fake = fakeRun(answers);
    const fs = files(platform, missing);
    /** @type {string[]} */
    const lines = [];
    const ok = buildSmokeApp({ run: fake.run, log: (line) => lines.push(line), ...fs.io });
    return { ok, calls: fake.calls, output: lines.join("\n"), changes: fs.changes };
  }

  it("still runs the other tests when the drivers are missing, and fails", () => {
    const result = check(
      { [VERSION]: { status: 0, stdout: "linux" }, [LIST]: { status: 0 }, [CARGO]: { status: 0 } },
      "linux",
      ["target/webdriver/bin/tauri-driver"],
    );
    expect(result.ok).toBe(false);
    expect(result.calls).toEqual([VERSION, LIST, CARGO, LIST]);
    expect(result.output).toContain(
      "Missing: target/webdriver/bin/tauri-driver. Run pnpm webdriver:setup, then pnpm check:int again.",
    );
    expect(result.output).toContain("FAIL  smoke app\nPASS  integration tests");
  });

  it("checks on Windows that the Edge driver has the WebView2 Runtime's version", () => {
    const answers = {
      [WEBVIEW2]: { status: 0, stdout: "\r\n    pv    REG_SZ    158.0.4370.61\r\n" },
      [EDGE_DRIVER]: { status: 0, stdout: "Microsoft Edge WebDriver 158.0.4370.61 (0a1b2c)\n" },
      [BUILD]: { status: 0 },
    };
    const result = build(answers, "win32");
    expect(result.ok).toBe(true);
    expect(result.output).toContain(
      "Microsoft Edge WebDriver and the WebView2 Runtime are both 158.0.4370.61.",
    );
    expect(result.changes).toEqual([
      "remove target/webdriver/noila.exe",
      WRITE_CONFIG,
      "copy target/debug/noila.exe target/webdriver/noila.exe",
    ]);

    const old = build(
      {
        ...answers,
        [EDGE_DRIVER]: { status: 0, stdout: "Microsoft Edge WebDriver 157.0.1.2 (x)" },
      },
      "win32",
    );
    expect(old.ok).toBe(false);
    expect(old.calls).not.toContain(BUILD);
    expect(old.output).toContain(
      "Microsoft Edge WebDriver is 157.0.1.2, the WebView2 Runtime 158.0.4370.61. Run pnpm webdriver:setup again",
    );
    expect(build(answers, "win32", ["target/webdriver/msedgedriver.exe"]).ok).toBe(false);
  });

  it("removes the old app and copies nothing when the build fails", () => {
    const result = build({ [BUILD]: { status: 1 } }, "linux");
    expect(result.ok).toBe(false);
    expect(result.changes).toEqual(["remove target/webdriver/noila", WRITE_CONFIG]);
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
