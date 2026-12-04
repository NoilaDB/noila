# Postmortem: R1-restricted names written into the progress log

- Date: 2026-12-04
- Task: found in T0.4, introduced in T0.3
- Rule: MASTER.md R1. The two proprietary names it restricts may appear only in the trademark notice in `README.md` (and in MASTER.md itself), "not in code, UI, identifiers, commit messages, package metadata or other docs".

## What happened

In T0.3 the agent ran an R1 check: a case-insensitive `grep` for the two names over the repository. The result was correct: only `README.md` and `docs/MASTER.md` contained them.

The agent then wrote that evidence into `docs/PROGRESS.md`, quoting the `grep` command literally. The command's pattern contains both names, so the evidence line itself broke the rule it reported on. The line was committed in 6ffe173.

In T0.4 a repository-wide `grep` run after writing the progress entry found it. That entry contained a second occurrence, which was never committed.

## Why it happened

- The check ran before the evidence was written, and was not run again on the final text.
- The scripted check of T0.4 covered only the new architecture documents, not `docs/PROGRESS.md`.

## What changed

- Both lines in `docs/PROGRESS.md` now describe the check without spelling out the names.
- The R1 name check now runs over the whole repository as the last step before every commit, after all documentation is written. Excluded: `README.md` and `docs/MASTER.md`. From T1.2 on, it should become part of `pnpm check`, so it cannot be skipped. That is a proposal for T1.2.
- At first, the history was not rewritten, because `CLAUDE.md` forbids rewriting history. The repository had never been pushed, so the choice went to the maintainer (Checkpoint A, question 12).

## History cleanup (2026-12-04)

At Checkpoint A, the maintainer authorized a one-time rewrite of the unpushed local history, only to remove this line.

- **Method:** `git filter-branch --tree-filter` over `44575fa..main`, with a script that replaces exactly that line in `docs/PROGRESS.md` with the neutral wording. Nothing else was changed.
- **Backup removed:** the backup ref `refs/original/refs/heads/main` was then deleted, so the old history cannot be pushed by mistake.
- **Commit mapping (old → new):** 6ffe173 → e224052, a0f440f → 4cb73c3, 7ee556c → e614900, 5aca46b → 21d38dd. The earlier commits 00da022, 1591370 and 44575fa are unchanged.
- **Verification:**
  - The HEAD tree is identical before and after.
  - Authors, dates and messages are unchanged.
  - Only e224052 and 4cb73c3 differ from their originals, by that one line.
  - No commit on `main` contains the names outside `README.md` and `docs/MASTER.md`.
- **Old hashes:** references to 6ffe173 in older commit messages and in this file point to the original commit, which is no longer on `main`.
