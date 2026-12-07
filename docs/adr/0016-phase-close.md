# ADR-0016: Phase 1 close: release:prepare, the v0.1 test script, install instructions, code signing policy
- Status: accepted
- Date: 2026-12-07

## Context

T1.10 (MASTER.md §13): "`docs/manual-tests/v0.1.md`; README install section including the SmartScreen explanation; `pnpm release:prepare`. AC: script reviewed for completeness against this phase's ACs." Checkpoint C follows: the maintainer tags and publishes v0.1.0, installs it, publishes v0.1.1, and confirms the in-app update on Windows (§12).

Rules that apply:
- §10.3: "`pnpm release:prepare <version>` bumps versions (Cargo workspace, `tauri.conf.json`, `package.json`), moves `[Unreleased]` under the new version with the date, and adds Known issues. Commit: `chore(release): vX.Y.Z`." The agent prepares the release; the maintainer creates and pushes the tag and publishes the draft.
- §10.2: each released version has a "Known issues" section copied from `KNOWN_ISSUES.md` at release time; unverified features are marked "experimental".
- §9.1: unsigned Windows and macOS builds are documented in `README.md` with the SmartScreen and Gatekeeper steps; a `CODE_SIGNING_POLICY.md` is kept ready for a later SignPath Foundation application. ADR-0003 placed both in T1.10, and KI-14 points to them.
- ADR-0014: the release workflow's first job checks that `Cargo.toml`, `Cargo.lock`, `tauri.conf.json` and both `package.json` files state one version, that the tag is `v<version>`, and that `CHANGELOG.md` has a non-empty section for it.

## Options considered

**How the release is prepared**
- **A release tool** (release-please, changesets): it writes changelogs from commit messages and opens pull requests through a GitHub app. Rejected: `CHANGELOG.md` is written by hand in each change (§10.2), the known issues come from `KNOWN_ISSUES.md`, and it would add dependencies and repository permissions.
- **A script of Noila's, `scripts/release-prepare.mjs`** (chosen), with its logic as pure functions in `scripts/lib/release-prepare.mjs` and unit tests, like the other release scripts.

**Cargo.lock**
- `cargo update --workspace`: Cargo rewrites the lock file itself, but the result depends on the registry state on the machine.
- **Text edit of the workspace packages' entries** (chosen): only their `version` lines change. Afterwards `cargo metadata --locked --offline` must pass, which fails if Cargo would change anything else.

**Whether the script commits**
- Rejected: the agent reviews the diff, runs `pnpm check`, and writes the commit with its trailers, as for every other change.

**The "Known issues" of a version**
- The whole entries, with their area, date and closing condition. Rejected: those fields are for maintainers, and the section also becomes the release notes that the update dialog shows (ADR-0015).
- A link to `KNOWN_ISSUES.md`. Rejected: §10.2 asks for a copy, and the file changes after the release.
- **Each open entry as one item: its number, its title and its "Detail" text** (chosen), under `### Known issues`, with a line saying that it was copied at release time; "None are known." when the list is empty.

## Decision

1. `pnpm release:prepare <version> [--date YYYY-MM-DD]`:
   - refuses unless the working tree is clean (changes to `KNOWN_ISSUES.md` and the rest are committed first, so the copy is reviewed), the files agree on the current version, and the new version is valid and newer by Semantic Versioning precedence; a pre-release such as `0.2.0-beta.1` is allowed;
   - sets the version in `Cargo.toml` (`[workspace.package]`), the workspace packages of `Cargo.lock`, `tauri.conf.json` and both `package.json` files, without reformatting them;
   - moves the `[Unreleased]` section under `## [<version>] - <date>`, refusing an empty one; the date is today in UTC unless given, the same calendar as the `pub_date` of `latest.json`;
   - appends the known issues as above, and updates the link references: `[Unreleased]` compares the new tag with `HEAD`, and the new version compares with the previous version's tag (the first version links to its tag);
   - checks the result with the release workflow's own functions (one version everywhere, a non-empty section), then `cargo metadata --locked --offline`;
   - prints the next steps and does not commit.
2. `docs/manual-tests/v0.1.md` is the Checkpoint C script. The maintainer installs v0.1.0 from the draft before publishing it, so the draft is tested as §9.3 asks, and checks twice that a draft is not offered as an update (steps 3.7 and 5.3; ADR-0003). It includes the T1.3 native-feel list in the release build (KI-8), the log, the setting, publishing, the update from v0.1.0 to v0.1.1 and the uninstaller. Version 0.1.1 contains the fixes for what fails in v0.1.0 or, if nothing does, a small user-visible change that the maintainer approves; its notes contain an https link, to test opening links. The script ends with a table that maps each Phase 1 acceptance criterion to its evidence and to the steps that check it again.
3. `README.md` gets an "Install" section: per platform, the files and commands, SmartScreen's "More info" and "Run anyway", Gatekeeper's "Open Anyway" in Privacy & Security, with removing the quarantine flag as the fallback for a verified file, the checksum check, updates and how to turn the automatic check off, and uninstalling. Linux and macOS are marked experimental and untested (KI-15).
4. `CODE_SIGNING_POLICY.md` follows the SignPath Foundation's conditions as read on 2026-12-07 (signpath.org/terms, marked there as a draft): what would be signed, the release process, the roles (the maintainer holds all three), and the privacy statement. It says plainly that nothing is signed yet, and lists what is still missing before an application.

## Consequences

- A release needs two commits on its branch when `KNOWN_ISSUES.md` or other files change with it: the edits, then the script's result. Both are squash-merged into one `chore(release): vX.Y.Z` commit.
- The release notes, and so the update dialog, end with every open known issue. With the 16 open entries of today that is long; the dialog scrolls.
- The date is the UTC date: a release prepared shortly after midnight in Tashkent carries the previous day.
- The SignPath conditions are a draft and may change; they are read again before applying.

## What was verified, and what was not

Verified on 2026-12-07:
- 17 unit tests of the pure functions: version precedence (the order from the Semantic Versioning specification), the refusals, each file edit with its formatting kept, reading `KNOWN_ISSUES.md`, the first and a later release of `CHANGELOG.md` with their links, and the release workflow's `releaseNotes` on the result.
- A trial in a throwaway worktree of `main` (a local commit with the new script, then deleted): `release:prepare 0.1.0 --date 2026-12-08` changed exactly the six files, copied 16 open entries, and produced 34 lines of notes; `node scripts/release-info.mjs --tag v0.1.0` passed on the result. A second run refused the dirty tree; after a local commit, `0.1.0` was refused as not newer, and `0.1.1` because `[Unreleased]` was empty. The first trial found a bug: the full `cargo metadata` output is larger than Node's default buffer of 1 MiB, so the check failed with an empty message; it now discards the output.
- The Linux file names in the script and the README match the dry run of pull request #11; the per-user install folder (`$LOCALAPPDATA\${PRODUCTNAME}`) and the uninstaller's "Delete the application data" option were read in the Tauri CLI 2.13.0 binary.

Not verified:
- A real release, and every step of the manual test script: Checkpoint C.
- The README's Linux and macOS steps, including the Gatekeeper wording on current macOS versions (KI-15).
- The SignPath Foundation's application form, which did not render without JavaScript.
