// The WebDriver tools of the app's smoke test (T2.8, ADR-0025): what `pnpm webdriver:setup` installs, and what
// `pnpm check:int` checks before it builds the app for them. Everything goes into target/webdriver, which git
// ignores; nothing is installed for the whole system.
//
// - tauri-driver, from crates.io with cargo, at the version below.
// - Windows: Microsoft Edge WebDriver, at the version of the WebView2 Runtime that the app runs in, downloaded from
//   Microsoft and accepted only with a valid Authenticode signature of Microsoft Corporation.
// - Linux: WebKitWebDriver, from the distribution (on Debian and Ubuntu, the webkit2gtk-driver package).
// - macOS has no WebDriver for the system's webview, so the smoke test does not run there.

/** The tauri-driver release that the smoke test is written against. */
export const TAURI_DRIVER_VERSION = "2.2.0";

/** Where the tools and the app built for them go, relative to the repository root. */
export const WEBDRIVER_DIR = "target/webdriver";

/** The WebView2 Runtime's client ID in EdgeUpdate's registry keys. */
const WEBVIEW2_CLIENT = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

/** Where the WebView2 Runtime's version is: a machine-wide install first, then one for the user. */
export const WEBVIEW2_KEYS = [
  `HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\${WEBVIEW2_CLIENT}`,
  `HKLM\\SOFTWARE\\Microsoft\\EdgeUpdate\\Clients\\${WEBVIEW2_CLIENT}`,
  `HKCU\\Software\\Microsoft\\EdgeUpdate\\Clients\\${WEBVIEW2_CLIENT}`,
];

/** The app's Tauri configuration, which the smoke build's is made from. */
export const APP_CONFIG = "apps/desktop/src-tauri/tauri.conf.json";

/** Where {@link smokeConfig} is written for the smoke build. */
export const SMOKE_CONFIG = `${WEBDRIVER_DIR}/tauri.webdriver.conf.json`;

/**
 * `pnpm` arguments that build the app for the smoke test: a debug build, without installers, with
 * {@link SMOKE_CONFIG} merged into the app's configuration. `pnpm tauri` runs the Tauri CLI in apps/desktop, so the
 * path is relative to it.
 */
export const SMOKE_BUILD_ARGS = [
  "tauri",
  "build",
  "--debug",
  "--no-bundle",
  "--config",
  `../../${SMOKE_CONFIG}`,
];

/**
 * The smoke build's browser arguments for WebView2: wry's own defaults, which it passes only when a window sets
 * none, and `--remote-debugging-port=0`. Microsoft Edge WebDriver asks for that port through the
 * WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS variable, but WebView2 ignores the variable when the app passes arguments
 * itself, as wry always does; the driver then never finds the port and fails with "DevToolsActivePort file doesn't
 * exist" (ADR-0025). Only the smoke build gets the port; the app's own configuration never does.
 */
export const SMOKE_BROWSER_ARGS =
  "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection " +
  "--autoplay-policy=no-user-gesture-required --remote-debugging-port=0";

/** The identifiers of the app's capabilities in apps/desktop/src-tauri/capabilities, which the smoke build keeps. */
export const APP_CAPABILITIES = ["main"];

/**
 * The smoke build's own capability: the test closes the main window as a user would, so that the app quits by
 * itself and closes its connections, which ending the WebDriver session would not let it do (ADR-0026). The app's
 * own configuration never allows the page to close the window.
 */
export const SMOKE_CAPABILITY = {
  identifier: "webdriver-close",
  description:
    "Lets the smoke test close the main window, so that the app quits as it does for a user.",
  windows: ["main"],
  permissions: ["core:window:allow-close"],
};

/**
 * The configuration that the smoke build merges into the app's: its own identifier, every app directory in
 * target/webdriver/noila-data next to the executable, {@link SMOKE_BROWSER_ARGS} on each window, and the app's
 * capabilities with {@link SMOKE_CAPABILITY}. Tauri merges with a JSON merge patch, which replaces arrays whole, so
 * the windows are copied from `app`; a list of capabilities replaces the capability files, so theirs are named.
 *
 * @param {{ app: { windows: Record<string, unknown>[] } }} app the app's configuration
 */
export function smokeConfig(app) {
  return {
    identifier: "dev.noiladb.noila.webdriver",
    app: {
      appDirectoriesOverride: "./noila-data",
      windows: app.app.windows.map((window) => ({
        ...window,
        additionalBrowserArgs: SMOKE_BROWSER_ARGS,
      })),
      security: { capabilities: [...APP_CAPABILITIES, SMOKE_CAPABILITY] },
    },
  };
}

/**
 * @typedef {{ status: number | null, stdout: string }} RunResult
 * @typedef {(command: string, args: string[], options?: { capture?: boolean }) => RunResult} Run
 */

/**
 * @param {string} name
 * @param {string} platform a `process.platform` value
 */
export function exe(name, platform) {
  return platform === "win32" ? `${name}.exe` : name;
}

/**
 * The files of the smoke test, relative to the repository root.
 *
 * @param {string} platform a `process.platform` value
 */
export function webdriverPaths(platform) {
  return {
    tauriDriver: `${WEBDRIVER_DIR}/bin/${exe("tauri-driver", platform)}`,
    /** Microsoft Edge WebDriver; null where tauri-driver finds the platform's driver on PATH. */
    edgeDriver: platform === "win32" ? `${WEBDRIVER_DIR}/msedgedriver.exe` : null,
    /** Where the smoke build of the app ends up. */
    builtApp: `target/debug/${exe("noila", platform)}`,
    /** The same for the release build that `pnpm perf` measures. */
    builtRelease: `target/release/${exe("noila", platform)}`,
    /** Where the smoke test starts it: a copy, because `cargo test` builds the app again in target/debug. */
    app: `${WEBDRIVER_DIR}/${exe("noila", platform)}`,
  };
}

/** A version with four numbers, as Microsoft writes them. */
const VERSION = /^\d+\.\d+\.\d+\.\d+$/;

/**
 * The `pv` value in the output of `reg query <key> /v pv`, or null.
 *
 * @param {string} stdout
 */
export function parseRegVersion(stdout) {
  const match = /^\s*pv\s+REG_SZ\s+(\S+)\s*$/m.exec(stdout);
  const version = match?.[1] ?? null;
  return version !== null && VERSION.test(version) && version !== "0.0.0.0" ? version : null;
}

/**
 * The version in the output of `msedgedriver --version`, or null.
 *
 * @param {string} stdout such as "Microsoft Edge WebDriver 158.0.4370.61 (6a1b…)"
 */
export function parseEdgeDriverVersion(stdout) {
  return /Microsoft Edge WebDriver (\d+\.\d+\.\d+\.\d+)/.exec(stdout)?.[1] ?? null;
}

/**
 * The installed WebView2 Runtime's version, or null if there is none.
 *
 * @param {Run} run
 */
export function webView2Version(run) {
  for (const key of WEBVIEW2_KEYS) {
    const result = run("reg", ["query", key, "/v", "pv"], { capture: true });
    const version = result.status === 0 ? parseRegVersion(result.stdout) : null;
    if (version !== null) {
      return version;
    }
  }
  return null;
}

/**
 * The version of the Microsoft Edge WebDriver at `path`, or null if it does not run.
 *
 * @param {Run} run
 * @param {string} path
 */
export function edgeDriverVersion(run, path) {
  const result = run(path, ["--version"], { capture: true });
  return result.status === 0 ? parseEdgeDriverVersion(result.stdout) : null;
}

/**
 * Microsoft's download of Microsoft Edge WebDriver for 64-bit Windows.
 *
 * @param {string} version
 */
export function edgeDriverUrl(version) {
  if (!VERSION.test(version)) {
    throw new Error(`not a version: ${version}`);
  }
  return `https://msedgedriver.microsoft.com/${version}/edgedriver_win64.zip`;
}

/**
 * A PowerShell command that prints the Authenticode signature of `path` as JSON: its status and its signer.
 *
 * @param {string} path
 */
export function signatureCommand(path) {
  const literal = `'${path.replaceAll("'", "''")}'`;
  return [
    "-NoProfile",
    "-NonInteractive",
    "-Command",
    `$s = Get-AuthenticodeSignature -LiteralPath ${literal}; ` +
      "[pscustomobject]@{ status = [string]$s.Status; subject = [string]$s.SignerCertificate.Subject } " +
      "| ConvertTo-Json -Compress",
  ];
}

/**
 * Whether the output of {@link signatureCommand} shows a valid signature of Microsoft Corporation.
 *
 * @param {string} stdout
 */
export function isSignedByMicrosoft(stdout) {
  try {
    /** @type {{ status?: unknown, subject?: unknown }} */
    const signature = JSON.parse(stdout);
    return (
      signature.status === "Valid" &&
      typeof signature.subject === "string" &&
      /(^|,\s*)O=Microsoft Corporation(,|$)/.test(signature.subject)
    );
  } catch {
    return false;
  }
}

/**
 * @typedef {object} SetupIo
 * @property {Run} run runs a program from the repository root
 * @property {(line: string) => void} log
 * @property {string} platform a `process.platform` value
 * @property {(path: string) => boolean} exists
 * @property {(path: string) => void} makeEmptyDir removes `path` if it is there, then creates it
 * @property {(path: string) => void} remove removes a file or a directory with its content, if it is there
 * @property {(from: string, to: string) => void} copy
 * @property {(url: string, path: string) => Promise<void>} download saves `url` at `path`, or throws
 */

/**
 * Installs the tools, and prints a PASS or FAIL line for each, like `pnpm check`.
 *
 * @param {SetupIo} io
 * @returns {Promise<boolean>} true when every tool is there
 */
export async function webdriverSetup(io) {
  const { run, log, platform } = io;
  /** @type {{ name: string, ok: boolean }[]} */
  const results = [];
  const summary = () => {
    log("\n=== summary ===");
    for (const result of results) {
      log(`${result.ok ? "PASS" : "FAIL"}  ${result.name}`);
    }
    return results.every((result) => result.ok);
  };

  log("=== tauri-driver ===");
  const install = run("cargo", [
    "install",
    "tauri-driver",
    "--version",
    TAURI_DRIVER_VERSION,
    "--locked",
    "--root",
    WEBDRIVER_DIR,
  ]);
  results.push({ name: `tauri-driver ${TAURI_DRIVER_VERSION}`, ok: install.status === 0 });

  if (platform === "win32") {
    log("\n=== Microsoft Edge WebDriver ===");
    results.push({ name: "Microsoft Edge WebDriver", ok: await setUpEdgeDriver(io) });
  } else if (platform === "linux") {
    log("\n=== WebKitWebDriver ===");
    // WebKitWebDriver has no --version: 2.50.4, Ubuntu 22.04's, prints its usage and exits with 1. --help exits with 0.
    const found = run("WebKitWebDriver", ["--help"], { capture: true }).status === 0;
    log(
      found
        ? "WebKitWebDriver is installed."
        : "WebKitWebDriver is not on PATH. Install the distribution's package: webkit2gtk-driver on Debian and Ubuntu.",
    );
    results.push({ name: "WebKitWebDriver", ok: found });
  } else {
    log("\nmacOS has no WebDriver for its webview: the smoke test runs on Windows and Linux only.");
    results.push({ name: "platform driver", ok: false });
  }
  return summary();
}

/**
 * Installs the Microsoft Edge WebDriver of the WebView2 Runtime's version, unless it is there already.
 *
 * @param {SetupIo} io
 */
async function setUpEdgeDriver(io) {
  const { run, log } = io;
  const paths = webdriverPaths("win32");
  const target = /** @type {string} */ (paths.edgeDriver);
  const version = webView2Version(run);
  if (version === null) {
    log("The WebView2 Runtime is not installed, so there is nothing for the app to run in.");
    return false;
  }
  log(`The WebView2 Runtime is ${version}.`);
  if (io.exists(target) && edgeDriverVersion(run, target) === version) {
    log(`${target} is already ${version}.`);
    return true;
  }

  // A new, empty directory for the download and one for what is extracted from it; nothing in them runs before
  // its signature is checked.
  const download = `${WEBDRIVER_DIR}/download`;
  const extracted = `${download}/extracted`;
  io.makeEmptyDir(download);
  io.makeEmptyDir(extracted);
  const zip = `${download}/edgedriver_win64.zip`;
  const url = edgeDriverUrl(version);
  log(`Downloading ${url}`);
  try {
    await io.download(url, zip);
  } catch (error) {
    log(`The download failed: ${error instanceof Error ? error.message : String(error)}`);
    return false;
  }
  // The tar of Windows (bsdtar) reads zip files; the one that Git for Windows puts on PATH does not.
  const tar = `${process.env.SystemRoot ?? "C:\\Windows"}\\System32\\tar.exe`;
  if (run(tar, ["-xf", zip, "-C", extracted, "msedgedriver.exe"]).status !== 0) {
    log("msedgedriver.exe could not be extracted from the download.");
    return false;
  }
  const candidate = `${extracted}/msedgedriver.exe`;
  const signature = run("powershell.exe", signatureCommand(candidate), { capture: true });
  if (signature.status !== 0 || !isSignedByMicrosoft(signature.stdout)) {
    log(
      `msedgedriver.exe has no valid signature of Microsoft Corporation: ${signature.stdout.trim()}`,
    );
    return false;
  }
  const downloaded = edgeDriverVersion(run, candidate);
  if (downloaded !== version) {
    log(`The download is version ${downloaded ?? "unknown"}, not ${version}.`);
    return false;
  }
  io.copy(candidate, target);
  io.remove(download);
  log(`Installed ${target} ${version}, signed by Microsoft Corporation.`);
  return true;
}
