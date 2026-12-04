# AI usage

Noila is built mostly by AI coding agents. A human maintainer reviews their work and makes the decisions. This file says which tools and models are used, what they produce, and how their output is reviewed and tested. It is updated whenever the tools or the process change.

## Tools and models

| Tool | Model | Used since | Used for |
|---|---|---|---|
| Claude Code (Claude desktop app, Code tab) | Claude Opus 5.5 (`claude-opus-5-5`) | 2026-12-04 | Planning, documentation, code, tests, commit messages |

## What the agents have produced

- Phase 0 (bootstrap): the environment check, the project constants record, the repository files (`README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `CHANGELOG.md`, `KNOWN_ISSUES.md`, `NOTICE`, this file, `CLAUDE.md`, `AGENTS.md`, `deny.toml` and the editor and git settings), and the progress log `docs/PROGRESS.md`.
- Texts taken from standard sources, not written by the agents:
  - `LICENSE`: the Apache License 2.0, from GitHub's license template.
  - `CODE_OF_CONDUCT.md`: the Contributor Covenant 2.1, with only the contact address filled in.
- The specification `docs/MASTER.md` is maintained by the maintainer; agents do not edit it.

## How the work is controlled

- **One source of truth.** `docs/MASTER.md` defines scope, architecture and rules. Among them: clean-room development, an allowlist of dependency licenses, no secrets outside the OS credential store, and no telemetry.
- **One task at a time.** Each task has acceptance criteria. The agent records the evidence (the commands it ran and their outcome) in `docs/PROGRESS.md`. Anything it did not verify is written down as not tested.
- **Human checkpoints** (MASTER.md §12). The maintainer:
  - approves the plan before any application code is written;
  - creates and keeps the update-signing key, which agents never see;
  - runs the manual test scripts on real machines;
  - tests the AI assistant against a real provider;
  - tags and publishes every release. Agents never publish releases.
- **Automated checks**, from Phase 1:
  - formatting, lint and type checks;
  - unit tests, plus integration tests against database containers;
  - license and security-advisory audits, run in CI on Windows and Linux.

  Checks are never made to pass by deleting, skipping or weakening tests.
- **Product AI features** are tested automatically only with a scripted mock provider, including deliberately malicious model output. Tests with real providers are done by the maintainer.
- **Attribution.** Commits made with AI assistance keep the tool's attribution trailer (for Claude Code: `Co-Authored-By: Claude …`). Agents never add `Signed-off-by`; only the maintainer signs off.
