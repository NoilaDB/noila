# Runtime dependencies

The libraries that the Noila binary may load dynamically at run time, per operating system. Users install one artifact and nothing else (MASTER.md R5, §9.1), so every library here is part of the operating system, or of the platform webview that the operating system or the installer provides.

The release workflow checks this list after every build (`scripts/runtime-deps.mjs`, ADR-0014). It reads the libraries that the binary asks for directly:
- Windows: `dumpbin /dependents` on `noila.exe`, including delay-loaded DLLs. Names are compared without regard to case.
- Linux: the `NEEDED` entries of `readelf --dynamic`.
- macOS: `otool -L`, over both architectures of the universal binary.

A library that is not listed fails the release. Adding one needs a reason in its row and a review against R5 in the same pull request. Only the first column of each table row is read, and it must be written as code.

## Windows

Checked on Windows 11 with MSVC 14.51 (T1.8; T1.9 added `ws2_32.dll`, `crypt32.dll` and `bcrypt.dll` for the updater's HTTPS client, ADR-0015; T2.6b added `userenv.dll` for the user's home folder, ADR-0023). All of these ship with Windows 10 and Windows 11.

The Visual C++ runtime (`vcruntime`) is linked statically, so there is no `VCRUNTIME140.dll` (`build.windows.staticVCRuntime`, ADR-0006). The Universal C Runtime is linked dynamically through its `api-ms-win-crt-*` API sets; it is part of Windows 10 and later. The WebView2 loader is linked statically, so there is no `WebView2Loader.dll`; the WebView2 Runtime itself is part of Windows 11, and the installer embeds Microsoft's bootstrapper for machines without it.

| Library | Provided by | Used for |
|---|---|---|
| `kernel32.dll` | Windows | Core system functions |
| `ntdll.dll` | Windows | Native system functions used by the Rust standard library |
| `api-ms-win-core-synch-l1-2-0.dll` | Windows | Wait functions (`WaitOnAddress`) used by the Rust standard library |
| `bcryptprimitives.dll` | Windows | The system random number generator used by the Rust standard library |
| `bcrypt.dll` | Windows | The system random number generator (`BCryptGenRandom`) used by `ring` through getrandom 0.2, for TLS |
| `ws2_32.dll` | Windows | Network sockets (Winsock), used by tokio and socket2 for the updater's HTTPS connections |
| `crypt32.dll` | Windows | The Windows certificate store and chain verification, used by rustls-platform-verifier to check TLS certificates |
| `advapi32.dll` | Windows | Registry and security functions |
| `userenv.dll` | Windows | The user's profile folder (`GetUserProfileDirectoryW`), which the Rust standard library's `std::env::home_dir` asks for when `USERPROFILE` is not set; used to find `~/.ssh` for SSH tunnels |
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

Checked on `ubuntu-22.04`, the release build machine (T1.8). Building there sets the glibc floor at 2.35 (§9.1).

These are the platform webview and the libraries of the desktop that it needs: glibc, GLib, GTK 3, WebKitGTK 4.1 and libsoup 3. The .deb and .rpm packages declare WebKitGTK and GTK as dependencies, so the package manager installs them. Releases ship no AppImage: it would carry its own copies of these libraries and about 160 more, many of them LGPL (ADR-0014). No OpenSSL, D-Bus or xdo library is used (R5, ADR-0009). Tauri's bundler also puts its GStreamer plugin, `libgsttauriasset.so`, into both packages; Noila does not enable the asset protocol, so the plugin is never loaded and is not checked here (ADR-0014, KI-17).

| Library | Provided by | Used for |
|---|---|---|
| `libwebkit2gtk-4.1.so.0` | WebKitGTK 4.1 | The webview |
| `libjavascriptcoregtk-4.1.so.0` | WebKitGTK 4.1 | The webview's JavaScript engine |
| `libsoup-3.0.so.0` | libsoup 3 | The HTTP library of WebKitGTK 4.1, used for the app's own URL schemes |
| `libgtk-3.so.0` | GTK 3 | Windows and widgets |
| `libgdk-3.so.0` | GTK 3 | GTK's windowing layer |
| `libgdk_pixbuf-2.0.so.0` | gdk-pixbuf | Window icons |
| `libcairo.so.2` | cairo | Drawing, used with GTK |
| `libgio-2.0.so.0` | GLib | GIO: files, application and settings functions |
| `libgobject-2.0.so.0` | GLib | The GObject type system |
| `libglib-2.0.so.0` | GLib | The main loop and utilities |
| `libgcc_s.so.1` | GCC runtime | Stack unwinding |
| `libm.so.6` | glibc | Math functions |
| `libc.so.6` | glibc | The C library |
| `ld-linux-x86-64.so.2` | glibc | The dynamic loader |

## macOS

Checked on `macos-latest` with the universal binary, both architectures (T1.8; T1.9 added the Security and SystemConfiguration frameworks for the updater's HTTPS client, and OSAKit for its install step, ADR-0015; T2.5 added UniformTypeIdentifiers for the file dialogs, ADR-0021). All of these are part of macOS; WKWebView is the platform webview. UniformTypeIdentifiers exists since macOS 11, so since T2.5 the app requires macOS 11 or later (`minimumSystemVersion` in `tauri.conf.json`, the maintainer's decision).

| Library | Provided by | Used for |
|---|---|---|
| `/usr/lib/libSystem.B.dylib` | macOS | The C library and system calls |
| `/usr/lib/libobjc.A.dylib` | macOS | The Objective-C runtime, used to call AppKit and WebKit |
| `/usr/lib/libiconv.2.dylib` | macOS | Character-set conversion |
| `/System/Library/Frameworks/WebKit.framework/Versions/A/WebKit` | macOS | The webview (WKWebView) |
| `/System/Library/Frameworks/AppKit.framework/Versions/C/AppKit` | macOS | Windows, menus and events |
| `/System/Library/Frameworks/Foundation.framework/Versions/C/Foundation` | macOS | Basic Objective-C types |
| `/System/Library/Frameworks/CoreFoundation.framework/Versions/A/CoreFoundation` | macOS | Basic C types and the run loop |
| `/System/Library/Frameworks/CoreGraphics.framework/Versions/A/CoreGraphics` | macOS | Drawing and display geometry |
| `/System/Library/Frameworks/QuartzCore.framework/Versions/A/QuartzCore` | macOS | Core Animation layers |
| `/System/Library/Frameworks/CoreVideo.framework/Versions/A/CoreVideo` | macOS | Display refresh timing |
| `/System/Library/Frameworks/ColorSync.framework/Versions/A/ColorSync` | macOS | Color management |
| `/System/Library/Frameworks/ApplicationServices.framework/Versions/A/ApplicationServices` | macOS | Window server and accessibility functions |
| `/System/Library/Frameworks/CoreServices.framework/Versions/A/CoreServices` | macOS | File system and launch services |
| `/System/Library/Frameworks/Carbon.framework/Versions/A/Carbon` | macOS | Keyboard layout functions |
| `/System/Library/Frameworks/Security.framework/Versions/A/Security` | macOS | The system's trusted certificates and chain verification, used by rustls-platform-verifier to check TLS certificates |
| `/System/Library/Frameworks/SystemConfiguration.framework/Versions/A/SystemConfiguration` | macOS | The system proxy settings, read by reqwest's `system-proxy` feature for update requests |
| `/System/Library/Frameworks/UniformTypeIdentifiers.framework/Versions/A/UniformTypeIdentifiers` | macOS 11 and later | File types for the open and save dialogs, linked by `rfd` through tauri-plugin-dialog (ADR-0021) |
| `/System/Library/Frameworks/OSAKit.framework/Versions/A/OSAKit` | macOS | Running AppleScript: when the app's folder is not writable, the updater replaces the app with `do shell script … with administrator privileges`, and macOS asks for the password |
