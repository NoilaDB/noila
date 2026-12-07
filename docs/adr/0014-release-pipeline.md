# ADR-0014: Release pipeline: installers, signatures, draft release, runtime-dependency gate
- Status: accepted
- Date: 2026-12-05

## Context

T1.8 builds the release pipeline (MASTER.md §13): a tag-triggered `tauri-action` workflow that produces the §9.1 artifacts, the updater signatures, `latest.json`, checksums and a draft release, and a runtime-dependency gate with `docs/runtime-deps.md`. The acceptance criteria are a draft with all artifacts from a test pre-release tag that the maintainer pushes, and the gate's output attached to the pull request.

Rules that apply:
- §9.1: per-user NSIS installer with the embedded WebView2 bootstrapper; AppImage, .deb and .rpm built on `ubuntu-22.04`; a universal .dmg, best effort and unsigned; the gate lists the binary's dynamic dependencies and fails on anything outside the allowlist.
- §9.2: `bundle.createUpdaterArtifacts: true`; the public key in `tauri.conf.json`; the private key only in the `release` environment's secrets and the maintainer's backup.
- §9.3: a DRAFT release whose body is the version's `CHANGELOG.md` section; actions pinned by SHA; minimal permissions; the signing job in a protected environment; SHA256 checksums attached.
- ADR-0003: the release process, the `release` environment (Checkpoint B: only `v*` tags, the maintainer approves each run, no administrator bypass).
- ADR-0002 left two questions for T1.8: Microsoft's terms for the WebView2 bootstrapper and the static C runtime, and whether the AppImage redistributes WebKitGTK.

The maintainer chose in a question dialog on 2026-12-05, after the second dry run:
1. "Faqat .deb va .rpm (Recommended)": releases ship the .deb and .rpm packages and no AppImage, so no LGPL library is redistributed. This departs from MASTER.md §9.1, which names the AppImage as the primary Linux artifact; the maintainer updates §9.1 under §10.6. Dry runs keep building the AppImage and reporting what it carries;
2. "NOTICE ga yozuv (Recommended)": `NOTICE` names the two Microsoft components and their terms; the installer gets no license page;
3. "Sen o'chir (Recommended)": after the test pre-release is recorded, the agent deletes its draft release, its tag and its branch.

## Options considered

**Creating the draft release**
- **One job creates the draft before the builds (chosen).** The build jobs upload to it by its ID. tauri-action's documentation recommends this for build matrices.
- **Each build job creates or finds the release by its tag.** Rejected: the three jobs start together, and GitHub's API does not find drafts by tag, so two jobs can each create a draft.

**Where the maintainer approves**
- **Only the build jobs run in the environment `release` (chosen).** They are the only jobs that receive the signing secrets. The maintainer approves once per run: GitHub asks again for each later job that uses the environment.
- **Every job that writes to the release runs in the environment.** Rejected: three approvals per run, with no gain. The draft job and the checksum job use only the workflow's own token, on a draft that nobody else can see.

**When the gate runs**
- **After tauri-action has built and uploaded, in the same job (chosen).** tauri-action builds and uploads in one step. If the gate fails, the job and the run fail, the checksum job does not run, and the draft has no `SHA256SUMS.txt`. The maintainer publishes only after a green run.
- **Build twice, gate before upload.** Rejected: twice the build time on every platform.

**The gate's tools**
- Windows `dumpbin /dependents` and macOS `otool -L`, as §9.1 names them. Both list the libraries that the binary asks for directly.
- **Linux: the `NEEDED` entries of `readelf --dynamic` (chosen), not `ldd`.** `ldd` also lists the dependencies of every system library, WebKitGTK's included. That list is long, changes with the runner image, and is not what the binary asks for. The `NEEDED` list is what Noila's own build decides, which matches what the other two tools report.

**Signing outside a release**
- **`createUpdaterArtifacts: true` in `tauri.conf.json`, and `--no-sign` for local builds and dry runs (chosen).** Tauri 2.13 has the flag, so local builds need no key. Without the flag, `pnpm tauri build` stops after bundling with "A public key has been found, but no private key".
- **A release-only configuration file that turns the updater artifacts on.** Rejected: one more file, and builds without it would make different bundles.

**Testing the pipeline before a tag**
- **A dry run on pull requests that change the pipeline or the build (chosen).** It builds the installers on all three platforms without signing, without secrets and without a release, runs the gate, and keeps the installers as workflow artifacts. It is not a required check, because it runs only for some pull requests: a required check that does not report blocks merging (ADR-0013).
- **Only on tags.** Rejected: every fix would need a new tag from the maintainer.
- **On every pull request.** Rejected: 15 to 25 more minutes of builds for changes that cannot affect the installers.

**Version and tag**
- **The files are the source of truth, and the tag must match (chosen).** `scripts/release-info.mjs` checks that the Cargo workspace, `Cargo.lock`, `tauri.conf.json` and both `package.json` files state one version, and that the tag is `v` followed by it. A version with a pre-release part becomes a GitHub pre-release.
- **Take the version from the tag.** Rejected: the version is set by `pnpm release:prepare` (ADR-0003, T1.10) and reviewed in its pull request.

**Caching**
- **No build cache in release runs (chosen).** Release binaries are built from a clean state, so a cache entry cannot change what is signed. The cost is a full build, 10 to 25 minutes per platform.

**Linux packages** (maintainer's choice 1)
- What the AppImage carries, from the dry-run report: 171 libraries from 113 Debian packages of `ubuntu-22.04`. Among them are WebKitGTK and JavaScriptCore, GTK 3, GLib, GStreamer, libsoup, GnuTLS, libgcrypt, libsecret and libsystemd (LGPL); nettle, libidn2 and libunistring (LGPL-3 or GPL-2, either); and libdbus. The .deb depends only on `libwebkit2gtk-4.1-0` and `libgtk-3-0`, and carries none of them.
- **The .deb and the .rpm only (chosen).** Nothing under the LGPL is redistributed, and R2 stays as written. Linux users need a distribution that provides WebKitGTK 4.1 (KI-16).
- **The AppImage as well, with a list of its packages, versions, licenses and source links in every release.** Not chosen: it needs an R2 exception and a way to meet the LGPL's source requirements for over a hundred packages.
- **Decide later.** Not chosen: ADR-0002 asked for the decision before T1.8 is merged.

**Tauri's GStreamer plugin in the Linux packages** (decided by the agent, 2026-12-07)
- Found in the dry run's .deb: besides `usr/bin/noila`, the icons and the desktop file, it installs `usr/lib/Noila/gstreamer-1.0/libgsttauriasset.so` (194,696 bytes). The Tauri CLI 2.13.0 bundler adds this file to every .deb and .rpm for x86_64 and aarch64, with no setting to turn it off: it downloads the prebuilt plugin from the release `gst-plugin-tauri-v0.0.2` of `tauri-apps/tauri-gstreamer-plugin` and checks it against a SHA-256 pinned in the bundler (`crates/tauri-bundler/src/bundle/linux/gst_plugin.rs`, `debian.rs`, `rpm.rs` at the tag `tauri-cli-v2.13.0`). The plugin plays `<audio>` and `<video>` from `asset://` URLs and reads files without the asset protocol's scope. Its license is Apache-2.0 or MIT, which R2 allows.
- The Tauri runtime points GStreamer at that directory only when the app has the `protocol-asset` Cargo feature (`tauri` 2.13.0, `src/app.rs`). Noila does not enable it, so GStreamer never loads the file. It is inert, and its scope bypass does not apply.
- **Keep the file and record it (chosen).** It is unused, small and permissively licensed. It is reversible: a later release can drop it.
- **Remove it from the packages after the build.** Not chosen: tauri-action builds, signs and uploads in one step, so this means building the packages without tauri-action, repacking them, signing them again and uploading them with our own code.
- **Ask Tauri for a setting that leaves the plugin out.** Possible later, with the maintainer's agreement, since it is a public request.

**Microsoft's terms** (maintainer's choice 2)
- Read on 2026-12-05: the Microsoft Software License Terms for the Microsoft Edge WebView2 Runtime, section 2, allow distributing the bootstrapper with an application. They require the developer to obtain it from Microsoft, to have distributors and external end users "agree to terms that protect it and Microsoft" at least as much as Microsoft's terms (2(b)(ii)), to indemnify Microsoft, and not to subject it to a license that requires source disclosure. Section 9 requires a notice when SmartScreen stays on. No attribution is required. A research agent read the Visual Studio 2022 and 2026 license terms ("Distributable Code"; `windows-latest` has Visual Studio 2026): they have the same end-user condition and no attribution clause, and the static runtime libraries are not on Microsoft's list of distributable files, a point that Microsoft's documentation leaves open. Those pages were not read a second time.
- **A section in `NOTICE` that names both components and their terms (chosen).** It tells users that these parts are Microsoft software under Microsoft's terms, not under Apache-2.0. Most open-source projects that ship them add nothing.
- **A license page in the installer that users accept.** Not chosen: one more step for every user.
- **Nothing beyond this record.** Not chosen.

## Decision

**Workflow `Release`** (`.github/workflows/release.yml`)
- Triggers: a pushed `v*` tag, and pull requests that change the workflow, the composite action, the release scripts, `docs/runtime-deps.md`, `apps/desktop/src-tauri/`, the Cargo manifests or the toolchain file.
- `permissions: contents: read` for the workflow. Only the three release jobs get `contents: write`.
- Jobs for a tag:
  1. `draft release` (`ubuntu-22.04`): `scripts/release-info.mjs` checks the version and the tag and writes the release notes; then the job checks that the tag exists and creates the draft release through the REST API, with the title "Noila <version>" (marked as a pre-release when the version has a pre-release part), taking its ID from the response. The release list does not show a new draft at once, so looking it up after creating it can fail (the first test run did). A re-run reuses the draft of its first attempt. A published release with the tag stops the run.
  2. `bundle (<os>)` on `windows-latest`, `ubuntu-22.04` and `macos-latest`, in the environment `release`: builds, signs and uploads with tauri-action, then runs the gate. macOS builds `universal-apple-darwin`.
  3. `checksums` (`ubuntu-22.04`): lists the draft's assets with their IDs and downloads them; `scripts/release-assets.mjs` checks that `latest.json` has the version and, for `windows-x86_64`, `linux-x86_64`, `linux-x86_64-deb`, `linux-x86_64-rpm`, `darwin-x86_64` and `darwin-aarch64`, a URL that resolves to an asset of this release and a signature equal to that asset's `.sig` file; then the job attaches `SHA256SUMS.txt`. tauri-action 1.0.0 writes REST API asset URLs (`https://api.github.com/repos/<owner>/<name>/releases/assets/<id>`), not download URLs: an asset ID stays the same when the draft is published, while a draft's download URL contains a temporary `untagged-…` name. The updater plugin downloads with `Accept: application/octet-stream`, for which GitHub's API returns the file (read in `plugins/updater/src/updater.rs` of `tauri-apps/plugins-workspace`). Download URLs under the release's tag are accepted too. Each build job updates `latest.json` in turn, so this check catches a platform lost when two jobs finish at once. Without an AppImage, tauri-action 1.0.0 gives the generic `linux-x86_64` entry to the first Linux signature it finds (read in its source).
- Jobs for a pull request: `dry run (<os>)` on the same three platforms, with `contents: read`: the version check, then the same build with `--no-sign`, the gate, and the installers as workflow artifacts. The Linux dry run adds `--bundles deb,rpm,appimage`, so the AppImage report keeps running.
- The platform list is written once, as a YAML anchor shared by `bundle` and `dry run`.

**Composite action `bundle`** (`.github/actions/bundle/action.yml`)
- On Linux: `libwebkit2gtk-4.1-dev`, `librsvg2-dev` and `patchelf`, the build dependencies from tauri-action's example without the tray library, which Noila does not use.
- Rust from `rust-toolchain.toml`, plus the macOS targets; Node.js and pnpm as in CI (ADR-0013).
- `tauri-apps/tauri-action` 1.0.0, pinned by SHA (ADR-0001 row), with `projectPath: apps/desktop`. The signing secrets are set only on this step.
- On Linux, an informational step that never fails: the `Depends` field of the .deb and, when an AppImage was built, its libraries with the Debian package of each (the first match of `dpkg -S`), in the log and the job summary.
- Then `node scripts/runtime-deps.mjs`, which also writes its table to the job summary.

**Bundle configuration** (`apps/desktop/src-tauri/tauri.conf.json`)
- `bundle.active: true`; targets `nsis`, `deb`, `rpm`, `app` and `dmg` (each platform builds its own). No `appimage` (maintainer's choice 1).
- Windows: `webviewInstallMode: embedBootstrapper`, NSIS `installMode: currentUser`. The Visual C++ runtime stays statically linked (`staticVCRuntime` keeps its default).
- `createUpdaterArtifacts: true`; `plugins.updater.pubkey` holds the public key from `CLAUDE.md` (minisign key ID `534ADD5776746771`), and `plugins.updater.endpoints` the endpoint from ADR-0003. The plugin itself is added in T1.9.
- Metadata: publisher "Erkin Pardayev" and copyright "Copyright 2026 Erkin Pardayev", as in `NOTICE`; license `Apache-2.0`; homepage the repository; category `DeveloperTool`; Debian section `database`.
- The .deb and the .rpm also contain Tauri's GStreamer plugin, which the bundler adds and Noila does not load (see "Tauri's GStreamer plugin" above, KI-17). The app does not enable `protocol-asset`; enabling it later makes the plugin active and needs a review of its scope bypass.
- `tauri::generate_context!` writes the plugin configuration as `serde_json` values, so `serde_json` moves from the app's development dependencies to its dependencies. It was already in the tree through Tauri.

**Runtime-dependency gate** (`scripts/runtime-deps.mjs`, `scripts/lib/runtime-deps.mjs`, `docs/runtime-deps.md`)
- Reads the binary's direct dependencies with the platform tool, and fails on any library that the platform's table in `docs/runtime-deps.md` does not list, or when the tool reports none. Windows compares DLL names without regard to case. Listed libraries that the binary does not use are reported, not failed.
- `dumpbin.exe` is found with `vswhere`, as Rust's MSVC linker detection finds the linker.

**Notices** (maintainer's choice 2)
- `NOTICE` has a section "Microsoft components in the Windows release" for the WebView2 bootstrapper and the statically linked Visual C++ runtime, with links to their terms.

## Consequences

- A release run needs one approval from the maintainer. After the approval, the signing key is in the environment of the whole `tauri build`, so dependency build scripts and the frontend build run next to it. That is how Tauri signs. The pinned lock files, `cargo deny`, the license checks and the protected environment limit what runs there.
- In-app updates download through `api.github.com`, which allows 60 unauthenticated requests per hour per IP address; many installations behind one address could hit that limit. The `notes` field of `latest.json` is empty, because tauri-action does not get the release notes. T1.9 checks both with the updater.
- If the gate fails after tauri-action uploaded, the draft keeps the uploaded files without `SHA256SUMS.txt`, and the run is red. The maintainer deletes the draft, the cause is fixed in a pull request, and a new tag is pushed.
- Dry runs add a non-required check of 15 to 25 minutes to pull requests that touch the build. Their installers are unsigned and are not release artifacts.
- `pnpm tauri build` now builds installers and needs `--no-sign` without the key (`CLAUDE.md`, `CONTRIBUTING.md`). On Windows it downloads the NSIS tools and Microsoft's WebView2 bootstrapper at build time.
- A rename of a job, of a platform key in `latest.json`, or of the binary needs the workflow, the scripts and their tests changed together.
- On Linux, in-app updates depend on the .deb and .rpm packages, not on the AppImage that ADR-0003 expected. Whether the updater can install them is checked in T1.9 (KI-15). Users of other distributions have no package until an AppImage or another format is decided (KI-16).
- MASTER.md §9.1 and ADR-0003 still name the AppImage. The maintainer updates §9.1 (§10.6); ADR-0003 points here.
- wry 0.58.2 starts WebView2 with `msSmartScreenProtection` turned off unless an app sets its own browser arguments (read in its source). Noila sets none. The WebView2 Runtime terms (section 9) require a notice to users when SmartScreen stays on, so setting `additionalBrowserArgs` later must keep that flag.

## What was verified, and what was not

Verified on 2026-12-05:
- Locally, on Windows 11:
  - `pnpm check` passes, with tests for the version, tag, release-notes, `latest.json`, checksum and gate logic in `scripts/lib/release-info.test.mjs` and `scripts/lib/runtime-deps.test.mjs`;
  - `pnpm tauri build --no-bundle` builds; `node scripts/runtime-deps.mjs` passes on `noila.exe` with 26 DLLs, none of them `VCRUNTIME140.dll` or `WebView2Loader.dll`; the same script fails with exit code 1 on `notepad.exe`, whose DLLs are not listed;
  - `node scripts/release-info.mjs` passes on version 0.0.0 in six places, and fails on the tag `v0.0.1` ("does not match the version 0.0.0") and on `v0.0.0` without a CHANGELOG section;
  - `node scripts/release-assets.mjs` on a folder of sample files writes a `SHA256SUMS.txt` that `sha256sum --check` accepts, and fails when the version or the tag does not match `latest.json`.
- Read in the Tauri CLI 2.13.0 source, not run: `--no-sign` skips the updater signatures; without it and without `TAURI_SIGNING_PRIVATE_KEY`, bundling ends with the error quoted above; the NSIS bundler puts only build metadata, not the pre-release part, into `VIProductVersion`; the .rpm bundler converts a pre-release version into a form RPM accepts.
- First dry run (pull request #10, run 47491803423, commit 453c1ed):
  - `windows-latest`: passed in 5 minutes 14 seconds. The NSIS installer is 4.88 MiB, with the WebView2 bootstrapper downloaded from `go.microsoft.com` at build time. The gate passed with the same 26 DLLs as the local build;
  - `ubuntu-22.04`: the AppImage, the .deb and the .rpm were built; the gate failed as expected, on 14 libraries, because the Linux list was still empty;
  - `macos-latest`: the universal `Noila.app`, `Noila_0.0.0_universal.dmg` (9.18 MiB) and the updater archive `Noila.app.tar.gz` (9.44 MiB) were built, and `otool -L` covered both architectures; the gate failed as expected, on 14 system libraries, because the macOS list was still empty;
  - the two lists in `docs/runtime-deps.md` were written from that output, and both pass when the tool output in the logs is checked against them.
- Second dry run (run 47494213655, commit 8a0119a): all three jobs passed. `windows-latest` in 3 minutes 40 seconds, `ubuntu-22.04` in 5 minutes 41 seconds, `macos-latest` in 6 minutes 54 seconds. The Linux report: the .deb `Depends: libwebkit2gtk-4.1-0, libgtk-3-0`; the AppImage, 80 MB, carries 171 libraries from 113 Debian packages (the basis of maintainer's choice 1).
- Third dry run (run 47499199478, commit b356a5d, after the maintainer's choices): all three jobs passed, `windows-latest` in 6 minutes 12 seconds, `ubuntu-22.04` in 5 minutes 41 seconds, `macos-latest` in 3 minutes 5 seconds. The Linux dry run built the .deb, the .rpm and, for its report only, the AppImage (171 libraries).
- First test pre-release, `v0.0.1-test.1` on commit 2f0e784 of the branch `chore/T1.8-test-release` (run 47519218943). The agent pushed the tag at the maintainer's request on 2026-12-05; the maintainer approved the environment for each attempt.
  - Attempt 1: the draft job created the draft, then failed with "No draft release found", because the release list did not show the new draft yet. Fixed in 1153f65: the ID now comes from the create response, checked once against the repository with a temporary draft that was deleted. Attempt 2, re-run from the maintainer's account, reused the draft.
  - Attempts 2 and 3: all three bundle jobs built their installers, then `tauri build` stopped with "incorrect updater private key password". The maintainer's local key signs with its password (signature key ID `534ADD5776746771`); the environment's secrets had not been updated since 2026-12-05. The maintainer set both secrets again on 2026-12-07 with `gh secret set`, from the local key file and a password checked against it.
  - Attempt 4: all three bundle jobs passed, signed and uploaded (Windows 6 minutes 2 seconds, Ubuntu 3 minutes 20 seconds, macOS 6 minutes 26 seconds). The gate passed on each signed binary: 26 DLLs on Windows, 14 libraries on Linux, 14 on macOS for both architectures. The draft has 10 assets: the NSIS installer, the .deb, the .rpm and the macOS updater archive, each with its `.sig`, the universal .dmg and `latest.json`. The .rpm is `Noila-0.0.1-test.1-1.x86_64.rpm`.
  - The checksum job failed: `scripts/release-assets.mjs` expected download URLs under the tag, and `latest.json` has REST API asset URLs. The check now resolves asset IDs through the asset list and compares each signature with the asset's `.sig` file.
  - Checked locally on the downloaded assets: all four `.sig` files verify against the public key in `tauri.conf.json` (Ed25519 over the BLAKE2b-512 hash of the file, as minisign does), and each trusted comment names the file and `version:0.0.1-test.1`; the 11 entries of `latest.json` resolve to the asset of their platform; the new `release-assets.mjs` passes and writes a `SHA256SUMS.txt` that `sha256sum --check` accepts; with the .rpm entry given the .deb's signature it fails.
- Second test pre-release, `v0.0.1-test.2` on commit ed0ce9f of the branch `chore/T1.8-test-release-2`, on top of both fixes (run 47797530419, 2026-12-07). The agent pushed the branch and the tag at the maintainer's request ("Sen push qil"); the maintainer approved the environment once. This run meets the acceptance criterion:
  - every job passed: `draft release` created draft 472107961 on its first attempt ("Created draft release 472107961"), marked as a pre-release, with the CHANGELOG section as its body; `bundle` on Windows in 6 minutes 9 seconds, Ubuntu 4 minutes 1 second, macOS 6 minutes 52 seconds; `checksums` in 19 seconds;
  - the gate passed on each signed binary (26, 14 and 14 libraries); its output is attached to pull request #10 as a comment;
  - the draft has 11 assets: `Noila_0.0.1-test.2_x64-setup.exe` (4.89 MiB), `Noila_0.0.1-test.2_amd64.deb` (5.08 MiB), `Noila-0.0.1-test.2-1.x86_64.rpm` (5.08 MiB) and `Noila_0.0.1-test.2_universal.app.tar.gz` (9.45 MiB), each with its `.sig`; `Noila_0.0.1-test.2_universal.dmg` (9.19 MiB); `latest.json`; `SHA256SUMS.txt`;
  - checked locally on the downloaded assets: `sha256sum --check SHA256SUMS.txt` passes for all 10 files; all four signatures verify against the public key, each bound to its file and `version:0.0.1-test.2`; the 11 entries of `latest.json` resolve to the asset of their platform; its `notes` field is empty.
- After the evidence was recorded, the agent deleted both test draft releases (470299346 and 472107961), the tags `v0.0.1-test.1` and `v0.0.1-test.2`, and the branches `chore/T1.8-test-release` and `chore/T1.8-test-release-2`, on GitHub and locally (maintainer's choice 3). Read back on 2026-12-07: the repository has no releases, and no test tag or branch remains.
- Read in the tauri-action 1.0.0 source, not run: without an AppImage signature, the generic `linux-x86_64` entry of `latest.json` goes to the first Linux signature, and every signature also gets a `linux-x86_64-<bundle>` entry.
- The WebView2 Runtime terms were read on Microsoft's page by a second agent (sections 2, 3 and 9); the SmartScreen flag was read in wry 0.58.2 (`src/webview2/mod.rs`).

## Update in T1.9 (2026-12-07)

The two points left for T1.9 in the consequences above are settled in ADR-0015:
- **`notes` in `latest.json`**: the draft job passes the version's `CHANGELOG.md` section to the build jobs, which give it to tauri-action as `releaseBody`; `scripts/release-assets.mjs` takes the notes with `--notes` and fails if `notes` is empty or different. Not run yet: only a tag run exercises it.
- **API asset URLs**: kept. Only the download of an update uses `api.github.com`, once per install; the check reads `releases/latest/download/latest.json`, which is not an API request.
- **.deb and .rpm**: the updater plugin installs both (ADR-0003, update in T1.9); not tested on Linux yet (KI-15).
