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

## Decision

**Workflow `Release`** (`.github/workflows/release.yml`)
- Triggers: a pushed `v*` tag, and pull requests that change the workflow, the composite action, the release scripts, `docs/runtime-deps.md`, `apps/desktop/src-tauri/`, the Cargo manifests or the toolchain file.
- `permissions: contents: read` for the workflow. Only the three release jobs get `contents: write`.
- Jobs for a tag:
  1. `draft release` (`ubuntu-22.04`): `scripts/release-info.mjs` checks the version and the tag and writes the release notes; then the job creates the draft release with the title "Noila <version>" (marked as a pre-release when the version has a pre-release part). A re-run reuses the draft of its first attempt. A published release with the tag stops the run.
  2. `bundle (<os>)` on `windows-latest`, `ubuntu-22.04` and `macos-latest`, in the environment `release`: builds, signs and uploads with tauri-action, then runs the gate. macOS builds `universal-apple-darwin`.
  3. `checksums` (`ubuntu-22.04`): downloads the draft's assets; `scripts/release-assets.mjs` checks that `latest.json` has the version, and a signature and a URL to an asset of this release for `windows-x86_64`, `linux-x86_64`, `darwin-x86_64` and `darwin-aarch64`; then the job attaches `SHA256SUMS.txt`. Each build job updates `latest.json` in turn, so this check catches a platform lost when two jobs finish at once.
- Jobs for a pull request: `dry run (<os>)` on the same three platforms, with `contents: read`: the version check, then the same build with `--no-sign`, the gate, and the installers as workflow artifacts.
- The platform list is written once, as a YAML anchor shared by `bundle` and `dry run`.

**Composite action `bundle`** (`.github/actions/bundle/action.yml`)
- On Linux: `libwebkit2gtk-4.1-dev`, `librsvg2-dev` and `patchelf`, the build dependencies from tauri-action's example without the tray library, which Noila does not use.
- Rust from `rust-toolchain.toml`, plus the macOS targets; Node.js and pnpm as in CI (ADR-0013).
- `tauri-apps/tauri-action` 1.0.0, pinned by SHA (ADR-0001 row), with `projectPath: apps/desktop`. The signing secrets are set only on this step.
- Then `node scripts/runtime-deps.mjs`, which also writes its table to the job summary.

**Bundle configuration** (`apps/desktop/src-tauri/tauri.conf.json`)
- `bundle.active: true`; targets `nsis`, `appimage`, `deb`, `rpm`, `app` and `dmg` (each platform builds its own).
- Windows: `webviewInstallMode: embedBootstrapper`, NSIS `installMode: currentUser`. The Visual C++ runtime stays statically linked (`staticVCRuntime` keeps its default).
- `createUpdaterArtifacts: true`; `plugins.updater.pubkey` holds the public key from `CLAUDE.md` (minisign key ID `534ADD5776746771`), and `plugins.updater.endpoints` the endpoint from ADR-0003. The plugin itself is added in T1.9.
- Metadata: publisher "Erkin Pardayev" and copyright "Copyright 2026 Erkin Pardayev", as in `NOTICE`; license `Apache-2.0`; homepage the repository; category `DeveloperTool`; Debian section `database`.
- `tauri::generate_context!` writes the plugin configuration as `serde_json` values, so `serde_json` moves from the app's development dependencies to its dependencies. It was already in the tree through Tauri.

**Runtime-dependency gate** (`scripts/runtime-deps.mjs`, `scripts/lib/runtime-deps.mjs`, `docs/runtime-deps.md`)
- Reads the binary's direct dependencies with the platform tool, and fails on any library that the platform's table in `docs/runtime-deps.md` does not list, or when the tool reports none. Windows compares DLL names without regard to case. Listed libraries that the binary does not use are reported, not failed.
- `dumpbin.exe` is found with `vswhere`, as Rust's MSVC linker detection finds the linker.

## Consequences

- A release run needs one approval from the maintainer. After the approval, the signing key is in the environment of the whole `tauri build`, so dependency build scripts and the frontend build run next to it. That is how Tauri signs. The pinned lock files, `cargo deny`, the license checks and the protected environment limit what runs there.
- If the gate fails after tauri-action uploaded, the draft keeps the uploaded files without `SHA256SUMS.txt`, and the run is red. The maintainer deletes the draft, the cause is fixed in a pull request, and a new tag is pushed.
- Dry runs add a non-required check of 15 to 25 minutes to pull requests that touch the build. Their installers are unsigned and are not release artifacts.
- `pnpm tauri build` now builds installers and needs `--no-sign` without the key (`CLAUDE.md`, `CONTRIBUTING.md`). On Windows it downloads the NSIS tools and Microsoft's WebView2 bootstrapper at build time.
- A rename of a job, of a platform key in `latest.json`, or of the binary needs the workflow, the scripts and their tests changed together.
