# ADR-0033: Manual transactions in a tab
- Status: accepted
- Date: 2026-12-24

## Context

T3.5 (MASTER.md §13) is "Manual transaction mode. Begin, Commit, Rollback per tab, a visible indicator, a prompt on close. AC: integration tests." The only tab with a session of its own is the data tab (ADR-0030); query tabs come in Phase 4 and will use the same commands.

What shaped the decisions:

- **§7.2.** Transaction state belongs to a session, and closing a tab with an open transaction asks the user.
- **An implicit commit.** On MySQL and MariaDB, `START TRANSACTION` commits the transaction that is open. The Apply of ADR-0032 begins with it, so in a manual transaction it would save everything without asking.
- **The server can end a transaction by itself.** It rolls back all of a deadlock's victim, not only its statement, and a lost connection takes its transaction with it. MariaDB, with `innodb_snapshot_isolation` (on by default since 11.6), also rolls back the whole transaction when it locks a row that another session changed since the transaction's snapshot (error 1020). After that the session is in autocommit mode, so the next statement would be saved at once.
- **Repeatable reads.** In the servers' default isolation level, a transaction keeps reading the rows as they were at its first read.

## Options considered

| Question | Options | Chosen |
|---|---|---|
| Knowing whether a transaction is open | the app counts Begin and Commit; the status flags of the last reply; ask the server | ask the server: `DO 0`, whose reply has the flag `SERVER_STATUS_IN_TRANS`. The last reply is not enough, because an error reply has no flags, and an error is what ends a transaction |
| Apply in an open transaction | refuse it; `START TRANSACTION` as before; a savepoint | a savepoint before the first statement. A failed Apply goes back to it, so the transaction keeps what it did before |
| When the webview and the server disagree | trust the webview; trust the server; refuse | refuse: Apply says whether it expects an open transaction, and nothing runs if the server does not agree |
| Begin while a transaction is open | send it; an error; nothing | nothing: the open one stays |
| Commit's time limit | the 60 seconds of other commands; none | none: a commit that is given up has an unknown outcome |
| Commit on a production connection | ask again; do not | do not: Apply has already shown the statements and asked, and the mode exists so that the user decides when to commit |
| Closing the tab | Rollback without asking; ask with Commit, Rollback and Cancel | ask. The data tab shows the question itself, because it has the session, so the tab is selected first |

## Decision

1. **The driver trait** gains `in_transaction`, `savepoint` and `rollback_to_savepoint`. MySQL's savepoint always has the same name, so a new one replaces the last.
2. **`apply_plan`** takes `ApplyIn::OwnTransaction` or `ApplyIn::OpenTransaction`, and first asks the server; if it does not agree, the error is `TransactionChanged`. In the user's transaction it sets the savepoint, runs the statements, and does not commit. Both outcomes say whether the user's transaction is open after them. When the savepoint cannot be gone back to, the server is asked again: if no transaction is open, the server ended it, and that is the outcome; otherwise the session is closed.
3. **Commands.** `begin_transaction`, `commit_transaction` and `rollback_transaction` act on a tab session, and `apply_edits` takes `inTransaction`. New errors: `TRANSACTION_ENDED` (none is open, nothing ran), `TRANSACTION_OPEN` (one is open that the webview did not expect), `TRANSACTION_COMMIT_FAILED` (the session is closed, and whether the changes were saved is not known) and `TRANSACTION_ROLLBACK_FAILED` (the session is closed, which rolls back).
4. **The webview.** The tab's heading has "Begin transaction", or, while one is open, "Transaction open" with Commit and Rollback; a dot marks the tab. After either, the rows are read again. Both are disabled while edits are staged, because reading the rows drops them. The state is in the tabs store: `open`, or `ended` when the transaction ended without the user, which shows a line until the next Refresh or Begin. Disconnecting ends the transactions of the connection's tabs in the same way.
5. **Closing.** Closing a tab with an open transaction asks: Commit and close, Roll back and close, or Cancel. If the commit fails, the tab stays and says so.

## Consequences

- Each Apply has one round trip more, also without a manual transaction.
- In a transaction, Refresh shows the rows as of its first read, with its own changes. To see another session's change, the user commits or rolls back first; the report of a failed Apply says so.
- An open transaction holds its row locks, and blocks changes to the table's structure, until it ends. Noila sets no limit on how long.
- Tables of engines without transactions, such as MyISAM, save each change at once, and neither Rollback nor a failed Apply undoes it (KI-65).
- Quitting the app, disconnecting or deleting the connection with an open transaction does not ask; the server rolls it back (KI-62).
- The SQL editor (Phase 4) can run `COMMIT` or a statement that commits implicitly by itself, so its tabs must ask `in_transaction` after each execution.

## What was verified, and what was not

See docs/PROGRESS.md, T3.5. Not verified here: macOS, Narrator, and isolation levels other than the servers' defaults.
