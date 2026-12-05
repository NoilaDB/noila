# Runtime dependencies

The libraries that the Noila binary may load dynamically at run time, per operating system. Users install one artifact and nothing else (MASTER.md R5, §9.1), so every library here is part of the operating system, or of the platform webview that the operating system or the installer provides.

The release workflow checks this list after every build (`scripts/runtime-deps.mjs`, ADR-0014). It reads the libraries that the binary asks for directly:
- Windows: `dumpbin /dependents` on `noila.exe`, including delay-loaded DLLs. Names are compared without regard to case.
- Linux: the `NEEDED` entries of `readelf --dynamic`.
- macOS: `otool -L`, over both architectures of the universal binary.

A library that is not listed fails the release. Adding one needs a reason in its row and a review against R5 in the same pull request. Only the first column of each table row is read, and it must be written as code.

## Windows

Checked on Windows 11 with MSVC 14.51 (T1.8). All of these ship with Windows 10 and Windows 11.

The Visual C++ runtime (`vcruntime`) is linked statically, so there is no `VCRUNTIME140.dll` (`build.windows.staticVCRuntime`, ADR-0006). The Universal C Runtime is linked dynamically through its `api-ms-win-crt-*` API sets; it is part of Windows 10 and later. The WebView2 loader is linked statically, so there is no `WebView2Loader.dll`; the WebView2 Runtime itself is part of Windows 11, and the installer embeds Microsoft's bootstrapper for machines without it.

| Library | Provided by | Used for |
|---|---|---|
| `kernel32.dll` | Windows | Core system functions |
| `ntdll.dll` | Windows | Native system functions used by the Rust standard library |
| `api-ms-win-core-synch-l1-2-0.dll` | Windows | Wait functions (`WaitOnAddress`) used by the Rust standard library |
| `bcryptprimitives.dll` | Windows | The system random number generator used by the Rust standard library |
| `advapi32.dll` | Windows | Registry and security functions |
| `user32.dll` | Windows | Windows, messages and input |
| `gdi32.dll` | Windows | Drawing and icons |
| `msimg32.dll` | Windows | GDI blending functions (`AlphaBlend`) |
| `dwmapi.dll` | Windows | Window frame and theme attributes |
| `imm32.dll` | Windows | Input methods |
| `comctl32.dll` | Windows | Common controls, version 6 |
| `shell32.dll` | Windows | Shell functions: known folders, drag and drop, starting Explorer |
| `shlwapi.dll` | Windows | Shell helper functions |
| `ole32.dll` | Windows | COM, used by WebView2 |
| `oleaut32.dll` | Windows | COM automation types, used by WebView2 |
| `combase.dll` | Windows | COM and Windows Runtime base functions |
| `api-ms-win-core-winrt-error-l1-1-0.dll` | Windows | Windows Runtime error reporting |
| `api-ms-win-crt-convert-l1-1-0.dll` | Windows (Universal C Runtime) | C runtime: conversions |
| `api-ms-win-crt-heap-l1-1-0.dll` | Windows (Universal C Runtime) | C runtime: memory allocation |
| `api-ms-win-crt-locale-l1-1-0.dll` | Windows (Universal C Runtime) | C runtime: locales |
| `api-ms-win-crt-math-l1-1-0.dll` | Windows (Universal C Runtime) | C runtime: math |
| `api-ms-win-crt-runtime-l1-1-0.dll` | Windows (Universal C Runtime) | C runtime: startup and exit |
| `api-ms-win-crt-stdio-l1-1-0.dll` | Windows (Universal C Runtime) | C runtime: input and output |
| `api-ms-win-crt-string-l1-1-0.dll` | Windows (Universal C Runtime) | C runtime: strings |
| `api-ms-win-crt-time-l1-1-0.dll` | Windows (Universal C Runtime) | C runtime: time |
| `api-ms-win-crt-utility-l1-1-0.dll` | Windows (Universal C Runtime) | C runtime: utilities |

## Linux

Filled in from the first CI build on `ubuntu-22.04` (T1.8).

| Library | Provided by | Used for |
|---|---|---|

## macOS

Filled in from the first CI build on `macos-latest` (T1.8).

| Library | Provided by | Used for |
|---|---|---|
