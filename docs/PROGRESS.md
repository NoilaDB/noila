# Progress

## Now
- Phase: 0 — Bootstrap
- Current task: Checkpoint A (all Phase 0 tasks are done)
- Status: awaiting maintainer
- Next action: Wait for the maintainer's Checkpoint A answers (list below). Record them in the "Human checkpoints" table, set ADR-0001 to ADR-0003 to "accepted" (or amend them as the maintainer says), and only then start T1.1 on branch `feat/T1.1-workspace-skeleton`. Write no application code before approval.

## Blockers and questions for the maintainer

### Checkpoint A: decisions to make
1. **Approval.** Approve starting application code (Phase 1), after reviewing `docs/ARCHITECTURE.md`, the ADRs in `docs/adr/` and the constants in `CLAUDE.md`.
2. **ADRs.** Accept ADR-0001 (stack), ADR-0002 (licenses) and ADR-0003 (updater and release), or say what to change. Their status is "proposed".
3. **Node.js line** (ADR-0001). The proposal is v26 "Lithium", active LTS until 2027-10-20 and supported until 2029-04-30. The installed v24.14.1 is on a line in maintenance since 2026-10-20, supported until 2028-04-30. Upgrade the machine to v26, or keep v24 (then ADR-0001 is amended).
4. **pnpm.** Needed in T1.1. Choose an install method (see T0.1, "Missing tools"). If Node moves to v26, Corepack is not bundled, so use `npm install --global pnpm@12` or winget. Nothing has been installed.
5. **`elkjs` license conflict** (ADR-0002). The library MASTER.md §5 names for the ER diagram is `EPL-2.0 OR GPL-3.0-or-later`; neither is allowed by R2. Options:
   - (a) approve EPL-2.0 for `elkjs` alone, unmodified;
   - (b) replace it, for example with `@dagrejs/dagre` (MIT); this changes MASTER.md §5 through §10.6;
   - (c) decide at T10.2.
6. **`webpki-roots`** (ADR-0002). This root-certificate list for rustls is `CDLA-Permissive-2.0`, not in R2. Proposed: use the operating system's trust store instead, and ask if a needed crate cannot avoid it. Approve this plan, or add CDLA-Permissive-2.0 to the allowlist.
7. **Windows platform components** (ADR-0002). Confirm that the embedded WebView2 bootstrapper and the statically linked Microsoft C runtime, both required by MASTER.md §9.1, are accepted although they fall outside the R2 list.
8. **WebKitGTK in the Linux AppImage** (ADR-0002). No decision needed now. T1.8 builds the first AppImage and checks whether it bundles WebKitGTK, which has LGPL-licensed parts; the decision is made before T1.8 is merged.
9. **Code of conduct.** Contributor Covenant 2.1 is in place; the license of its text could not be confirmed. Keep 2.1, or switch to 3.0 (CC BY-SA 4.0).
10. **No contributor license agreement** (ADR-0002). Confirm that contributions come in only under Apache-2.0 section 5, with no CLA. The spec does not decide this.
11. **`CODE_SIGNING_POLICY.md`** (ADR-0003). MASTER.md §9.1 asks for it, but no task names it. Proposed: write it in T1.10, together with the README install section.
12. **R1 slip in history** (`docs/postmortems/2026-12-04-r1-names-in-progress-log.md`). Commit 6ffe173 contains one progress-log line that spells out the two R1-restricted names. It is fixed in the current files, but the history has not been rewritten. Choose one:
    - keep the history as it is;
    - authorize a one-time rewrite of the unpushed local history before the first push. `CLAUDE.md` forbids rewriting history without this.

### Other notes
- Optional: Rust stable 1.100.1 is available (installed: 1.100.0); `rustup update stable`. T1.1 pins the exact toolchain.
- The GitHub organization `noiladb` does not exist yet. The name was free on 2026-12-04 but is not reserved. The maintainer may create it at any time before Checkpoint B.
- For Checkpoint B (no action now):
  - after creating `noiladb/noila`, enable private vulnerability reporting in the repository settings; `SECURITY.md` depends on it;
  - two-factor authentication on the maintainer's GitHub account is recommended (ADR-0003).
- From Phase 1, each task gets its own branch. Until a remote exists (Checkpoint B), branches are merged locally with `git merge --squash`, and "CI not run" is recorded (MASTER.md §10.1).

## Human checkpoints
| ID | Status | Date | Result as reported by the maintainer |
|---|---|---|---|
| A | pending | | |
| B | pending | | |
| C | pending | | |
| D | pending | | |
| E | pending | | |
| F | pending | | |

## Done (newest first)
### T0.4 — Architecture docs — 2026-12-04
- Result:
  - `docs/ARCHITECTURE.md`: overview and trust boundaries, components and dependency rules, data flows (connect, query streaming, grid edits, AI tool calls, update check), the IPC contract, storage, secrets, logs and network, a threat model summary, platform notes and an ADR index.
  - `docs/adr/0000-template.md`: §14.3, verbatim.
  - ADR-0001 (stack), ADR-0002 (licenses) and ADR-0003 (updater and release), each with status "proposed", to be accepted at Checkpoint A.
- Findings that need the maintainer, all listed under Checkpoint A above:
  - `elkjs`, named in §5, is `EPL-2.0 OR GPL-3.0-or-later`, outside R2.
  - `webpki-roots`, a common rustls root store, is `CDLA-Permissive-2.0`, outside R2.
  - The WebView2 bootstrapper, the static C runtime and WebKitGTK are outside the R2 list.
  - The Node.js line: v24 has been in maintenance since 2026-10-20.
  - Input for spike T1.6d: the Tauri 2 line of `specta` and `tauri-specta` is still at release candidates.
- Evidence (all run on 2026-12-04 in this session):
  - Declared licenses and latest versions:
    - 36 Rust crates from the crates.io API, through a Node script with a generic User-Agent, at one request per second;
    - 25 npm packages through `npm view <pkg> version license`;
    - all results are tabled in ADR-0002.
  - Node.js schedule: `nodejs/Release` `schedule.json` → v24 maintenance from 2026-10-20 and end of life 2028-04-30; v26 LTS from 2026-10-28, maintenance from 2027-10-20, end of life 2029-04-30.
  - crates.io → `specta` max stable 1.0.5 and newest 2.0.0-rc.28; `tauri-specta` max stable 1.0.2 and newest 2.0.0-rc.29.
  - Scripted consistency check (`python -I check_t04.py`, kept in the session scratchpad, not committed): 34 checks, all pass. They cover:
    - the ADR template against §14.3;
    - all 11 §6 code paths named in ARCHITECTURE.md;
    - all 23 §5 rows copied verbatim into ADR-0001. The first run failed on 5 paraphrased rows; they were fixed to the exact spec text;
    - the R2 allowlist against `deny.toml` and ADR-0002, and the bans against `deny.toml`;
    - the updater endpoint and secret names against `CLAUDE.md` and §9. The first run failed because ADR-0003 lacked `embedBootstrapper`; this was fixed;
    - the spike-to-ADR mapping (T1.6a to T1.6d → ADR-0004 to ADR-0007);
    - eight spec defaults quoted in ARCHITECTURE.md;
    - none of the R1-restricted trademark names in the new docs.
  - Markdown relative-link check over the four new documents → all links resolve.
  - Independent review: a separate agent was given only MASTER.md and the five documents, without the author's conclusions. It confirmed:
    - the template matches §14.3;
    - all 23 §5 rows are present;
    - the R2 list and `deny.toml` match;
    - the ADR index and the endpoint are consistent;
    - all threat-model task IDs are correct;
    - there are no R1, §8.8 or R6 violations.

    It reported 11 findings, all accepted and fixed:
    - **Contradictions:**
      - `release:prepare` belongs to T1.10, not T1.8;
      - the project license comes from §1, not R2;
      - a pre-release dependency needs the maintainer's approval (§0), not just a justification;
      - "chunks of 1,000 rows" lost §7.3's "default" and "configurable".
    - **Omissions:**
      - R8's "Only the user changes the mode, in the UI";
      - §9.2's "old installers stay available";
      - `CODE_SIGNING_POLICY.md` was described as existing; it is now marked proposed for T1.10.
    - **Overreach:**
      - the AppImage check was assigned to spike T1.6c, whose scope does not cover it; it moved to T1.8;
      - the dependency rules were stated as decided; they are now split into spec rules and proposals for T2.1 and T5.1;
      - the trust table claimed the update manifest is signed; only the artifacts are, so the manifest is now treated as untrusted.
    - **Internal inconsistency:** the license survey lacked `tauri-driver` and `tauri-action`. They were looked up and added (both allowed), and the claim in ADR-0001 was narrowed.
    - **Lower priority:** "no CLA" is not decided by the spec; it is now Checkpoint A question 10.
  - The scripted check was re-run after the fixes → all checks pass.
  - The repository-wide R1 name check then found that the T0.3 evidence line in this file, committed in 6ffe173, spelled out the two restricted names, and so did a line of this entry. Both were rewritten. Postmortem: `docs/postmortems/2026-12-04-r1-names-in-progress-log.md`. History decision: Checkpoint A question 12.
- Not tested / needs human visual check:
  - Nothing executable exists.
  - The license data is registry metadata, not license files. Transitive dependencies are not surveyed until T1.2.
  - The rendering of the documents on GitHub was not looked at.
- Commits: a0f440f (architecture document and ADRs) and 7ee556c (this entry, the Checkpoint A list and the R1 fix), plus the commit that adds this line.

### T0.3 — Repository — 2026-12-04
- Result:
  - Git repository initialized on `main`. Phase 0 commits go directly to `main` (MASTER.md §10.1).
  - The specification was moved from the root to `docs/MASTER.md`, byte-for-byte unchanged.
  - `CLAUDE.md` (§14.1) and this file (§14.2) were already present from T0.1 and T0.2.
  - Every root file from §6 was created with real content:
    - `README.md`: status "pre-alpha", the exact R1 trademark notice, an AI disclosure section and the roadmap;
    - `LICENSE`, `NOTICE`, `CHANGELOG.md`, `KNOWN_ISSUES.md`, `AI_USAGE.md`, `CONTRIBUTING.md`;
    - `CODE_OF_CONDUCT.md`, `SECURITY.md` (GitHub private vulnerability reporting), `AGENTS.md`;
    - `deny.toml`, `.gitignore`, `.gitattributes`, `.editorconfig`.
- Maintainer decisions taken in this task:
  - The code of conduct contact is erkin.pardayev@gmail.com.
  - Commits use the maintainer's global git identity (name and email), which becomes public once pushed. The GitHub noreply address was offered and declined.
- Small decisions taken by the agent. They are recorded here because the ADR template only arrives in T0.4; they will be written into ADRs in T0.4.
  - **Code of conduct: Contributor Covenant 2.1, not 3.0.** 2.1 is the most widely used version. Version 3.0's own text states the CC BY-SA 4.0 license. The license of the 2.1 text could not be confirmed from a primary source in this session (its text, its repository's README and its FAQ do not state one), so `NOTICE` gives only the source and the kept attribution. Source: the official repository (EthicalSource/contributor_covenant, `content/version/2/1/code_of_conduct.md`), with the website front matter removed and the contact filled in.
  - **`LICENSE`** is GitHub's Apache-2.0 license text, verbatim (`gh api licenses/apache-2.0`, 11,358 bytes). The bracketed fields in its appendix are part of the official text: they show how to apply the license to a file. They are not project placeholders. The project copyright line is in `NOTICE`.
  - **`deny.toml`**:
    - It is written against the cargo-deny 0.22 configuration reference. The latest release is 0.22.3 (2026-12-03), according to its changelog.
    - `unmaintained = "workspace"` (cargo-deny's default), so a check does not fail on unmaintained crates deep inside third-party dependency trees; to be revisited in T1.2.
    - Banned crates: `openssl`, `openssl-sys`, `openssl-src`, `native-tls` (§5, R5); `mysqlclient-sys` (R2); `libdbus-sys` (§5 pure-Rust keyring backend; spike T1.6c confirms it).
- Evidence (all run on 2026-12-04 in this session):
  - `sha256sum` before and after the move → 764a3ab0…fac72 both times, so the content is identical.
  - File check of the 15 root files in §6 plus `docs/MASTER.md` and `docs/PROGRESS.md` → all present and non-empty.
  - Placeholder scan (`grep` for TODO, TBD, FIXME, XXX, `[INSERT`, "placeholder", "(filled in", `<…>`), excluding MASTER.md. Matches:
    - `CLAUDE.md` "T<id>": spec text;
    - `CLAUDE.md` "Commands: (filled in T1.1)": the spec requires the commands to be filled in T1.1, when they exist;
    - a `<owner>` in this file, since rewritten.
  - Values awaiting Checkpoint B: the `github.com/noiladb/noila` URLs in `CLAUDE.md`, `CHANGELOG.md` and `SECURITY.md`. The organization and repository do not exist yet.
  - R1 trademark-name check (a case-insensitive `grep -rl` for the two names R1 restricts) → only `README.md` and `docs/MASTER.md`. Correction made in T0.4: when this line was first written, it spelled out the names and so put them in a third file (commit 6ffe173). See `docs/postmortems/2026-12-04-r1-names-in-progress-log.md`.
  - The trademark sentence extracted from MASTER.md R1 (270 characters) is found exactly once in `README.md` (`grep -cF` → 1).
  - `diff` of the MASTER.md §14.1 block against `CLAUDE.md` → only the 18 Constants lines added.
  - `AGENTS.md` is one line. `.gitattributes` contains `* text=auto eol=lf`.
  - `python -I` with `tomllib` → `deny.toml` parses, and every section and key is in the cargo-deny 0.22 documentation.
  - Markdown relative-link check over the root Markdown files → all links resolve.
  - `git ls-files --eol` → every file is LF in the index and in the working tree.
  - Secret scan: `git grep` over HEAD for token, key and private-key patterns → no matches (exit 1). A first attempt failed because of wrong option order and proved nothing; it was re-run correctly.
  - `git log --format=%(trailers)` → each commit has `Task:`, `Changelog: skip` and `Co-Authored-By:` trailers.
  - `pnpm check`: not applicable in Phase 0, because the workspace is created in T1.1.
- Not tested / needs human visual check:
  - `deny.toml` has not been run through cargo-deny. The tool is not installed, and there is no Cargo workspace until T1.1. T1.2 runs it and proves it fails on a disallowed license.
  - The rendering of the Markdown files on GitHub has not been looked at.
  - Links to `github.com/noiladb/noila` return 404 until Checkpoint B.
  - CI not run: there is no remote and no CI yet.
- Commits: 00da022 (specification), 1591370 (T0.1 and T0.2 records), 44575fa (repository files), plus the commit that adds this entry.

### T0.2 — Constants — 2026-12-04
- Result: the maintainer answered every "ask" value in MASTER.md §1 and the two extra questions. All answers are recorded in `CLAUDE.md` under Constants:
  - GITHUB_OWNER: `noiladb`, a new GitHub organization that the maintainer creates at Checkpoint B.
  - REPO_NAME: `noila`.
  - APP_IDENTIFIER: `dev.noiladb.noila`.
  - Copyright holder: Erkin Pardayev.
  - Security contact: GitHub private vulnerability reporting only, with no email.
  - GitHub remote: none yet.
  - Docker: available (Docker Desktop).
  - Derived values recorded alongside: repository URL `https://github.com/noiladb/noila` and updater endpoint `https://github.com/noiladb/noila/releases/latest/download/latest.json`.
- Decision context (given to the maintainer before answering):
  - The owner appears in the updater URL of every installed copy, so it must be final before v0.1.0.
  - Whether pushes go directly to `main` or through pull requests depends on branch protection (Checkpoint B), not on organization versus personal account. From Phase 1, all changes reach `main` through pull requests.
  - Community sources (no official GitHub documentation) suggest that stars on an organization-owned repository probably do not count toward the personal "Starstruck" achievement. This is unverified.
- Evidence:
  - `gh api users/noiladb` → HTTP 404, so the name is free.
  - `gh api repos/…/noila` for the signed-in personal account and for its one organization → HTTP 404 for both, so no remote exists yet.
  - The maintainer's answers were given in this session through the question dialog. REPO_NAME, APP_IDENTIFIER and "no remote yet" were accepted as recommended ("as advised").
  - `diff` between the MASTER.md §14.1 template block and `CLAUDE.md` → the only difference is the Constants section. Exit 1 here means "files differ", as expected.
  - `dev.noiladb.noila` does not end in `.app`, as §1 requires.
- Not tested / needs human visual check: nothing executable. The constants take effect from T0.3 onward.
- Commits: none. The git repository is created in T0.3; `CLAUDE.md` and this file go into its first commit.

### T0.1 — Environment check — 2026-12-04
- Result: every required tool is present except pnpm. The machine is Windows 11 Pro 10.0.26300, 64-bit.

  | Tool | Spec requirement | Found | Status |
  |---|---|---|---|
  | git | required | 2.51.2.windows.1 | OK |
  | rustc | stable | 1.100.0 (0ef1bc386 2026-11-09), toolchain `stable-x86_64-pc-windows-msvc` (active, default), host `x86_64-pc-windows-msvc`, LLVM 23.1.5 | OK; 1.100.1 available |
  | cargo | stable | 1.100.0 (3acc79c0c 2026-11-05) | OK |
  | rustup | — | 1.29.3 | OK, up to date |
  | MSVC C++ build tools | required on Windows | Visual Studio Build Tools 2026 (18.4.11620.152) and Visual Studio Community 2026 (18.10.12210.168), both with component `VC.Tools.x86.x64`; MSVC toolset 14.51.36231. Build Tools 2022 is also installed. | OK |
  | Windows SDK | required by Tauri on Windows | 10.0.26100 (registry and the `Windows11SDK.26100` VS component) | OK |
  | WebView2 Runtime | required by Tauri on Windows | 158.0.4370.45 | OK |
  | Node | LTS | v24.14.1, `process.release.lts` = "Krypton" | OK (LTS line); newer patch v24.23.0; newest LTS line v26.14.0 "Lithium" |
  | pnpm | required | not found (checked in Git Bash and PowerShell) | **MISSING** |
  | corepack | — | 0.34.6 (bundled with Node 24) | available |
  | npm | — | 11.11.0; its global install directory is on the user PATH | available |
  | Docker | required for development and CI | client 29.9.3, server 29.9.3 (linux/amd64), context `desktop-linux`, daemon reachable | OK |
  | gh | required | 2.93.0 (2026-05-27), authenticated (account not recorded here) | OK |

  Other observations, relevant to T0.3:
  - Global git `core.autocrlf=true`. The repository's `.gitattributes` (`* text=auto eol=lf`, created in T0.3) will govern line endings of repository files.
  - Global git `init.defaultBranch` is not set, so T0.3 will use `git init -b main`.
  - Global git `user.name` and `user.email` are set (values not recorded here).

  Missing tools, with install commands (nothing installed; awaiting the maintainer's choice):
  - pnpm, needed from T1.1. Pick one:
    - `npm install --global pnpm@12`: user-level install into npm's global directory, which is already on PATH; no admin rights needed. The current `latest` dist-tag is 12.26.0.
    - `corepack enable pnpm`: run in an elevated PowerShell, because it writes shims next to Node in Program Files. Corepack is bundled with Node 24, but not with Node 25 and later.
    - `winget install --exact --id pnpm.pnpm`: standalone pnpm, independent of Node.
    - Whichever method is used, T1.1 pins the exact pnpm version for the repository through the `packageManager` field in `package.json`.

  Tools needed in later tasks (not required by T0.1; to be asked about at that task): `cargo-deny` (T1.2), a JS license checker as a dev dependency (T1.2), `tauri-driver` and Microsoft Edge WebDriver for the WebDriver smoke tests.
- Evidence (all run on 2026-12-04 in this session):
  - `git --version`, `rustc --version`, `rustc -vV`, `cargo --version`, `rustup --version`, `rustup show`, `rustup toolchain list` → versions above.
  - `rustup check` → "update available: 1.100.0 → 1.100.1"; rustup up to date (the command exits 1 when an update is available).
  - `node --version`, `node -p process.release.lts` → v24.14.1, "Krypton". `https://nodejs.org/dist/index.json` → newest LTS releases v26.14.0 (Lithium) and v24.23.0 (Krypton), both dated 2026-11-30.
  - `pnpm --version` → "command not found" (Git Bash); `Get-Command pnpm` → not found (PowerShell). `npm view pnpm dist-tags.latest` → 12.26.0.
  - `corepack --version` → 0.34.6; `npm --version` → 11.11.0; `npm config get prefix` plus a PATH check → the global directory is on PATH.
  - `docker --version`; `docker version --format …` → client 29.9.3, server 29.9.3 linux/amd64; `docker context show` → desktop-linux.
  - `gh --version` → 2.93.0; `gh auth status` → exit 0 (authenticated).
  - `vswhere -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64` → VS Community 2026 and VS Build Tools 2026; MSVC toolset directory 14.51.36231. `vswhere -requires Microsoft.VisualStudio.Component.Windows11SDK.26100` → both installs.
  - Registry `HKLM\…\Microsoft SDKs\Windows\v10.0` ProductVersion → 10.0.26100. Registry `EdgeUpdate\Clients\{F3017226-…}` pv → WebView2 158.0.4370.45.
  - `git config --get core.autocrlf` → true; `git config --global --get init.defaultBranch` → (unset).
- Not tested / needs human visual check: no compiler was actually exercised (no build has been run, because there is no code before Checkpoint A). The working MSVC linker and Windows SDK are inferred from the vswhere and registry results; the first `pnpm tauri dev` in T1.1 proves them. Docker was checked only for daemon reachability; no container was started.
- Commits: none. The git repository does not exist yet: it is created in T0.3, and this file goes into the first commit there. Phase 0 commits directly to `main` (MASTER.md §10.1).
