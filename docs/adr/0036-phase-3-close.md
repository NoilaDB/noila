# ADR-0036: Phase 3 close: a shorter manual test script, and data to edit
- Status: accepted
- Date: 2026-12-24

## Context

T3.8 (MASTER.md §13) is "Phase close", with Checkpoint D (§12): the maintainer runs a manual test script on Windows 11, reviews the known issues, and tags and publishes v0.3.0. ADR-0027 set how such a script is made, with the servers of `pnpm manual:servers`.

What the last checkpoint taught (docs/PROGRESS.md, "Checkpoint D, the short route"):

- The script of v0.2 was planned for three hours. The maintainer took a short route, and most steps of parts 6 to 10 were not run.
- Copying the random passwords from the servers' window failed several times.
- The script of v0.3 needs tables whose rows may be changed, a large table, an image and a long text, which the servers did not have, and a second user who changes a row at the right moment.

## Options considered

| Question | Options | Chosen |
|---|---|---|
| What the script repeats | every feature since v0.1; what is new | what is new, and KI-64, which was fixed since. Connections, TLS, SSH and the tree did not change, and the integration tests cover them |
| What a step is for | proving that the feature works; what a person must see or feel | the second, with one walk through each feature in the installed app. The integration tests prove the rest on four servers |
| The rows to edit | `noila_fixture`; a database of their own | their own, `noila_manual`: tests rely on the exact rows of `noila_fixture` |
| The second user | a cloned connection in Noila; a SQL client; commands of the helper | commands of the helper, `people` and `change`: one word each, and no second password |
| The password | from the printed list; on the clipboard | `password` puts MySQL 8.4's on the clipboard through Windows' `clip`; the list stays |

## Decision

1. `docs/manual-tests/v0.3.md` has ten parts for about an hour, and keeps the order of v0.2: the draft is built, installed over the last version, tested, and then published.
2. `crates/test-support/sql/noila_manual.sql` has `people` and `documents`. `pnpm manual:servers` loads it into every server, adds the app's icon as the image, and makes the 1,000,000 rows of `noila_fixture.big_rows` on MySQL 8.4.
3. The helper has three new commands for MySQL 8.4: `password`, `people` (the committed rows, as another connection sees them) and `change` (adds 1 to a balance).
4. `int_manual_servers` checks the new data, `people` and `change`.

## Consequences

- The visual items of T3.2 to T3.6, which waited for a person, are steps of the script.
- Steps that v0.2's checkpoint did not run stay not run, and are not repeated here (KI-27).
- A change to `noila_manual.sql` or to an English text of the app must change the script too.
- `password` works only on Windows, where the script is run.

## What was verified, and what was not

See docs/PROGRESS.md, T3.8. Not verified: `password` with the real clipboard, and the script itself, which is Checkpoint D.
