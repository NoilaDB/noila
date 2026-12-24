# ADR-0002: Licenses
- Status: accepted (Checkpoint A, 2026-12-04)
- Date: 2026-12-04

## Context

MASTER.md §1 fixes the project license, and R2 fixes the licenses dependencies may use. A desktop application ships binaries: Rust crates are statically linked into the executable, and the JavaScript bundle is embedded. So the license of everything inside the installer matters, not only that of our own source.

The repository also contains texts taken from outside sources: the license text and the code of conduct. This ADR records:
- the project license;
- the dependency rules and how they are enforced;
- the choices made for those outside texts in T0.3;
- the conflicts found so far.

## Options considered

- **Project license:** Apache-2.0, fixed by MASTER.md §1. It is permissive, it includes a patent grant, and it is compatible with every license on the allowlist.
- **Enforcement:** `cargo deny` for Rust, plus a JavaScript license checker (chosen in T1.2). Both run in `pnpm check` and in CI.
- **Code of conduct text:** Contributor Covenant 2.1 or 3.0.
  - Version 3.0's own text says it is licensed under CC BY-SA 4.0, a share-alike license.
  - Version 2.1 is the most widely adopted version.
- **Licenses outside the allowlist** (see "Known conflicts"):
  - grant a per-package exception;
  - replace the package;
  - or defer the decision to the task that needs the package.

## Decision

1. **Project license.**
   - Noila is licensed under Apache-2.0. The copyright holder is Erkin Pardayev (`NOTICE`).
   - Contributions come in under the same license (Apache-2.0 section 5). There is no contributor license agreement.
2. **Allowed dependency licenses** (SPDX), from R2:
   - `MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Zlib`, `0BSD`, `CC0-1.0`, `BSL-1.0`;
   - the Unicode licenses: `Unicode-3.0` and `Unicode-DFS-2016`;
   - `MPL-2.0`, only unmodified and used at file level.

   Anything else means stop and ask the maintainer. An approval is recorded in an ADR and as an exception that is scoped to that one package, in `deny.toml` or in the JavaScript checker's configuration.
3. **Never allowed:**
   - GPL, AGPL or LGPL code;
   - `libmysqlclient`;
   - Oracle connectors;
   - OpenSSL or `native-tls`. These are also excluded by R5, because they are system libraries.
4. **Enforcement.**
   - `deny.toml` (written in T0.3):
     - its allowlist is exactly item 2;
     - it bans `openssl`, `openssl-sys`, `openssl-src`, `native-tls`, `mysqlclient-sys` and `libdbus-sys`;
     - it allows only crates.io as a source;
     - it denies yanked crates and unsound crates anywhere in the tree;
     - it reports unmaintained crates that the workspace depends on directly (`unmaintained = "workspace"`, the cargo-deny default). Making this stricter is reconsidered in T1.2, once the real dependency tree is known.
   - The JavaScript license checker uses the same allowlist (T1.2).
   - Both checks fail `pnpm check` and CI.
5. **Copied code:** needs the maintainer's approval, a compatible license, and an entry in `NOTICE`.
6. **Texts from outside sources** (T0.3):
   - `LICENSE` is the Apache License 2.0, verbatim, from GitHub's license API. The bracketed fields in its appendix belong to the official text; they show how to apply the license to a file. The project's own copyright line is in `NOTICE`.
   - `CODE_OF_CONDUCT.md` is Contributor Covenant 2.1, chosen over 3.0 because 2.1 is the most widely adopted version and 3.0 carries a share-alike license. Its source is the official repository, `EthicalSource/contributor_covenant`. Only the contact address was filled in, and the original attribution section is kept. The maintainer may switch to 3.0.
   - The license of the 2.1 text could not be confirmed from a primary source. Its text, its repository's README and its FAQ state no license. The repository's `LICENSE.md` is the Hippocratic License 3.0, and it was not established whether that file covers the code of conduct texts.
7. **Components the spec requires that are neither crates nor npm packages.** These are not dependency licenses in the R2 sense; the open questions about them are listed under "Known conflicts":
   - **WebView2 bootstrapper (Windows):** embedded in the installer (MASTER.md §9.1, `embedBootstrapper`). It is Microsoft software, distributed under Microsoft's terms.
   - **Microsoft C runtime (Windows):** statically linked (§9.1). It comes with the MSVC toolchain, under Microsoft's terms.
   - **WebKitGTK (Linux):** Tauri's webview on Linux. It is a system library, and parts of it are LGPL-licensed. Our code links to it dynamically at run time and contains no LGPL code. Whether the AppImage bundles the WebKitGTK libraries, and therefore redistributes them, is checked in T1.8, which builds the first AppImage.
   - **WKWebView (macOS):** part of the operating system; never redistributed.

## Known conflicts (need a maintainer decision)

| Item | Where it comes from | License (declared, 2026-12-04) | Problem | Options |
|---|---|---|---|---|
| `elkjs` 0.12.2 | MASTER.md §5, ER diagram layout (v1.0, T10.2) | `EPL-2.0 OR GPL-3.0-or-later` | Neither license is in R2. GPL is forbidden outright. | (a) Approve EPL-2.0 for `elkjs` alone, unmodified. (b) Replace it with an allowed layout library, for example `@dagrejs/dagre` 3.1.4 (MIT); this changes §5 through §10.6. (c) Decide at T10.2, when the choice can be tested against "layout handles 200 tables". |
| `webpki-roots` 1.0.12 | Not named in the spec. It is a bundled list of trusted root certificates for rustls. | `CDLA-Permissive-2.0` | Not in R2. | Prefer the operating system's trust store, through `rustls-platform-verifier` (MIT OR Apache-2.0) or `rustls-native-certs` (Apache-2.0 OR ISC OR MIT). Spike T1.6c confirms the feature flags of the chosen crates. If a needed crate cannot avoid `webpki-roots`, stop and ask. From T1.2, `cargo deny` fails if it appears. |
| WebKitGTK inside the AppImage | §9.1, Linux AppImage | LGPL parts | Not our code, but possibly redistributed inside our artifact. | Check the contents of the first AppImage in T1.8, and decide before T1.8 is merged. |
| WebView2 bootstrapper and the static C runtime | §9.1, Windows installer | Microsoft terms | Required by the spec, but outside the R2 list. | Confirm that they are accepted as platform components required by the spec. Mention them in `NOTICE` if their terms require it (not yet reviewed). |

## Update in T1.2 (2026-12-04)

ADR-0009 records what T1.2 decided: the JavaScript license checker, `unmaintained = "all"`, the `target-lexicon` exception in `deny.toml`, the development-only npm exceptions, and Tauri's `dbus` feature being turned off. Those decisions are made there, not here.

## Update in T1.3 (2026-12-04)

- The shadcn/ui component code is MIT-licensed (`LICENSE.md` at commit `9c96bbc1bbcc076aa14f7cf55af1da479220f8bf`, read in T1.3). The four copied files and the MIT text are listed in `NOTICE` (ADR-0010).
- ADR-0010 records the development-only exception for `graceful-fs` (BlueOak-1.0.0), approved by the maintainer.

## Maintainer decisions at Checkpoint A (2026-12-04)

- **`elkjs`:** deferred to T10.2 (option c). Until then, `elkjs` must not be added.
- **`webpki-roots`:** root certificates come from the operating system's trust store. CDLA-Permissive-2.0 stays outside the allowlist. If a needed crate cannot avoid `webpki-roots`, stop and ask.
- **WebView2 bootstrapper and static Microsoft C runtime:** accepted as platform components required by MASTER.md §9.1. Microsoft's terms are reviewed in T1.8, with a `NOTICE` entry if they require one.
- **WebKitGTK inside the AppImage:** no decision yet. T1.8 checks what the AppImage bundles, and the decision is made before T1.8 is merged.
- **Code of conduct:** Contributor Covenant 2.1 is kept.
- **Contributor license agreement:** none. Contributions come in under Apache-2.0 section 5.

## Update in T1.6a (2026-12-04)

- **`webpki-roots`:** spike T1.6a found that `mysql_async` compiles `webpki-roots` in whenever it uses rustls. Asked as required above, the maintainer chose to keep `mysql_async` and allow `CDLA-Permissive-2.0` for `webpki-roots` only (ADR-0004). The task that first adds `mysql_async` adds the exception, scoped to that crate, in `deny.toml`, and a `NOTICE` entry. Root certificates still come from the operating system's trust store; the bundled list is turned off at run time. Every other crate stays bound by the rule above.

## Update in T1.6b (2026-12-04)

- **`@glideapps/glide-data-grid`:** the package is MIT, but spike T1.6b found that 6.0.3 makes `caniuse-lite` (CC-BY-4.0) a production package. It comes through `@linaria/react` 4 and the Babel packages behind it, which are build-time code and are not in the bundle. The JavaScript check counts installed production packages, so 6.0.3 fails it. 6.0.4-alpha24 uses `@linaria/react` 6 and passes. The maintainer chose 6.0.4-alpha24 (ADR-0005), so no new exception is needed, and the `caniuse-lite` exception stays development-only.

## Update in T1.6c (2026-12-05)

- **`webpki-roots`:** spike T1.6c confirmed that it comes only through `mysql_async` on all four targets, and that `cargo deny` licenses pass with the exception from T1.6a. The task that adds `mysql_async` also bans `webpki-roots` with `wrappers = ["mysql_async"]`, so that no other crate can bring it in (ADR-0006). The spike showed the ban failing for a second dependent and passing without one.
- **Credentials:** the app uses `keyring-core` 1.1.0 and the store crates (`windows-native-keyring-store` 1.1.0, `zbus-secret-service-keyring-store` 1.0.1, `apple-native-keyring-store` 1.0.3) instead of the `keyring` wrapper. All are MIT OR Apache-2.0, so no new exception is needed.

## Update in T1.6d (2026-12-05)

- **IPC type generation:** tauri-specta 2.0.0-rc.29, specta 2.0.0-rc.28 and specta-typescript 0.0.15 (all MIT) are chosen (ADR-0007). With them come specta-macros, specta-serde, specta-util and tauri-specta-macros (MIT), `paste` 1.0.15 (MIT OR Apache-2.0) and `Inflector` 0.11.4 (BSD-2-Clause). `cargo deny` licenses pass, so no license exception is needed. `paste` is reported unmaintained (RUSTSEC-2024-0436); ADR-0007 point 2 handles that advisory.
- The versions are release candidates, pinned exactly with the maintainer's approval (ADR-0007 point 1). The survey row below lists the latest stable releases, which are for Tauri 1.

## Update in T1.8 (2026-12-05)

Both platform-component questions above are decided (ADR-0014):
- **WebKitGTK inside the AppImage:** the AppImage that Tauri builds carries 171 libraries from 113 Debian packages, WebKitGTK, GTK, GLib, GStreamer and GnuTLS among them, many under the LGPL. The maintainer decided that releases ship only the .deb and .rpm packages, which depend on the distribution's WebKitGTK and carry none of these libraries ("Faqat .deb va .rpm (Recommended)"). R2 stays as written; no exception is made. MASTER.md §9.1 is to be updated by the maintainer (KI-16).
- **WebView2 bootstrapper and static Microsoft C runtime:** Microsoft's terms allow distributing both with an application and require no attribution; they ask that end users agree to terms that protect Microsoft. The maintainer chose a `NOTICE` section that names both components and their terms, without a license page in the installer ("NOTICE ga yozuv (Recommended)").

## Update in T2.2 (2026-12-12)

ADR-0018 records the test harness:
- `testcontainers` 0.28.0 and the 50 crates that come with it pass the license policy. They are test-only: none is in the app's dependency tree.
- The MySQL and MariaDB server images that the integration tests run are GPL-2.0. Docker pulls and runs them as separate programs during `pnpm check:int`. Nothing from them is in the repository, linked into a crate or shipped, so R5 is not affected (ADR-0018 point 11).

## Update in T2.3 (2026-12-12)

ADR-0019 records the MySQL driver's first task:
- The `CDLA-Permissive-2.0` exception for `webpki-roots` is now in `deny.toml`, as decided in T1.6a. A ban with `wrappers = ["mysql_async"]` keeps every other crate from bringing it in. `NOTICE` carries its license text, which asks for the text to go with the data.
- `mysql_async` comes from an upstream commit, not from crates.io; the maintainer chose this in T2.3. `deny.toml` allows that one git source. It and the 29 crates that its commit adds, such as `x509-parser` and `asn1-rs`, pass the license policy. Of the 43 packages this task adds to `Cargo.lock`, all but two are MIT and/or Apache-2.0: `termcolor` is `Unlicense OR MIT`, used under MIT, and `webpki-roots` has the exception above.
- `rcgen` 0.14.12 (MIT OR Apache-2.0) makes test certificates in the test harness only.

## Update in T2.4 (2026-12-13)

ADR-0020 records the secrets crate. Of the 50 packages it adds to `Cargo.lock`, 40 are MIT and/or Apache-2.0, 9 are MIT (the zbus crates and `endi`, `uds_windows` and `zcheapstr`, which come with them), and one is `noila-secrets` itself (Apache-2.0). No existing version changed, and `cargo deny` licenses, bans and sources pass. There is still no `libdbus`, OpenSSL or native-tls.
- The app does not depend on the driver yet, so nothing changes in the release binary until T2.5.

## Update in T2.5 (2026-12-14)

ADR-0021 records the connection manager. The app now depends on `noila-core`, `noila-driver-mysql` and `noila-secrets`, so the crates of T2.3 and T2.4 are in the release binary from now on. `Cargo.lock` gains four packages and changes no version: `tauri-plugin-dialog` 2.9.0 and `tauri-plugin-fs` 2.8.0 (Apache-2.0 OR MIT), `rfd` 0.18.0 (MIT), and `objc2-uniform-type-identifiers` 0.3.2 (Zlib OR Apache-2.0 OR MIT, used under MIT; macOS only). The npm side gains `@radix-ui/react-context-menu` 2.4.1 (MIT); `components/ui/context-menu.tsx` is adapted from shadcn/ui (MIT) and listed in `NOTICE`. `cargo deny` and the JS license check pass.

## Update in T2.6a (2026-12-14)

ADR-0022 records the SSH tunnels. `crates/ssh` pins `russh` 0.66.1 (Apache-2.0); the survey below looked up 0.65.4. `Cargo.lock` gains 60 packages and changes no version: `russh`, `russh-cryptovec`, `russh-util` and `pageant` (Apache-2.0), and the RustCrypto crates for the ciphers, key exchanges and key formats it uses (Apache-2.0 OR MIT), among them `rsa`, `ssh-key`, `ed25519-dalek`, `p256`, `ml-kem` and `bcrypt-pbkdf`. `curve25519-dalek` and `ed25519-dalek` are BSD-3-Clause. `cargo deny` passes, without a new exception. The app does not depend on the crate until T2.6b. The test SSH server runs OpenSSH (BSD-style licenses) and `socat` (GPL-2.0) from Alpine packages in a container, only during integration tests, as ADR-0018 point 11 says for the database images; nothing from them is in the repository or the app.

## Update in T3.2 (2026-12-16)

- **`@glideapps/glide-data-grid` 6.0.4-alpha24** is added with its peers `lodash` 4.18.1 and `react-responsive-carousel` 3.2.23, all MIT; `marked` stays at the app's 18.4.0 (MIT) for Glide's peer (ADR-0030). The JavaScript check passes with 302 npm packages, 103 of them production (it counted 275 and 54 before). The production packages' licenses are MIT, ISC, Apache-2.0, Apache-2.0 OR MIT and 0BSD; no new exception is needed.

## License survey

These are the licenses declared in registry metadata for the latest stable release of each component in MASTER.md §5, plus the candidates the spikes compare. Looked up on 2026-12-04.

| Rust crate | Version | License | Allowed |
|---|---|---|---|
| tauri | 2.13.0 | Apache-2.0 OR MIT | yes |
| tauri-plugin-updater, -dialog, -log, -process, -opener, -window-state | 2.14.1, 2.9.0, 2.10.2, 2.4.0, 2.7.3, 2.5.1 | Apache-2.0 OR MIT | yes |
| tokio | 1.54.1 | MIT | yes |
| mysql_async | 0.37.1 | MIT OR Apache-2.0 | yes |
| sqlx (spike candidate) | 0.9.1 | MIT OR Apache-2.0 | yes |
| tokio-postgres | 0.7.19 | MIT OR Apache-2.0 | yes |
| deadpool-postgres | 0.15.0 | MIT OR Apache-2.0 | yes |
| rustls | 0.23.48 | Apache-2.0 OR ISC OR MIT | yes |
| ring | 0.17.14 | Apache-2.0 AND ISC | yes (both are allowed) |
| aws-lc-rs (not preferred) | 1.19.0 | ISC AND (Apache-2.0 OR ISC) | yes |
| rustls-platform-verifier | 0.7.1 | MIT OR Apache-2.0 | yes |
| rustls-native-certs | 0.8.5 | Apache-2.0 OR ISC OR MIT | yes |
| webpki-roots | 1.0.12 | CDLA-Permissive-2.0 | **no** |
| rusqlite | 0.43.0 | MIT | yes |
| libsqlite3-sys | 0.40.0 | MIT | yes |
| sqlparser | 0.64.0 | Apache-2.0 | yes |
| russh | 0.65.4 | Apache-2.0 | yes |
| keyring | 4.2.0 | MIT OR Apache-2.0 | yes |
| argon2 | 0.6.0 | MIT OR Apache-2.0 | yes |
| chacha20poly1305 | 0.11.0 | Apache-2.0 OR MIT | yes |
| reqwest | 0.13.5 | MIT OR Apache-2.0 | yes |
| genai (T5.1 candidate) | 0.7.7 | MIT OR Apache-2.0 | yes |
| specta / tauri-specta (latest stable) | 1.0.5 / 1.0.2 | MIT | yes |
| ts-rs | 12.0.1 | MIT | yes |
| testcontainers | 0.28.0 | MIT OR Apache-2.0 | yes |
| tracing, tracing-subscriber, tracing-appender | 0.1.44, 0.3.23, 0.2.5 | MIT | yes |
| thiserror | 2.0.21 | MIT OR Apache-2.0 | yes |
| async-trait | 0.1.92 | MIT OR Apache-2.0 | yes |
| tauri-driver (WebDriver test tool, not shipped) | 2.2.0 | Apache-2.0 OR MIT | yes |

| npm package | Version | License | Allowed |
|---|---|---|---|
| react, react-dom | 19.3.1 | MIT | yes |
| typescript | 7.0.2 | Apache-2.0 | yes |
| vite | 8.4.1 | MIT | yes |
| @tauri-apps/api, @tauri-apps/cli | 2.13.0 | Apache-2.0 OR MIT | yes |
| tailwindcss | 4.3.5 | MIT | yes |
| @radix-ui/react-dialog (sample of Radix, used by shadcn/ui) | 1.3.1 | MIT | yes |
| lucide-react | 1.87.0 | ISC | yes |
| zustand | 5.1.0 | MIT | yes |
| @tanstack/react-query | 5.108.4 | MIT | yes |
| i18next, react-i18next | 27.2.10, 18.0.3 | MIT | yes |
| @glideapps/glide-data-grid | 6.0.3 | MIT | yes |
| @tanstack/react-table, @tanstack/react-virtual | 9.3.1, 3.14.32 | MIT | yes |
| codemirror, @codemirror/lang-sql | 6.0.2, 6.10.0 | MIT | yes |
| @xyflow/react | 13.0.3 | MIT | yes |
| elkjs | 0.12.2 | EPL-2.0 OR GPL-3.0-or-later | **no** |
| @dagrejs/dagre (possible replacement) | 3.1.4 | MIT | yes |
| vitest, @testing-library/react | 5.1.2, 16.3.3 | MIT | yes |
| eslint, prettier | 10.16.0, 3.10.2 | MIT | yes |

The release action `tauri-apps/tauri-action` runs in CI and is not shipped. Its repository license is MIT; latest release `action-v1.0.0` (2026-06-29).

shadcn/ui is not an npm dependency: its components are copied into the source tree by its CLI. The license of the copied code is checked in T1.3, when the first component is added; it needs a `NOTICE` entry under item 5.

## Consequences

- Every dependency added from T1.1 onward passes `cargo deny` or the JavaScript checker, or the task stops for a maintainer decision.
- The ER diagram task (T10.2) cannot use `elkjs` as the spec names it until the conflict above is resolved.
- Root certificate handling must avoid `webpki-roots`, unless the maintainer approves its license.
- Linux distribution needs a decision about WebKitGTK before the release pipeline (T1.8) is merged.

## What was verified, and what was not

- Verified on 2026-12-04, in the agent session:
  - the declared licenses of the latest stable releases in the tables above, from the crates.io API and the npm registry (`npm view`), and the repository license of `tauri-apps/tauri-action`, from the GitHub API;
  - that `deny.toml` parses, and that every key in it is in the cargo-deny 0.22 configuration reference (T0.3);
  - the Contributor Covenant license statements described in item 6.
- Not verified:
  - Declared metadata can differ from the actual license files; the license files were not read.
  - Transitive dependencies were not surveyed, because there is no lock file yet. `cargo deny` and the JavaScript checker do this from T1.2.
  - The JavaScript checker has not been chosen.
  - Microsoft's terms for WebView2 and the C runtime were not reviewed.
  - The license of the shadcn/ui component code was not checked.
  - The contents of a Tauri AppImage were not checked.
