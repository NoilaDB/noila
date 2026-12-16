// The data tab of a table or view (MASTER.md §4.1, §7.2, §7.3, T3.2, ADR-0030): its rows in the data grid, the first
// 1,000 and then more on request. The tab has a session of its own on the connection, opened when the tab is first
// shown and closed with the tab. Rust builds the SELECT through the engine's dialect; sorting, filters and paging
// come with T3.3.

import { ListPlusIcon } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import { requestHostKeyDecision } from "../connections/host-key-store";
import { commands, type TabSessionOutcome } from "../ipc/bindings";
import { FailureMessage } from "../ipc/FailureMessage";
import { type Failure, failureOf } from "../ipc/failure";
import { DataGrid } from "../results/DataGrid";
import { DEFAULT_ROW_LIMIT, loadMore, type StatementResult, tableRows } from "../results/execute";
import { withSecrets } from "../secrets/vault-actions";
import { withOpen } from "../tree/tree-actions";
import { Heading, Loading, RefreshButton } from "./tab-parts";
import type { TabTarget } from "./tabs-store";

/** A tab session: its ID and the session's time zone, which labels TIMESTAMP columns. */
interface Session {
  sessionId: string;
  timeZone: string;
}

/** A Refresh keeps showing the rows that it replaces, so that the grid keeps its column widths and its scroll. */
type Load =
  | { kind: "loading"; previous: StatementResult | null }
  | { kind: "ready"; result: StatementResult }
  | { kind: "failed"; failure: Failure };

function shownResult(load: Load): StatementResult | null {
  switch (load.kind) {
    case "loading":
      return load.previous;
    case "ready":
      return load.result;
    case "failed":
      return null;
  }
}

interface More {
  loading: boolean;
  failure: Failure | null;
}

/** An Error with the fields of a command error, so that `failureOf` keeps its code. */
function commandFailure(code: string, message: string): Error {
  return Object.assign(new Error(message), { code });
}

/** Opens or reconnects a tab session, asking for the vault and for an unknown SSH host key as the tree does. */
async function sessionFrom(call: () => Promise<TabSessionOutcome>): Promise<Session> {
  for (;;) {
    const outcome = await withSecrets(call);
    if (outcome.kind === "opened") {
      return { sessionId: outcome.sessionId, timeZone: outcome.server.sessionTimeZone };
    }
    if (!(await requestHostKeyDecision(outcome.prompt))) {
      throw commandFailure(
        "SSH_HOST_KEY_UNKNOWN",
        "The SSH server's key was not trusted, so the connection was not opened.",
      );
    }
  }
}

export function DataView({ target }: { target: TabTarget }) {
  const { t } = useTranslation();
  const session = useRef<Session | null>(null);
  const opening = useRef<Promise<Session> | null>(null);
  const closed = useRef(false);
  const [timeZone, setTimeZone] = useState<string | null>(null);
  const [load, setLoad] = useState<Load>({ kind: "loading", previous: null });
  const [round, setRound] = useState(0);
  const [more, setMore] = useState<More>({ loading: false, failure: null });
  const { connectionId, database, name } = target;

  // The session closes with the tab. One that is still opening closes when it opens.
  useEffect(() => {
    closed.current = false;
    return () => {
      closed.current = true;
      const open = session.current;
      session.current = null;
      if (open !== null) {
        commands.closeTabSession(open.sessionId).catch(() => undefined);
      }
    };
  }, []);

  const openSession = useCallback(async (): Promise<Session> => {
    if (session.current !== null) {
      return session.current;
    }
    opening.current ??= sessionFrom(() =>
      withOpen(connectionId, () => commands.openTabSession(connectionId)),
    ).finally(() => {
      opening.current = null;
    });
    const opened = await opening.current;
    if (closed.current) {
      commands.closeTabSession(opened.sessionId).catch(() => undefined);
      throw commandFailure("SESSION_NOT_OPEN", "The tab was closed.");
    }
    session.current = opened;
    setTimeZone(opened.timeZone);
    return opened;
  }, [connectionId]);

  /**
   * Runs `call` on the tab's session, unless `wanted` says that its result is no longer wanted once the session is
   * open. A session that was closed with its connection is replaced once: nothing ran on it.
   */
  const onSession = useCallback(
    async <T,>(call: (sessionId: string) => Promise<T>, wanted: () => boolean): Promise<T> => {
      for (let attempt = 0; ; attempt += 1) {
        const { sessionId } = await openSession();
        if (!wanted()) {
          throw commandFailure("CANCELLED", "The result is no longer wanted.");
        }
        try {
          return await call(sessionId);
        } catch (error: unknown) {
          if (attempt === 0 && failureOf(error).code === "SESSION_NOT_OPEN") {
            session.current = null;
            continue;
          }
          throw error;
        }
      }
    },
    [openSession],
  );

  useEffect(() => {
    let current = true;
    onSession(
      async (sessionId) => {
        const run = await tableRows(sessionId, database, name).run({ rowLimit: DEFAULT_ROW_LIMIT });
        if (run.end.kind === "failed") {
          throw Object.assign(new Error(run.end.error.message), run.end.error);
        }
        const [result] = run.statements;
        if (result?.columns == null) {
          throw commandFailure("RESULT_CHANGED", "The table returned no rows to show.");
        }
        return result;
      },
      () => current,
    ).then(
      (result) => {
        if (current) {
          setLoad({ kind: "ready", result });
        }
      },
      (error: unknown) => {
        if (current) {
          setLoad({ kind: "failed", failure: failureOf(error) });
        }
      },
    );
    return () => {
      current = false;
    };
  }, [onSession, database, name, round]);

  // Each load counts, so that rows that come after a Refresh do not replace its result.
  const generation = useRef(0);
  const reload = useCallback(() => {
    generation.current += 1;
    setLoad((current) => ({ kind: "loading", previous: shownResult(current) }));
    setMore({ loading: false, failure: null });
    setRound((value) => value + 1);
  }, []);

  /**
   * Replaces the lost session with a new one, then runs `after`. Only the user's click does this (ADR-0026). A session
   * that Rust no longer has, as after the connection was closed, is opened again.
   */
  const reconnect = (after: () => void, failed: (failure: Failure) => void) => {
    const replace = async (): Promise<Session> => {
      const lost = session.current;
      if (lost !== null) {
        try {
          const opened = await sessionFrom(() => commands.reconnectTabSession(lost.sessionId));
          if (!closed.current) {
            session.current = opened;
            setTimeZone(opened.timeZone);
          }
          return opened;
        } catch (error: unknown) {
          if (failureOf(error).code !== "SESSION_NOT_OPEN") {
            throw error;
          }
          session.current = null;
        }
      }
      return openSession();
    };
    replace().then(after, (error: unknown) => {
      failed(failureOf(error));
    });
  };

  const showMore = (result: StatementResult) => {
    const started = generation.current;
    const wanted = () => !closed.current && generation.current === started;
    setMore({ loading: true, failure: null });
    onSession((sessionId) => loadMore(tableRows(sessionId, database, name), result), wanted).then(
      (next) => {
        if (wanted()) {
          setLoad({ kind: "ready", result: next });
          setMore({ loading: false, failure: null });
        }
      },
      (error: unknown) => {
        if (wanted()) {
          setMore({ loading: false, failure: failureOf(error) });
        }
      },
    );
  };

  const getRow = useCallback((index: number) => shownResult(load)?.rows[index], [load]);
  const shown = shownResult(load);

  return (
    <div className="flex h-full flex-col">
      <Heading target={target}>
        <RefreshButton onClick={reload} />
      </Heading>
      {load.kind === "loading" && load.previous === null ? <Loading /> : null}
      {load.kind === "failed" ? (
        <div className="flex flex-col gap-2 p-3 text-sm">
          <FailureMessage failure={load.failure} />
          <Button
            variant="outline"
            size="xs"
            className="self-start"
            onClick={() => {
              if (load.failure.code === "CONNECTION_LOST") {
                reconnect(reload, (failure) => {
                  setLoad({ kind: "failed", failure });
                });
              } else {
                reload();
              }
            }}
          >
            {load.failure.code === "CONNECTION_LOST"
              ? t("tree.menu.reconnect")
              : t("common.tryAgain")}
          </Button>
        </div>
      ) : null}
      {shown?.columns != null ? (
        <>
          <div className="min-h-0 flex-1">
            <DataGrid
              columns={shown.columns}
              rowCount={shown.rows.length}
              getRow={getRow}
              sessionTimeZone={timeZone}
              label={t("data.label", { name })}
            />
          </div>
          <footer className="flex shrink-0 flex-wrap items-center gap-x-3 gap-y-1 border-t px-3 py-1.5 text-xs text-muted-foreground">
            <span role="status" className="select-text">
              {load.kind === "loading"
                ? t("tree.status.loading")
                : shown.status?.truncated === true
                  ? t("data.rowsAndMore", { count: shown.rows.length })
                  : t("data.rows", { count: shown.rows.length })}
            </span>
            {timeZone === null ? null : (
              <span className="select-text">{t("data.timeZone", { zone: timeZone })}</span>
            )}
            <span className="flex-1" />
            {more.failure === null ? null : (
              <div className="w-full basis-full text-sm text-foreground">
                <FailureMessage failure={more.failure} />
              </div>
            )}
            {shown.status?.truncated === true ? (
              <Button
                variant="outline"
                size="xs"
                disabled={more.loading || load.kind === "loading"}
                onClick={() => {
                  const result = shown;
                  if (more.failure?.code === "CONNECTION_LOST") {
                    setMore({ loading: true, failure: null });
                    reconnect(
                      () => {
                        showMore(result);
                      },
                      (failure) => {
                        setMore({ loading: false, failure });
                      },
                    );
                  } else {
                    showMore(result);
                  }
                }}
              >
                <ListPlusIcon aria-hidden="true" />
                {more.loading
                  ? t("data.loadingMore")
                  : more.failure?.code === "CONNECTION_LOST"
                    ? t("data.reconnectAndLoadMore")
                    : t("data.loadMore")}
              </Button>
            ) : null}
          </footer>
        </>
      ) : null}
    </div>
  );
}
