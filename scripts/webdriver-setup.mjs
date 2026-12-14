// `pnpm webdriver:setup`: installs the WebDriver tools of the app's smoke test into target/webdriver (T2.8,
// ADR-0025). The steps are in lib/webdriver.mjs.
import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { webdriverSetup } from "./lib/webdriver.mjs";

const root = fileURLToPath(new URL("..", import.meta.url));
const at = (/** @type {string} */ path) => join(root, path);

/** @type {import("./lib/webdriver.mjs").Run} */
function run(command, args, options = {}) {
  const result = spawnSync(command, args, {
    cwd: root,
    encoding: "utf8",
    stdio: options.capture ? ["ignore", "pipe", "pipe"] : "inherit",
  });
  if (result.error) {
    console.error(`Could not start ${command}: ${result.error.message}`);
  }
  return { status: result.status, stdout: result.stdout ?? "" };
}

/** @type {import("./lib/webdriver.mjs").SetupIo} */
const io = {
  run,
  log: (line) => console.log(line),
  platform: process.platform,
  exists: (path) => existsSync(at(path)),
  makeEmptyDir: (path) => {
    rmSync(at(path), { recursive: true, force: true });
    mkdirSync(at(path), { recursive: true });
  },
  remove: (path) => rmSync(at(path), { recursive: true, force: true }),
  copy: (from, to) => copyFileSync(at(from), at(to)),
  download: async (url, path) => {
    const response = await fetch(url, { redirect: "follow" });
    if (!response.ok) {
      throw new Error(`HTTP ${String(response.status)} from ${url}`);
    }
    writeFileSync(at(path), Buffer.from(await response.arrayBuffer()));
  },
};

process.exitCode = (await webdriverSetup(io)) ? 0 : 1;
