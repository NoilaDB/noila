import { describe, expect, it } from "vitest";
import {
  checkDependencies,
  parseAllowlist,
  parseDumpbin,
  parseOtool,
  parseReadelf,
} from "./runtime-deps.mjs";

// Shortened from `dumpbin /nologo /dependents` on noila.exe (Windows 11, MSVC 14.51), plus a delay-load list.
const DUMPBIN = [
  "",
  "Dump of file target\\release\\noila.exe",
  "",
  "File Type: EXECUTABLE IMAGE",
  "",
  "  Image has the following dependencies:",
  "",
  "    kernel32.dll",
  "    ole32.dll",
  "    ADVAPI32.dll",
  "    advapi32.dll",
  "    api-ms-win-crt-heap-l1-1-0.dll",
  "",
  "  Image has the following delay load dependencies:",
  "",
  "    dwmapi.dll",
  "",
  "  Summary",
  "",
  "        9000 .data",
  "      8D0000 .text",
  "",
].join("\r\n");

const READELF = `
Dynamic section at offset 0x1d4c3a8 contains 34 entries:
  Tag        Type                         Name/Value
 0x0000000000000001 (NEEDED)             Shared library: [libwebkit2gtk-4.1.so.0]
 0x0000000000000001 (NEEDED)             Shared library: [libgtk-3.so.0]
 0x0000000000000001 (NEEDED)             Shared library: [libc.so.6]
 0x000000000000000c (INIT)               0x5c000
 0x000000006ffffffb (FLAGS_1)            Flags: NOW PIE
`;

const OTOOL = [
  "target/universal-apple-darwin/release/noila (architecture x86_64):",
  "\t/System/Library/Frameworks/WebKit.framework/Versions/A/WebKit (compatibility version 1.0.0, current version 619.1.1)",
  "\t/usr/lib/libSystem.B.dylib (compatibility version 1.0.0, current version 1351.0.0)",
  "target/universal-apple-darwin/release/noila (architecture arm64):",
  "\t/System/Library/Frameworks/WebKit.framework/Versions/A/WebKit (compatibility version 1.0.0, current version 619.1.1)",
  "\t/usr/lib/libobjc.A.dylib (compatibility version 1.0.0, current version 228.0.0, weak)",
  "",
].join("\n");

const ALLOWLIST = `# Runtime dependencies

| Library | Why |
|---|---|
| \`ignored.dll\` | before any section |

## Windows

| Library | Provided by | Why |
|---|---|---|
| \`kernel32.dll\` | Windows | Core API |
| \`ADVAPI32.dll\` | Windows | Registry |

## Linux

| Library | Provided by | Why |
|---|---|---|
| \`libc.so.6\` | glibc | C library |

## macOS

| Library | Provided by | Why |
|---|---|---|
| \`/usr/lib/libSystem.B.dylib\` | macOS | C library |

## Notes

| \`not-a-platform.so\` | outside the platform sections |
`;

describe("parseDumpbin", () => {
  it("reads the dependency and delay-load lists and stops at the summary", () => {
    expect(parseDumpbin(DUMPBIN)).toEqual([
      "kernel32.dll",
      "ole32.dll",
      "ADVAPI32.dll",
      "advapi32.dll",
      "api-ms-win-crt-heap-l1-1-0.dll",
      "dwmapi.dll",
    ]);
  });

  it("finds nothing in unrelated output", () => {
    expect(parseDumpbin("dumpbin : fatal error LNK1181: cannot open input file 'x.exe'")).toEqual(
      [],
    );
  });
});

describe("parseReadelf", () => {
  it("reads only the NEEDED entries", () => {
    expect(parseReadelf(READELF)).toEqual(["libwebkit2gtk-4.1.so.0", "libgtk-3.so.0", "libc.so.6"]);
  });
});

describe("parseOtool", () => {
  it("reads the libraries of every architecture, weak ones included", () => {
    expect(parseOtool(OTOOL)).toEqual([
      "/System/Library/Frameworks/WebKit.framework/Versions/A/WebKit",
      "/usr/lib/libSystem.B.dylib",
      "/System/Library/Frameworks/WebKit.framework/Versions/A/WebKit",
      "/usr/lib/libobjc.A.dylib",
    ]);
  });
});

describe("parseAllowlist", () => {
  it("takes the code cells of each platform section only", () => {
    expect(parseAllowlist(ALLOWLIST)).toEqual({
      windows: ["kernel32.dll", "ADVAPI32.dll"],
      linux: ["libc.so.6"],
      macos: ["/usr/lib/libSystem.B.dylib"],
    });
  });
});

describe("checkDependencies", () => {
  it("passes when every dependency is allowed, comparing Windows names without case", () => {
    const result = checkDependencies("windows", parseDumpbin(DUMPBIN).slice(0, 4), [
      "KERNEL32.DLL",
      "ole32.dll",
      "advapi32.dll",
    ]);
    expect(result).toEqual({
      ok: true,
      dependencies: ["kernel32.dll", "ole32.dll", "ADVAPI32.dll"],
      unexpected: [],
      unused: [],
    });
  });

  it("fails on a library outside the allowlist and reports allowed ones that were not used", () => {
    const result = checkDependencies("linux", parseReadelf(READELF), [
      "libc.so.6",
      "libgtk-3.so.0",
      "libm.so.6",
    ]);
    expect(result.ok).toBe(false);
    expect(result.unexpected).toEqual(["libwebkit2gtk-4.1.so.0"]);
    expect(result.unused).toEqual(["libm.so.6"]);
  });

  it("compares Linux and macOS names exactly", () => {
    expect(checkDependencies("linux", ["libC.so.6"], ["libc.so.6"]).unexpected).toEqual([
      "libC.so.6",
    ]);
    expect(
      checkDependencies("macos", parseOtool(OTOOL), ["/usr/lib/libSystem.B.dylib"]).unexpected,
    ).toEqual([
      "/System/Library/Frameworks/WebKit.framework/Versions/A/WebKit",
      "/usr/lib/libobjc.A.dylib",
    ]);
  });

  it("fails when the tool reported no dependency at all", () => {
    expect(checkDependencies("windows", [], ["kernel32.dll"])).toEqual({
      ok: false,
      dependencies: [],
      unexpected: [],
      unused: ["kernel32.dll"],
    });
  });
});
