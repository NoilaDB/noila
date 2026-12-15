# ADR-0026: Session manager: metadata and tab sessions, lost connections, reconnect, and closing at exit
- Status: accepted
- Date: 2026-12-15

## Context

T2.9 (MASTER.md §13) is the session manager of §7.2: a metadata session and per-tab sessions, reconnect, and clean shutdown. Its acceptance criteria are tests for dropped connections and for shutdown with open sessions.

§7.2 says:
- Each connection has one metadata session, plus one user session per open tab.
- Transaction state belongs to a session.
- On a dropped connection, the session is marked dead and reconnect is offered. Statements are never replayed silently.
- Closing a tab with an open transaction or unapplied edits asks the user.

What existed before:
- T2.8 (ADR-0025) kept one metadata session per open connection, in a map in `sessions.rs`, for the object tree.
- That session was never marked dead. After a drop, every request failed with the driver's error, and so did every retry (KI-33).
- Nothing was closed when the app quit; the operating system closed the sockets, so servers counted aborted clients.
- No tab had a session of its own. The structure and DDL tabs read metadata.
- The driver already ends a session after an error that ends it (`DbError::ends_session`: `ConnectionLost` and `SessionClosed`), and after a command that was dropped before it finished (ADR-0004 point 5). Later calls fail with `SessionClosed`.

The maintainer answered three questions before work started (2026-12-15):
1. Tab sessions: "Rust'da tayyorlash (Recommended)". T2.9 builds per-tab sessions in Rust, with commands that open, reconnect and close them, tested without a UI. The structure and DDL tabs stay on the metadata session. The data and query tabs of Phase 3 are the first to use tab sessions.
2. Drop detection: "Ishlatganda (Recommended)". A drop is found when the session is next used; nothing is sent to the server in the background. A command that gets no answer in time also counts as a drop, so that a silent drop does not hang the tree. The connection is then marked lost, and the UI offers Reconnect.
3. Shutdown: "Jim yopish (Recommended)". When the app quits, every session and SSH tunnel is closed properly, waiting a few seconds at most. The user is not asked.

## Options considered

1. **When a drop is found.**
   - a. On the next command, with a time limit for each command.
   - b. A keep-alive ping every N seconds. That is traffic that the user did not ask for, on servers that bill or log every statement. It also finds a drop only within N seconds.
   - c. TCP keep-alive on the socket. It is slow by default, and no help through an SSH tunnel, whose local socket stays up.
2. **What a lost session does.**
   - a. It stays lost: every command fails at once with `CONNECTION_LOST`, without reaching the driver, until the user reconnects.
   - b. Reconnect and run the command again. §7.2 forbids replaying statements silently.
   - c. Drop the session, so that the next command fails with `CONNECTION_NOT_OPEN`. The UI then opens the connection again by itself (ADR-0025), which is the same silent replay.
3. **Tab sessions without a tab that uses them.**
   - a. Rust commands and their tests now; a UI consumer in Phase 3. See the maintainer's answer 1.
   - b. Move the structure and DDL tabs onto tab sessions. They only read metadata, and each would cost a connection.
4. **Closing at exit.**
   - a. Close everything in `RunEvent::Exit`, with a time limit. See the maintainer's answer 3.
   - b. Ask the user when sessions are open. Nothing can be lost yet: there are no transactions or edits until Phase 3.
5. **The shutdown test.**
   - a. The WebDriver smoke test closes the window as a user would, and the server's `Aborted_clients` count stays the same.
   - b. Ending the WebDriver session. The drivers end the app's process, so the app never gets to close anything.

## Decision

Options 1a, 2a, 3a, 4a and 5a.

1. **The manager.** `apps/desktop/src-tauri/src/sessions/manager.rs` holds the state, and `sessions.rs` holds the commands.
   - Each open connection has its saved settings' server summary, its SSH tunnel if any, its metadata session, and its tab sessions.
   - Each session is in a slot with one of three states: open, lost (with the failure), or closed.
   - A slot has its own async lock, so one session runs one command at a time, and sessions of the same connection run in parallel.
   - A connection's tab sessions share its tunnel: one tunnel forwards many connections (ADR-0022). A dead tunnel is replaced, and the old one closed, when a session connects again.
2. **Commands.** Every command that uses a session runs through `Sessions::run`.
   - It fails with `CONNECTION_NOT_OPEN` for a connection that is not open, and `SESSION_NOT_OPEN` for a tab session that is not open.
   - It fails with `CONNECTION_LOST` for a lost session, without calling the driver.
   - A driver error that ends the session (`DbError::ends_session`) marks the session lost, and the command fails with `CONNECTION_LOST`. Other errors, such as a server error, leave it open.
   - A command that gets no answer within 60 seconds (`COMMAND_TIMEOUT`) is dropped, and the session is marked lost. The driver ends a session whose command was dropped (ADR-0004 point 5), so it is not used again. Metadata commands are short; Phase 3's queries need their own limits and cancellation (§7.3).
   - The failure's message is the reason: the driver's message, the tunnel's reason when the tunnel closed, or "The server did not answer within 60 seconds."
3. **Reconnect.** `reconnect_connection(id)` replaces a lost metadata session with a new one, through the same steps as opening: secrets, the SSH tunnel and its host key prompt, the driver.
   - It does nothing to an open session, and opens a connection that is not open.
   - A failed reconnect leaves the session lost.
   - `open_connection` on a connection with a lost session returns the summary and keeps the session lost, so the UI cannot open it again by mistake.
4. **Tab sessions.**
   - `open_tab_session(connection_id)` connects a new session on an open connection and returns its ID (`tab-1`, `tab-2`, ...) and the server summary, or the host key prompt.
   - `reconnect_tab_session(session_id)` and `close_tab_session(session_id)` act on one session. Closing a connection closes its tab sessions.
   - A lost tab session leaves the connection's other sessions open.
   - The confirmation before closing a tab with an open transaction or unapplied edits (§7.2) comes with the transactions and edits of Phase 3.
5. **The UI.** The tree's connection state gains `lost`.
   - A command that fails with `CONNECTION_LOST` marks an open connection lost.
   - The connection shows "Connection lost" as its only child, with the reason as the row's title.
   - The connection's menu offers Reconnect. Enter on the row, F5 and Refresh reconnect it too, because the user asked for it.
   - After reconnecting, the tree loads the databases and the expanded folders again.
   - A structure or DDL tab whose load failed with `CONNECTION_LOST` offers Reconnect instead of Try again, and loads again after it.
   - Expanding a lost connection does not open it.
6. **Closing at exit.** `main` builds the app and closes every connection in `RunEvent::Exit`, waiting at most 3 seconds (`CLOSE_SESSIONS_TIMEOUT`).
   - Connections close in parallel. Each session gets at most 2 seconds (`CLOSE_TIMEOUT`); a session that does not close in time is dropped, and its socket closes with the process.
   - A session that is running a command is closed after the command; at exit, the 3-second limit applies.
   - Lost sessions are dropped, not closed again. Tunnels close after their sessions.
7. **IPC.** Four new commands: `reconnect_connection`, `open_tab_session`, `reconnect_tab_session` and `close_tab_session`, each with its permission in `capabilities/main.json`. There are 33 permissions now.
8. **Tests.**
   - The manager's unit tests use a fake session that answers, fails with a server error, loses its connection, or never answers.
     - They cover: a lost connection and a timed-out command (on tokio's paused clock), with no command reaching the driver again; server errors that keep the session open; reconnecting; tab sessions; closing; and quitting with open, lost and hanging sessions.
   - The driver's `int_connect` test, on all four servers:
     - `KILL` on the session's connection makes the next command fail with `ConnectionLost`, and the one after with `SessionClosed`.
     - Closing sessions leaves `Aborted_clients` unchanged, while a session dropped without closing raises it by one.
   - The WebDriver smoke test (ADR-0025):
     - It `KILL`s the tree's connection, refreshes it, and finds "Connection lost". No new connection appears.
     - It reconnects from the menu and finds the expanded table again, on a new connection.
     - It closes the window, which quits the app. The app's connections are gone, and `Aborted_clients` is unchanged.
     - The smoke build alone gets the capability `webdriver-close` (`core:window:allow-close`), which lets the test close the window. Its configuration names the app's capabilities, because a list of capabilities replaces the capability files. A Vitest test checks that every capability file is named, and that the app's own configuration has no `allow-close`.
   - `tokio`'s `test-util` feature is a development dependency only, for the paused clock.

## Consequences

- KI-33 is closed. A drop is found only when the session is next used, and a silent drop after up to 60 seconds (KI-37).
- No statement is run twice behind the user's back: a lost session stays lost until the user reconnects.
- Phase 3's data and query tabs get their sessions from `open_tab_session`. They also bring the confirmation before closing a tab with an open transaction or edits, the time limits of queries, and cancellation (§7.3).
- Quitting can take up to 3 seconds longer when a server or tunnel does not answer.
- The app's `tokio` dependency gains the `rt` feature, for closing connections side by side (`JoinSet`), and `time`, for the command and close time limits. `tokio` is already in the binary through Tauri, so nothing new ships (`docs/runtime-deps.md`).

## Verification

See `docs/PROGRESS.md`, entry T2.9. In short:
- `cargo test -p noila`: the manager's 16 unit tests and the session DTO tests pass.
- `pnpm check:int` on Windows: `int_connect` with the killed-connection and clean-close steps on all four servers, and `int_smoke` with the lost-connection, reconnect and quit steps, pass.
- The smoke test's first run found a bug: the exit handler made its time limit outside the async runtime, so the app panicked at exit ("there is no reactor running") and left its connection to the operating system. The test failed with `Aborted_clients` 2 instead of 1. The time limit is now made inside the runtime, and the test passes.
- A mutation of the clean-close step, dropping sessions instead of closing them, failed on MySQL 8.4 ("left: 8, right: 5").
- Vitest: the tree marks a lost connection, runs nothing again, and reconnects from Enter, F5 and the menu; a failed or refused reconnect keeps it lost; a lost tab offers Reconnect.
- Not verified: the tests on Linux before the pull request's CI; macOS; SSH tunnels that drop in the running app, which the unit tests cover only with a fake session.
