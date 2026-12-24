import { describe, expect, it } from "vitest";
import {
  APP_CAPABILITIES,
  edgeDriverUrl,
  isSignedByMicrosoft,
  parseEdgeDriverVersion,
  parseRegVersion,
  signatureCommand,
  SMOKE_BROWSER_ARGS,
  smokeConfig,
  SMOKE_CAPABILITY,
  TAURI_DRIVER_VERSION,
  webdriverPaths,
  webdriverSetup,
  WEBVIEW2_KEYS,
} from "./webdriver.mjs";

const INSTALL = `cargo install tauri-driver --version ${TAURI_DRIVER_VERSION} --locked --root target/webdriver`;
const WEBVIEW2 = `reg query ${WEBVIEW2_KEYS[0] ?? ""} /v pv`;
const INSTALLED = "target/webdriver/msedgedriver.exe --version";
const CANDIDATE = "target/webdriver/download/extracted/msedgedriver.exe";
const TAR = `${process.env.SystemRoot ?? "C:\\Windows"}\\System32\\tar.exe -xf target/webdriver/download/edgedriver_win64.zip -C target/webdriver/download/extracted msedgedriver.exe`;
const SIGNATURE = ["powershell.exe", ...signatureCommand(CANDIDATE)].join(" ");
const SIGNED =
  '{"status":"Valid","subject":"CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US"}';

/**
 * A fake io: commands answer from a table, files exist when listed, and every change is recorded.
 *
 * @param {Record<string, { status: number | null, stdout?: string }>} answers
 * @param {{ platform?: string, files?: string[], download?: () => Promise<void> }} options
 */
function setup(answers, { platform = "win32", files = [], download } = {}) {
  /** @type {string[]} */
  const calls = [];
  /** @type {string[]} */
  const lines = [];
  /** @type {import("./webdriver.mjs").SetupIo} */
  const io = {
    platform,
    log: (line) => lines.push(line),
    run: (command, args) => {
      const line = [command, ...args].join(" ");
      calls.push(line);
      const answer = answers[line];
      if (answer === undefined) {
        throw new Error(`unexpected command: ${line}`);
      }
      return { status: answer.status, stdout: answer.stdout ?? "" };
    },
    exists: (path) => files.includes(path),
    makeEmptyDir: (path) => calls.push(`makeEmptyDir ${path}`),
    remove: (path) => calls.push(`remove ${path}`),
    copy: (from, to) => calls.push(`copy ${from} ${to}`),
    download:
      download ??
      ((url, path) => {
        calls.push(`download ${url} ${path}`);
        return Promise.resolve();
      }),
  };
  return {
    run: async () => ({ ok: await webdriverSetup(io), calls, output: lines.join("\n") }),
  };
}

const VERSION_158 = {
  status: 0,
  stdout: "\r\nHKEY_LOCAL_MACHINE\\...\r\n    pv    REG_SZ    158.0.4370.61\r\n",
};
const DRIVER_158 = { status: 0, stdout: "Microsoft Edge WebDriver 158.0.4370.61 (0a1b2c3d)\n" };

describe("webdriverSetup", () => {
  it("downloads the Edge driver of the WebView2 Runtime's version and keeps it only when Microsoft signed it", async () => {
    const result = await setup({
      [INSTALL]: { status: 0 },
      [WEBVIEW2]: VERSION_158,
      [TAR]: { status: 0 },
      [SIGNATURE]: { status: 0, stdout: SIGNED },
      [`${CANDIDATE} --version`]: DRIVER_158,
    }).run();

    expect(result.ok).toBe(true);
    expect(result.calls).toEqual([
      INSTALL,
      WEBVIEW2,
      "makeEmptyDir target/webdriver/download",
      "makeEmptyDir target/webdriver/download/extracted",
      "download https://msedgedriver.microsoft.com/158.0.4370.61/edgedriver_win64.zip target/webdriver/download/edgedriver_win64.zip",
      TAR,
      SIGNATURE,
      `${CANDIDATE} --version`,
      `copy ${CANDIDATE} target/webdriver/msedgedriver.exe`,
      "remove target/webdriver/download",
    ]);
    expect(result.output).toContain("PASS  tauri-driver 2.2.0\nPASS  Microsoft Edge WebDriver");
  });

  it("keeps an Edge driver that already has the runtime's version", async () => {
    const result = await setup(
      { [INSTALL]: { status: 0 }, [WEBVIEW2]: VERSION_158, [INSTALLED]: DRIVER_158 },
      { files: ["target/webdriver/msedgedriver.exe"] },
    ).run();
    expect(result.ok).toBe(true);
    expect(result.calls).toEqual([INSTALL, WEBVIEW2, INSTALLED]);
    expect(result.output).toContain("target/webdriver/msedgedriver.exe is already 158.0.4370.61.");
  });

  it("refuses a download without Microsoft's valid signature, and runs nothing from it", async () => {
    const result = await setup({
      [INSTALL]: { status: 0 },
      [WEBVIEW2]: VERSION_158,
      [TAR]: { status: 0 },
      [SIGNATURE]: { status: 0, stdout: '{"status":"NotSigned","subject":""}' },
    }).run();
    expect(result.ok).toBe(false);
    expect(result.calls).not.toContain(`${CANDIDATE} --version`);
    expect(result.calls.some((call) => call.startsWith("copy"))).toBe(false);
    expect(result.output).toContain("FAIL  Microsoft Edge WebDriver");
  });

  it("fails when the download fails or the runtime is missing", async () => {
    const failed = await setup(
      { [INSTALL]: { status: 0 }, [WEBVIEW2]: VERSION_158 },
      { download: () => Promise.reject(new Error("HTTP 404")) },
    ).run();
    expect(failed.ok).toBe(false);
    expect(failed.output).toContain("The download failed: HTTP 404");

    const missing = Object.fromEntries(
      WEBVIEW2_KEYS.map((key) => [`reg query ${key} /v pv`, { status: 1 }]),
    );
    const none = await setup({ [INSTALL]: { status: 0 }, ...missing }).run();
    expect(none.ok).toBe(false);
    expect(none.output).toContain("The WebView2 Runtime is not installed");
  });

  it("checks for WebKitWebDriver on Linux and says which package has it", async () => {
    const found = await setup(
      { [INSTALL]: { status: 0 }, "WebKitWebDriver --help": { status: 0 } },
      { platform: "linux" },
    ).run();
    expect(found.ok).toBe(true);

    const missing = await setup(
      { [INSTALL]: { status: 1 }, "WebKitWebDriver --help": { status: null } },
      { platform: "linux" },
    ).run();
    expect(missing.ok).toBe(false);
    expect(missing.output).toContain("webkit2gtk-driver on Debian and Ubuntu");
    expect(missing.output).toContain("FAIL  tauri-driver 2.2.0\nFAIL  WebKitWebDriver");
  });

  it("says that macOS has no driver", async () => {
    const result = await setup({ [INSTALL]: { status: 0 } }, { platform: "darwin" }).run();
    expect(result.ok).toBe(false);
    expect(result.output).toContain("macOS has no WebDriver for its webview");
  });
});

describe("the WebDriver helpers", () => {
  it("read the runtime's and the driver's versions", () => {
    expect(parseRegVersion(VERSION_158.stdout)).toBe("158.0.4370.61");
    expect(parseRegVersion("    pv    REG_SZ    0.0.0.0\r\n")).toBeNull();
    expect(parseRegVersion("    pv    REG_SZ    \r\n")).toBeNull();
    expect(parseEdgeDriverVersion(DRIVER_158.stdout)).toBe("158.0.4370.61");
    expect(parseEdgeDriverVersion("ChromeDriver 1.2.3.4")).toBeNull();
  });

  it("build the download address only from a version", () => {
    expect(edgeDriverUrl("158.0.4370.61")).toBe(
      "https://msedgedriver.microsoft.com/158.0.4370.61/edgedriver_win64.zip",
    );
    expect(() => edgeDriverUrl("158.0/../../x")).toThrow("not a version");
  });

  it("accept only a valid signature whose organization is Microsoft Corporation", () => {
    expect(isSignedByMicrosoft(SIGNED)).toBe(true);
    expect(
      isSignedByMicrosoft('{"status":"HashMismatch","subject":"O=Microsoft Corporation"}'),
    ).toBe(false);
    expect(
      isSignedByMicrosoft('{"status":"Valid","subject":"CN=x, O=Microsoft Corporation Fake"}'),
    ).toBe(false);
    expect(isSignedByMicrosoft("not json")).toBe(false);
    expect(signatureCommand("a'b.exe").at(-1)).toContain("-LiteralPath 'a''b.exe'");
  });

  it("put every file under target/webdriver, apart from the build output", () => {
    expect(webdriverPaths("win32")).toEqual({
      tauriDriver: "target/webdriver/bin/tauri-driver.exe",
      edgeDriver: "target/webdriver/msedgedriver.exe",
      builtApp: "target/debug/noila.exe",
      builtRelease: "target/release/noila.exe",
      app: "target/webdriver/noila.exe",
    });
    expect(webdriverPaths("linux").edgeDriver).toBeNull();
  });
});

describe("smokeConfig", () => {
  it("keeps the app's windows whole and adds the debugging port that the Edge driver needs", async () => {
    const { readFileSync } = await import("node:fs");
    const app = JSON.parse(
      readFileSync(
        new URL("../../apps/desktop/src-tauri/tauri.conf.json", import.meta.url),
        "utf8",
      ),
    );
    const smoke = smokeConfig(app);
    expect(smoke.identifier).toBe("dev.noiladb.noila.webdriver");
    expect(smoke.app.appDirectoriesOverride).toBe("./noila-data");
    expect(smoke.app.windows).toEqual(
      app.app.windows.map((window) => ({ ...window, additionalBrowserArgs: SMOKE_BROWSER_ARGS })),
    );
    // The app's own configuration never opens the port.
    expect(JSON.stringify(app)).not.toContain("remote-debugging");
    expect(SMOKE_BROWSER_ARGS).toContain("--remote-debugging-port=0");
    // The app's capabilities stay, with one that lets the test close the window; the app's own never allows it.
    expect(smoke.app.security.capabilities).toEqual([...APP_CAPABILITIES, SMOKE_CAPABILITY]);
    expect(SMOKE_CAPABILITY.permissions).toEqual(["core:window:allow-close"]);
    expect(JSON.stringify(app)).not.toContain("allow-close");
    expect(JSON.stringify(smoke)).not.toContain("csp");
    // Every capability file of the app is named, so that the smoke build has the same permissions.
    const { readdirSync } = await import("node:fs");
    const directory = new URL("../../apps/desktop/src-tauri/capabilities/", import.meta.url);
    const identifiers = readdirSync(directory)
      .filter((name) => name.endsWith(".json"))
      .map(
        (name) =>
          /** @type {{ identifier: string }} */ (
            JSON.parse(readFileSync(new URL(name, directory), "utf8"))
          ).identifier,
      );
    expect(identifiers.sort()).toEqual([...APP_CAPABILITIES].sort());
    expect(SMOKE_BROWSER_ARGS).toContain(
      "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection",
    );
  });
});
