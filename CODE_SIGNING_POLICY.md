# Code signing policy

**Status: Noila's installers are not code-signed yet.** Windows SmartScreen and macOS Gatekeeper therefore warn before the first start; `README.md` ("Install") explains the steps past the warnings, and `KNOWN_ISSUES.md` tracks it as KI-14. This policy is kept ready for an application to the [SignPath Foundation](https://signpath.org), which signs open-source projects free of charge (MASTER.md §9.1). Until a certificate exists, nothing here is in effect except the release process below, which already applies.

The updater signatures are separate from code signing: every update file is signed with Noila's own minisign key, and the app installs only files whose signature matches the public key built into it (ADR-0003, ADR-0015).

## What would be signed

- Only Noila's own binaries: `noila.exe` and the Windows installer `Noila_<version>_x64-setup.exe`. Binaries of other projects inside the installer, such as Microsoft's WebView2 bootstrapper, are not signed with Noila's certificate.
- Only builds made by the release workflow (`.github/workflows/release.yml`) on GitHub Actions, from a `v*` tag of this repository. Nothing built on a personal machine is signed.
- The product name in the file metadata is "Noila", and the product version is the release's version, the same in every file of a release.

## Release process

1. Every change reaches `main` through a pull request whose required checks pass: `pnpm check` on Windows and Linux, and the changelog gate (ADR-0013). Force-pushes and direct pushes to `main` are blocked for everyone, administrators included.
2. The maintainer pushes the `v*` tag. The build jobs run in the GitHub environment `release`, which only `v*` tags may use, and which waits for the maintainer's approval of each run (ADR-0003, ADR-0014).
3. The workflow creates a draft release. The maintainer tests the draft (`docs/manual-tests/`) and publishes it.

Once signing is set up, each signing request is a step of that approved run, and the maintainer approves it in SignPath as well.

## Team and roles

Noila has one maintainer, who holds all three roles:

| Role | Who |
|---|---|
| Authors (committers) | Erkin Pardayev, maintainer and owner of the GitHub organization [noiladb](https://github.com/noiladb) |
| Reviewers | Erkin Pardayev |
| Approvers | Erkin Pardayev |

Most code is written by AI coding agents working in the maintainer's environment ([AI_USAGE.md](AI_USAGE.md)); each change is merged at the maintainer's request after its checks pass. Contributions from others are reviewed by the maintainer before they are merged. Two-factor authentication is on for the maintainer's GitHub account.

## Privacy

Noila collects no telemetry and sends no data about you or your databases to the project or anyone else. It connects only to:
- the databases you configure;
- the AI providers you configure (from v0.5), only when you use the assistant;
- GitHub, to check for and download updates. The check runs 10 seconds after start-up and once a day; you can turn it off in the help menu ("Check for updates automatically"). GitHub sees the request and your IP address ([GitHub's privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement)).

## Before applying

The SignPath Foundation's conditions (read on 2026-12-07 at [signpath.org/terms](https://signpath.org/terms), marked there as a draft) also ask for the following, which Noila does not have yet:
- the attribution "Free code signing provided by SignPath.io, certificate by SignPath Foundation", linked to https://about.signpath.io and https://signpath.org, on the project's home page and the release pages, with a "Code signing policy" link to this file;
- disclosure of the automatic update check when Noila is installed (the setting and the README describe it, the installer does not);
- the SignPath project: file metadata restrictions for the product name and version, and a signing step in the release workflow;
- multi-factor authentication for SignPath as well as GitHub.

The conditions are checked again when the maintainer decides to apply.
