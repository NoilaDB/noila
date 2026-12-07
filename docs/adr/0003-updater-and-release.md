# ADR-0003: Updater and release process
- Status: accepted (Checkpoint A, 2026-12-04)
- Date: 2026-12-04

## Context

Users install one artifact per operating system (MASTER.md R5, §9.1) and receive updates inside the app (§9.2). The app may contact only the databases and AI endpoints the user configured, plus the GitHub update endpoint (R6). Updates must be impossible to forge, and releases must be reproducible from a tag.

The maintainer is a single person. Agents prepare releases, but never publish them (§10.3, Checkpoint D).

## Options considered

**Where updates come from**
- **GitHub Releases with a static `latest.json` manifest** (chosen by §9.2): no server to operate, and already the one update host R6 allows.
- **An own update server**: rejected. It adds infrastructure and a second network destination, which R6 does not allow.
- **OS package managers only** (winget, Flathub, Homebrew): not instead of the in-app updater. They could be added later as extra channels, through an ADR.

**How updates are applied**
- **Install only after the user clicks** (chosen by §9.2).
- **Silent automatic install**: rejected. The user decides when the app restarts, which may be in the middle of a transaction.
- **Delta updates and automatic rollback**: not supported. A bad release is fixed by a new patch release, and old installers stay available (§9.2).

**Windows installer**
- **NSIS, per-user** (chosen by §9.1): installs without administrator rights.
- **MSI**: not chosen.

**Release trigger**
- **A `v*` tag builds a DRAFT release; the maintainer publishes it after a smoke test** (chosen by §9.3).
- **Publish automatically on tag**: rejected. No release reaches users before a human has tested it.

## Decision

**Updater** (`tauri-plugin-updater`, wired in T1.8 and T1.9)
- Endpoint: `https://github.com/noiladb/noila/releases/latest/download/latest.json` (constants in `CLAUDE.md`).
  - GitHub resolves `releases/latest` to the most recent published release, never to a draft or a pre-release. So a draft cannot reach users until the maintainer publishes it.
  - The verification of this behavior is part of Checkpoint C.
- `bundle.createUpdaterArtifacts: true`: the build produces the update artifacts and their signatures.
- `latest.json` itself is not signed; the signatures it lists cover the artifacts. The app therefore treats the manifest, including the release notes, as untrusted input. Nothing is installed without a valid artifact signature.
- **Signing keys** (the value awaits Checkpoint B):
  - The public key is stored in `tauri.conf.json`.
  - The maintainer generates the key pair with `pnpm tauri signer generate` at Checkpoint B.
  - The private key and its password exist only in the maintainer's offline backup and in the GitHub Secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
  - Agents never see the private key and never write it to the repository (R6).
- **Behavior in the app** (T1.9):
  - The app checks shortly after startup and once a day; the user can turn the automatic check off.
  - A "Check for updates" action is available at any time.
  - The update dialog shows the version, the date and the release notes, rendered from Markdown with no raw HTML; links open in the system browser.
  - Installation starts only after the user clicks.
  - A failed signature check aborts the update and is logged.
- **Linux:** the AppImage is the format the updater can replace. Whether installs from the .deb and .rpm packages can update themselves is checked in T1.8 and T1.9; if they cannot, README says that they update through a new package.

**Release pipeline** (the workflow is built in T1.8; the `release:prepare` script in T1.10)
1. The agent runs `pnpm release:prepare <version>` on a branch and merges it through a pull request (`chore(release): vX.Y.Z`). The script:
   - bumps the version in the Cargo workspace, `tauri.conf.json` and `package.json`;
   - moves `[Unreleased]` in `CHANGELOG.md` under the new version, with the date;
   - adds the "Known issues" section from `KNOWN_ISSUES.md`.
2. The maintainer creates the tag `vX.Y.Z` on `main` and pushes it.
3. The tag triggers `tauri-apps/tauri-action`, which builds the §9.1 artifacts:
   - Windows: the NSIS installer, per-user, with `webviewInstallMode: embedBootstrapper`; the VC runtime is statically linked (to verify);
   - Linux: the AppImage (primary), .deb and .rpm, built on `ubuntu-22.04` for a low glibc floor;
   - macOS: the universal .dmg (arm64 and x86_64), best effort and unsigned.

   The same run produces the updater signatures, `latest.json` and SHA256 checksums, and creates a DRAFT release whose body is the matching `CHANGELOG.md` section.
4. A runtime-dependency gate lists the dynamic dependencies of each built binary and fails on anything not in `docs/runtime-deps.md`.
5. The maintainer runs the manual test script (`docs/manual-tests/v0.N.md`) against the draft's artifacts, then publishes the release (Checkpoints C and D).

**Supply chain** (§9.3)
- Actions are pinned by full commit SHA.
- Jobs get minimal `permissions`; only the release job may write releases.
- The release job runs in a protected GitHub environment, which holds the signing secrets.
- SHA256 checksums are attached to every release.

**Operating-system code signing**
- Builds are not signed with Windows Authenticode or Apple Developer ID until the maintainer provides credentials. Updater signatures are independent of this.
- README explains the resulting SmartScreen and Gatekeeper warnings and the steps past them (T1.10).
- §9.1 asks for a `CODE_SIGNING_POLICY.md`, kept ready for a later SignPath Foundation application. It does not exist yet. It is written in T1.10, together with the README install section (confirmed at Checkpoint A).

**Versioning**
- Semantic Versioning, 0.x until 1.0.
- One version number is shared by the Cargo workspace, `tauri.conf.json` and `package.json`.

## Consequences

- The owner and repository name (`noiladb/noila`) are compiled into every installed copy through the endpoint. Moving the repository later depends on GitHub's redirects, so the location must be final before v0.1.0.
- If the private signing key is lost, installed copies can no longer accept updates, and users must reinstall by hand.
- Rotating the key is possible: a release signed with the old key carries the new public key, and later releases are signed with the new key.
- Publishing a forged update would need both the signing key and the right to publish releases on `noiladb/noila`. The protected release environment guards the second part. Two-factor authentication on the maintainer's account is recommended at Checkpoint B.
- Users of unsigned builds see operating-system warnings until code signing is arranged.
- A bad release stays installed until the next patch release; there is no rollback. Old installers stay available (§9.2).

## What was verified, and what was not

- Verified: nothing has been run. This ADR restates MASTER.md §9 and §10.3 with the T0.2 constants.
- Not verified, with the step that proves it:
  - the updater flow end to end, including installing an update on Windows: Checkpoint C (install v0.1.0, publish v0.1.1, update in the app);
  - the failed-signature path: a unit test in T1.9;
  - the contents of the draft release and of `latest.json`: T1.8, with a test pre-release tag pushed by the maintainer;
  - that `releases/latest` ignores drafts and pre-releases: during T1.8 and Checkpoint C;
  - self-update of .deb and .rpm installs: T1.8 and T1.9;
  - the runtime-dependency gate: T1.8.

## Update at Checkpoint B (2026-12-05)

Chosen by the maintainer in a question dialog on 2026-12-05. The agent applied the GitHub settings through the API with the maintainer's `gh` login, as they chose, and read them back.

- **Signing key.** The maintainer ran `pnpm tauri signer generate` in their own terminal and kept the private key and its password in an offline backup. The public key (minisign key ID `534ADD5776746771`) is in `CLAUDE.md`, "Constants"; it goes into `tauri.conf.json` when the updater is wired in (T1.8). The agent did not see the private key or the password.
- **The protected environment is `release`.**
  - It holds `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` as environment secrets, set by the maintainer. There are no repository-level secrets.
  - The maintainer approves each run (required reviewer, self-review allowed, because there is one maintainer).
  - Only tags matching `v*` may deploy to it.
  - Administrators cannot bypass these rules. GitHub's default allows it, which would let a run from another ref reach the secrets ("Tasdiq + faqat v* tag (Recommended)").
- **Branch rules.**
  - A ruleset on the default branch requires a pull request (0 approvals, because the maintainer cannot approve their own pull requests), allows only squash merges, requires linear history, and blocks force-pushes and deletion. Nobody can bypass it, administrators included ("Bypass'siz ruleset (Recommended)").
  - GitHub added `require_extra_approval_for_unattributed_changes: true` to the pull-request rule by default. It is undocumented; reports from other projects say it asks for an extra approval when a commit is not attributed to a GitHub account. It was left on, because the commits here are attributed to the maintainer's account.
  - T1.7 adds the CI jobs as required status checks.
- **Two-factor authentication** is on for the maintainer's GitHub account, as the maintainer reported ("Ha, yoqilgan"). The organization does not require it of members; it has one member.
- Not verified yet: a release run that uses the environment and its secrets (T1.8). The tag rule and the approval are first used by the test pre-release in T1.8.

## Update in T1.8 (2026-12-05)

ADR-0014 builds the release pipeline. Two points of this ADR changed with the maintainer's decisions there:
- **Linux:** releases ship the .deb and .rpm packages and no AppImage, because the AppImage would redistribute LGPL libraries. In-app updates on Linux therefore depend on the updater installing .deb and .rpm packages, which T1.9 checks (KI-15, KI-16). MASTER.md §9.1 is to be updated by the maintainer.
- **The pipeline:** one job creates the draft release, the build jobs in the environment `release` sign and upload, and a last job checks `latest.json` and attaches `SHA256SUMS.txt`. Only the build jobs see the signing secrets, so the maintainer approves once per run.

## Update in T1.9 (2026-12-07)

ADR-0015 implements the behavior in the app. What it adds to this ADR:
- The webview reaches the updater only through four commands of Noila's; it has no `updater:` permission. A release is offered only if it is newer by semantic-version precedence, so a manifest cannot downgrade the app, and a pre-release is offered only to a pre-release.
- `requireSignedVersion` is on: each signature must name the version it was made for, which the Tauri CLI 2.13 writes into the trusted comment.
- The release notes reach `latest.json`: the draft job passes the `CHANGELOG.md` section to tauri-action, and the `checksums` job fails if `notes` is empty or different.
- **Linux:** the updater plugin installs .deb packages with `dpkg -i` and .rpm packages with `rpm -U`, through `pkexec`, then a password prompt from `zenity` or `kdialog` piped to `sudo`, then `sudo` (read in its source). So .deb and .rpm installs can update themselves, as long as one of those tools is present. Not tested on Linux yet (KI-15).

## Update in T1.10 (2026-12-07)

ADR-0016 implements step 1 of the release pipeline and the documents this ADR left for T1.10:
- `pnpm release:prepare <version>` sets the version in `Cargo.toml`, the workspace packages of `Cargo.lock`, `tauri.conf.json` and both `package.json` files, moves `[Unreleased]` under the version with the date, and appends the open entries of `KNOWN_ISSUES.md`. It does not commit; the agent commits the result as `chore(release): vX.Y.Z`.
- `docs/manual-tests/v0.1.md` is the script for Checkpoint C, including the check that a draft release is not offered as an update.
- `README.md` has the install section with the SmartScreen and Gatekeeper steps, and `CODE_SIGNING_POLICY.md` exists, ready for a SignPath Foundation application; nothing is code-signed yet (KI-14).
