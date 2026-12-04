# Progress

## Now
- Phase: 0 — Bootstrap
- Current task: T0.3
- Status: not started
- Next action: Run `git init -b main` in the project root, then move `NOILA_MASTER.md` to `docs/MASTER.md` (content unchanged). Check that `CLAUDE.md` still matches MASTER.md §14.1 apart from Constants and Commands. Then create the root files from MASTER.md §6, using the constants in `CLAUDE.md`.

## Blockers and questions for the maintainer
- The GitHub organization `noiladb` does not exist yet. The name was free on 2026-12-04 but is not reserved. The maintainer may create the organization at any time before Checkpoint B to secure the name. Creating it changes nothing in the plan.
- pnpm is not installed. It is needed from T1.1, not earlier. Approve one install method (see T0.1, "Missing tools"); nothing has been installed.
- Node: the installed v24.14.1 is on an LTS line (Krypton), but it is behind the latest v24 patch (v24.23.0), and v26 (Lithium) is now the newest LTS line. Which line the project targets will be recorded in ADR-0001 (T0.4). Upgrading the local install is the maintainer's call.
- Rust: stable 1.100.1 is available (installed: 1.100.0). Optional: `rustup update stable`.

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
