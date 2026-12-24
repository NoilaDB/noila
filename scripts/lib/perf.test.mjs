import { describe, expect, it } from "vitest";
import { perf } from "./perf.mjs";
import { SMOKE_BUILD_ARGS } from "./webdriver.mjs";

/**
 * Runs `perf` on a Windows computer that has the tools, where the command lines in `failing` fail.
 *
 * @param {{ failing?: string, platform?: string, installers?: string[] }} options
 */
function measure({ failing, platform = "win32", installers = ["Noila_setup.exe"] } = {}) {
  /** @type {string[]} */
  const done = [];
  /** @type {string[]} */
  const lines = [];
  let built = false;
  const ok = perf({
    platform,
    log: (line) => lines.push(line),
    pnpm: (args) => ({ command: "pnpm", args }),
    run: (command, args) => {
      const line = [command, ...args].join(" ");
      if (command === "reg") {
        return { status: 0, stdout: "    pv    REG_SZ    159.0.4402.55\n" };
      }
      if (line.endsWith("--version")) {
        return { status: 0, stdout: "Microsoft Edge WebDriver 159.0.4402.55 (x)" };
      }
      done.push(line);
      built ||= line === "pnpm tauri build --no-sign";
      return { status: failing !== undefined && line.includes(failing) ? 1 : 0, stdout: "" };
    },
    exists: () => true,
    remove: (path) => done.push(`remove ${path}`),
    copy: (from, to) => done.push(`copy ${from} ${to}`),
    read: () => JSON.stringify({ app: { windows: [] } }),
    write: () => undefined,
    list: () => (built ? installers : ["Noila_old.exe"]),
    size: () => 12_340_000,
  });
  return { ok, done, output: lines.join("\n") };
}

describe("perf", () => {
  it("measures a release build, and leaves the app itself in target/release", () => {
    const { ok, done, output } = measure();
    expect(ok).toBe(true);
    expect(done).toEqual([
      "remove target/webdriver/noila.exe",
      "pnpm tauri build --no-bundle --config ../../target/webdriver/tauri.webdriver.conf.json",
      "copy target/release/noila.exe target/webdriver/noila.exe",
      "cargo test -p noila --locked --test perf_app -- --ignored --nocapture",
      "cargo test -p noila --locked --test int_execute -- --ignored --nocapture",
      "remove target/release/bundle/nsis/Noila_old.exe",
      "pnpm tauri build --no-sign",
    ]);
    expect(output).toContain("Noila_setup.exe: 12.3 MB");
    expect(SMOKE_BUILD_ARGS).toContain("--debug");
  });

  it("stops at the step that fails", () => {
    const { ok, done, output } = measure({ failing: "perf_app" });
    expect(ok).toBe(false);
    expect(done.at(-1)).toContain("perf_app");
    expect(output).toContain("FAIL  budgets (perf_app)\nNOT RUN  streaming (int_execute)");
  });

  it("fails without an installer, and on other platforms", () => {
    expect(measure({ installers: [] }).ok).toBe(false);
    const linux = measure({ platform: "linux" });
    expect(linux.ok).toBe(false);
    expect(linux.done).toEqual([]);
  });
});
