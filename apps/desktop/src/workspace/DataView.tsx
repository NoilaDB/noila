// The data tab of a table or view (MASTER.md §4.1, §7.2, §7.3, T3.2, T3.3, ADR-0030, ADR-0031): its rows in the
// data grid, one page at a time, filtered and sorted on the server. The tab has a session of its own on the
// connection, opened when the tab is first shown and closed with the tab. Rust builds the SELECT through the
// engine's dialect.

import { ChevronLeftIcon, ChevronRightIcon, ChevronsLeftIcon, FilterIcon } from "lucide-react";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import { requestHostKeyDecision } from "../connections/host-key-store";
import { commands, type ResultColumnItem, type TabSessionOutcome } from "../ipc/bindings";
import { FailureMessage } from "../ipc/FailureMessage";
import { type Failure, failureOf } from "../ipc/failure";
import { DataGrid } from "../results/DataGrid";
import { browseRows, type StatementResult } from "../results/execute";
import { withSecrets } from "../secrets/vault-actions";
import { withOpen } from "../tree/tree-actions";
import {
  activeCount,
  browseRequest,
  EMPTY_QUERY,
  FIRST_PAGE,
  nextSort,
  PAGE_SIZES,
  type Page,
  type Query,
} from "./browse-model";
import { FilterPanel } from "./FilterPanel";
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
  const [query, setQuery] = useState<Query>(EMPTY_QUERY);
  const [page, setPage] = useState<Page>(FIRST_PAGE);
  const [panelOpen, setPanelOpen] = useState(false);
  // The columns of the last result: the filters name them, and their types choose each value's literal.
  const [columns, setColumns] = useState<readonly ResultColumnItem[]>([]);
  const knownColumns = useRef<readonly ResultColumnItem[]>([]);
  const panelId = useId();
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
    const request = browseRequest(query, page, knownColumns.current);
    onSession(
      async (sessionId) => {
        const run = await browseRows(sessionId, database, name, request);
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
          if (result.columns !== null) {
            knownColumns.current = result.columns;
            setColumns(result.columns);
          }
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
  }, [onSession, database, name, round, query, page]);

  // A new load shows the rows that it replaces until its own come.
  const loading = () => {
    setLoad((current) => ({ kind: "loading", previous: shownResult(current) }));
  };
  const reload = () => {
    loading();
    setRound((value) => value + 1);
  };
  const showPage = (next: Page) => {
    loading();
    setPage(next);
  };
  // Other filters or another sort start again at the first page.
  const applyQuery = (next: Query) => {
    loading();
    setQuery(next);
    setPage((current) => ({ ...current, offset: 0 }));
  };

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

  const getRow = useCallback((index: number) => shownResult(load)?.rows[index], [load]);
  const shown = shownResult(load);

  const filters = activeCount(query);
  const first = page.offset + 1;
  const status = () => {
    if (load.kind === "loading" || shown === null) {
      return t("tree.status.loading");
    }
    const count = shown.rows.length;
    if (page.offset === 0 && shown.status?.truncated !== true) {
      return t("data.rows", { count });
    }
    return count === 0
      ? t("data.noRowsOnPage")
      : t("data.rowsRange", { first, last: page.offset + count });
  };

  return (
    <div className="flex h-full flex-col">
      <Heading target={target}>
        <Button
          variant={filters > 0 ? "secondary" : "outline"}
          size="xs"
          aria-expanded={panelOpen}
          aria-controls={panelOpen ? panelId : undefined}
          disabled={columns.length === 0}
          onClick={() => {
            setPanelOpen((open) => !open);
          }}
        >
          <FilterIcon aria-hidden="true" />
          {filters > 0 ? t("data.filterCount", { count: filters }) : t("data.filter")}
        </Button>
        <RefreshButton onClick={reload} />
      </Heading>
      {panelOpen ? (
        <FilterPanel id={panelId} columns={columns} query={query} onApply={applyQuery} />
      ) : null}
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
              sort={query.sort}
              onHeaderClick={(column) => {
                applyQuery({ ...query, sort: nextSort(query.sort, column) });
              }}
            />
          </div>
          <footer className="flex shrink-0 flex-wrap items-center gap-x-3 gap-y-1 border-t px-3 py-1.5 text-xs text-muted-foreground">
            <span role="status" className="select-text">
              {status()}
            </span>
            {query.sort === null ? null : (
              <span className="select-text">
                {t(query.sort.descending ? "data.sortedDescending" : "data.sortedAscending", {
                  column: query.sort.column,
                })}
              </span>
            )}
            {timeZone === null ? null : (
              <span className="select-text">{t("data.timeZone", { zone: timeZone })}</span>
            )}
            <span className="flex-1" />
            <label className="flex items-center gap-1">
              {t("data.pageSize")}
              <select
                className="h-6 rounded-md border bg-background px-1 text-xs text-foreground"
                value={page.size}
                disabled={load.kind === "loading"}
                onChange={(event) => {
                  showPage({ size: Number(event.target.value), offset: 0 });
                }}
              >
                {PAGE_SIZES.map((size) => (
                  <option key={size} value={size}>
                    {size.toLocaleString()}
                  </option>
                ))}
              </select>
            </label>
            <Button
              variant="outline"
              size="icon-xs"
              aria-label={t("data.firstPage")}
              disabled={load.kind === "loading" || page.offset === 0}
              onClick={() => {
                showPage({ ...page, offset: 0 });
              }}
            >
              <ChevronsLeftIcon aria-hidden="true" />
            </Button>
            <Button
              variant="outline"
              size="icon-xs"
              aria-label={t("data.previousPage")}
              disabled={load.kind === "loading" || page.offset === 0}
              onClick={() => {
                showPage({ ...page, offset: Math.max(0, page.offset - page.size) });
              }}
            >
              <ChevronLeftIcon aria-hidden="true" />
            </Button>
            <Button
              variant="outline"
              size="icon-xs"
              aria-label={t("data.nextPage")}
              disabled={load.kind === "loading" || shown.status?.truncated !== true}
              onClick={() => {
                showPage({ ...page, offset: page.offset + page.size });
              }}
            >
              <ChevronRightIcon aria-hidden="true" />
            </Button>
          </footer>
        </>
      ) : null}
    </div>
  );
}
