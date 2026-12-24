// The data tab of a table or view (MASTER.md §4.1, §7.2, §7.3, §7.5, T3.2, T3.3, T3.4, ADR-0030, ADR-0031,
// ADR-0032): its rows in the data grid, one page at a time, filtered and sorted on the server, and edited when the
// table has a key. The tab has a session of its own on the connection, opened when the tab is first shown and closed
// with the tab. Rust builds the SELECT and the edits' SQL through the engine's dialect. The user can begin a
// transaction on that session; edits are then applied in it, and saved when the user commits it (T3.5, ADR-0033).
// The selected cells can be copied, and the selected cell's whole value shown and edited in a panel (T3.6, ADR-0034).

import {
  ChevronLeftIcon,
  ChevronRightIcon,
  ChevronsLeftIcon,
  FilterIcon,
  PanelBottomIcon,
} from "lucide-react";
import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import { requestHostKeyDecision } from "../connections/host-key-store";
import { useConnectionsStore } from "../connections/connection-store";
import {
  type ApplyOutcomeItem_Serialize,
  commands,
  type CopyFormatItem,
  type EditingInfo_Serialize,
  type EditRequest,
  type EditStatementItem,
  type ResultColumnItem,
  type TabSessionOutcome,
} from "../ipc/bindings";
import { FailureMessage } from "../ipc/FailureMessage";
import { type Failure, failureOf, failureText } from "../ipc/failure";
import { isCut } from "../results/cell-model";
import { copyWhenReady } from "../results/clipboard";
import { DataGrid, type GridEditing, type GridPick } from "../results/DataGrid";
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
import { CellViewer, type Whole } from "./CellViewer";
import { copyRequest } from "./copy-model";
import { CopyMenu } from "./CopyMenu";
import { EditBar, StatementsDialog } from "./EditControls";
import {
  addRow,
  cellId,
  clearCell,
  columnEditing,
  type Draft,
  draftOf,
  type EditProblem,
  type Edits,
  editCount,
  editRequest,
  markOf,
  NO_EDITS,
  rowFindable,
  rowKey,
  setCell,
  shownRow,
  toggleDeleted,
} from "./edit-model";
import { FilterPanel } from "./FilterPanel";
import { Heading, Loading, RefreshButton } from "./tab-parts";
import {
  cancelCloseTab,
  closeTab,
  endTransaction,
  setTransaction,
  setUnapplied,
  type TabTarget,
  tabId,
  useTabsStore,
} from "./tabs-store";
import {
  CloseTransactionDialog,
  TransactionButtons,
  TransactionNotes,
  type TransactionReport,
} from "./TransactionControls";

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

/** What the last apply or its check found, shown under the edit toolbar. */
type Report =
  | { kind: "applied"; outcome: Extract<ApplyOutcomeItem_Serialize, { kind: "applied" }> }
  | {
      kind: "rolledBack";
      row: number;
      outcome: Extract<ApplyOutcomeItem_Serialize, { kind: "rolledBack" }>;
    }
  | { kind: "problem"; problem: EditProblem }
  | { kind: "failed"; failure: Failure };

/** The dialog that shows the edits' SQL: only to read, or to confirm on a production connection. */
interface Dialog {
  kind: "preview" | "production";
  statements: EditStatementItem[];
  request: EditRequest;
  rowOfEdit: number[];
}

/** The failures after which the tab's transaction is not open any more, and what it did is not saved. */
const ENDS_TRANSACTION: ReadonlySet<string> = new Set([
  "CONNECTION_LOST",
  "SESSION_NOT_OPEN",
  "EDIT_ROLLBACK_FAILED",
  "TRANSACTION_ENDED",
  "TRANSACTION_ROLLBACK_FAILED",
]);

const NO_PICK: GridPick = { cell: null, rows: [], area: null };

/** The whole binary values that the cell viewer asked for, by cell, of the rows of `result`. */
interface WholeOf {
  result: StatementResult | null;
  values: ReadonlyMap<string, Whole>;
}

/** What the last copy did. */
type CopyReport =
  { kind: "copied"; rows: number; format: CopyFormatItem } | { kind: "failed"; failure: Failure };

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
  // What the table allows to edit, read on the tab session with each Refresh; `null` until then, read-only.
  const [info, setInfo] = useState<EditingInfo_Serialize | null>(null);
  const [edits, setEdits] = useState<Edits>(NO_EDITS);
  const [pick, setPick] = useState<GridPick>(NO_PICK);
  const [report, setReport] = useState<Report | null>(null);
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [busy, setBusy] = useState(false);
  const connection = useConnectionsStore((state) =>
    state.connections.find((found) => found.id === connectionId),
  );
  const production = connection?.settings.production === true;
  const tab = tabId("data", target);
  const edited = editCount(edits);
  const dirty = edited > 0;
  // The store holds the transaction's state, because closing the tab or its connection depends on it.
  const transaction = useTabsStore((state) => state.transactions[tab]);
  const transactionOpen = transaction === "open";
  const asksToClose = useTabsStore((state) => state.closing === tab) && transactionOpen;
  const [transactionReport, setTransactionReport] = useState<TransactionReport | null>(null);
  const [viewerOpen, setViewerOpen] = useState(false);
  const viewerId = useId();
  const [wholeOf, setWholeOf] = useState<WholeOf>({ result: null, values: new Map() });
  const [copyReport, setCopyReport] = useState<CopyReport | null>(null);

  // Closing the tab asks while edits are not applied (§7.2).
  useEffect(() => {
    setUnapplied(tab, edited);
  }, [tab, edited]);
  useEffect(
    () => () => {
      setUnapplied(tab, 0);
      setTransaction(tab, null);
    },
    [tab],
  );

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
    // Every call that waits for the same opening shares it, so a session that opens after the tab closed is closed
    // once, however many calls wait for it.
    opening.current ??= sessionFrom(() =>
      withOpen(connectionId, () => commands.openTabSession(connectionId)),
    )
      .then((opened) => {
        if (closed.current) {
          commands.closeTabSession(opened.sessionId).catch(() => undefined);
          throw commandFailure("SESSION_NOT_OPEN", "The tab was closed.");
        }
        session.current = opened;
        setTimeZone(opened.timeZone);
        return opened;
      })
      .finally(() => {
        opening.current = null;
      });
    return opening.current;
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
          const { code } = failureOf(error);
          if (ENDS_TRANSACTION.has(code)) {
            endTransaction(tab);
          }
          if (attempt === 0 && code === "SESSION_NOT_OPEN") {
            session.current = null;
            continue;
          }
          throw error;
        }
      }
    },
    [openSession, tab],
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
          // Staged edits belong to the rows that they were made on.
          setEdits(NO_EDITS);
          setPick(NO_PICK);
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

  useEffect(() => {
    let current = true;
    onSession(
      (sessionId) => commands.tableEditing(sessionId, database, name),
      () => current,
    ).then(
      (read) => {
        if (current) {
          setInfo(read);
        }
      },
      () => {
        // Without it the rows stay read-only; the rows' own load shows what failed.
        if (current) {
          setInfo(null);
        }
      },
    );
    return () => {
      current = false;
    };
  }, [onSession, database, name, round]);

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

  const shown = shownResult(load);
  const pageRows = shown?.rows;
  const shownColumns = shown?.columns ?? null;
  const getRow = useCallback(
    (index: number) =>
      pageRows === undefined ? undefined : shownRow(edits, pageRows, shownColumns ?? [], index),
    [pageRows, shownColumns, edits],
  );
  const key = info?.key ?? null;

  const editing = useMemo<GridEditing | undefined>(() => {
    if (key === null || pageRows === undefined || shownColumns === null) {
      return undefined;
    }
    const allowed = shownColumns.map(
      (column) =>
        columnEditing(
          column,
          info?.columns.find((found) => found.name === column.name),
        ) === "text",
    );
    return {
      editable: (row, column) =>
        !busy &&
        allowed[column] === true &&
        (row >= pageRows.length || rowFindable(pageRows, shownColumns, key, row)),
      mark: (row, column) => markOf(edits, pageRows.length, row, column),
      onEdit: (row, column, text) => {
        setReport(null);
        setEdits((current) => setCell(current, pageRows, row, column, text));
      },
    };
  }, [key, pageRows, shownColumns, info, edits, busy]);

  /** The rows that the delete button acts on: the selected rows, or the selected cell's row. */
  const pickedRows = pick.rows.length > 0 ? pick.rows : pick.cell === null ? [] : [pick.cell.row];
  const ownPicked = pickedRows.filter((row) => pageRows !== undefined && row < pageRows.length);
  const deleting =
    pickedRows.length === 0
      ? null
      : ownPicked.length > 0 && ownPicked.every((row) => edits.deletes.has(row))
        ? "restore"
        : "delete";

  /** The whole values of the shown rows; those of the rows before a Refresh do not count. */
  const wholes = wholeOf.result === shown ? wholeOf.values : null;
  const wholeHex = (row: number, column: number) => {
    const whole = wholes?.get(cellId(row, column));
    return whole?.kind === "ready" ? whole.hex : undefined;
  };
  /** The selected cell, with how it can be edited: a value of which only the start is known, once it is whole. */
  const picked = (() => {
    const cell = pick.cell;
    const column = cell === null ? undefined : shownColumns?.[cell.column];
    const value = cell === null ? undefined : getRow(cell.row)?.[cell.column];
    if (cell === null || column === undefined || value === undefined || pageRows === undefined) {
      return null;
    }
    const allowed = info?.columns.find((found) => found.name === column.name);
    const mark = markOf(edits, pageRows.length, cell.row, cell.column);
    const how = columnEditing(column, allowed);
    // A text column can hold bytes that are not text; they are shown, and not edited.
    const fits =
      typeof value !== "object" || value === null || Array.isArray(value) || how === "hex";
    const findable =
      key !== null &&
      shownColumns !== null &&
      (cell.row >= pageRows.length || rowFindable(pageRows, shownColumns, key, cell.row));
    const read = cell.row < pageRows.length ? pageRows[cell.row]?.[cell.column] : undefined;
    const known = !isCut(read) || wholeHex(cell.row, cell.column) !== undefined;
    return {
      cell,
      column,
      value,
      isDefault: mark === "default",
      findable,
      editing: !busy && findable && fits && known && mark !== "deleted" ? how : null,
      nullable: allowed?.nullable === true,
    };
  })();
  const canSetNull = picked !== null && picked.editing !== null && picked.nullable;

  /** Stages `draft` in the selected cell. */
  const stage = (draft: Draft) => {
    const cell = pick.cell;
    if (cell !== null && pageRows !== undefined) {
      setReport(null);
      setEdits((current) =>
        setCell(current, pageRows, cell.row, cell.column, draft, wholeHex(cell.row, cell.column)),
      );
    }
  };

  /** Reads the whole bytes of `cell`, if the page holds only their start and its row has a key. */
  const readWhole = (cell: GridPick["cell"], again = false) => {
    const column = cell === null ? undefined : shownColumns?.[cell.column];
    const value = cell === null ? undefined : pageRows?.[cell.row]?.[cell.column];
    if (cell === null || column === undefined || !isCut(value) || key === null) {
      return;
    }
    const id = cellId(cell.row, cell.column);
    const rowsKey =
      pageRows === undefined || shownColumns === null
        ? null
        : rowKey(pageRows, shownColumns, key, cell.row);
    if (rowsKey === null || (!again && wholes?.has(id) === true)) {
      return;
    }
    const put = (whole: Whole) => {
      setWholeOf((current) => ({
        result: shown,
        values: new Map(current.result === shown ? current.values : []).set(id, whole),
      }));
    };
    // The answer for rows that were replaced meanwhile is dropped.
    const answer = (whole: Whole) => {
      setWholeOf((current) =>
        current.result === shown
          ? { ...current, values: new Map(current.values).set(id, whole) }
          : current,
      );
    };
    put({ kind: "loading" });
    onSession(
      (sessionId) =>
        commands.cellValue(sessionId, database, name, {
          key: rowsKey,
          column: column.name,
          shown: { byteLength: value.byteLength, preview: value.preview },
          srid: "srid" in value ? value.srid : null,
        }),
      () => !closed.current,
    ).then(
      ({ hex }) => {
        answer({ kind: "ready", hex });
      },
      (error: unknown) => {
        answer({ kind: "failed", failure: failureOf(error) });
      },
    );
  };

  const copy = (format: CopyFormatItem) => {
    const request =
      pick.area === null || pageRows === undefined || shownColumns === null
        ? null
        : copyRequest(format, pick.area, shownColumns, {
            getRow,
            isDefault: (row, column) => markOf(edits, pageRows.length, row, column) === "default",
            keyOf: (row) => (key === null ? null : rowKey(pageRows, shownColumns, key, row)),
            timeZone,
          });
    if (request === null) {
      return;
    }
    setCopyReport(null);
    copyWhenReady(
      onSession(
        (sessionId) => commands.copyRows(sessionId, database, name, request),
        () => !closed.current,
      ),
    ).then(
      () => {
        setCopyReport({ kind: "copied", rows: request.rows.length, format });
      },
      (error: unknown) => {
        setCopyReport({ kind: "failed", failure: failureOf(error) });
      },
    );
  };

  /** The request of the staged edits, or `null` after showing what is wrong with them. */
  const prepare = () => {
    if (key === null || pageRows === undefined || shownColumns === null || info === null) {
      return null;
    }
    const whole = new Map(
      [...(wholes ?? [])].flatMap(([id, value]) =>
        value.kind === "ready" ? [[id, value.hex] as const] : [],
      ),
    );
    const prepared = editRequest(edits, pageRows, shownColumns, key, info.columns, whole);
    if (prepared.kind === "problem") {
      setReport({ kind: "problem", problem: prepared.problem });
      return null;
    }
    return prepared;
  };

  const showStatements = (kind: Dialog["kind"]) => {
    const prepared = prepare();
    if (prepared === null) {
      return;
    }
    setReport(null);
    setBusy(true);
    onSession(
      (sessionId) => commands.previewEdits(sessionId, database, name, prepared.request),
      () => !closed.current,
    ).then(
      (statements) => {
        setBusy(false);
        setDialog({ kind, statements, request: prepared.request, rowOfEdit: prepared.rowOfEdit });
      },
      (error: unknown) => {
        setBusy(false);
        setReport({ kind: "failed", failure: failureOf(error) });
      },
    );
  };

  const begin = () => {
    setTransactionReport(null);
    setTransaction(tab, null);
    setBusy(true);
    onSession(
      (sessionId) => commands.beginTransaction(sessionId),
      () => !closed.current,
    ).then(
      () => {
        // The transaction of a tab that closed meanwhile ended with its session.
        if (!closed.current) {
          setBusy(false);
          setTransaction(tab, "open");
        }
      },
      (error: unknown) => {
        setBusy(false);
        setTransactionReport({ kind: "failed", failure: failureOf(error) });
      },
    );
  };

  /** Commits the open transaction or rolls it back, and then closes the tab or reads the rows again. */
  const endWith = (end: "commit" | "rollback", close: boolean) => {
    setReport(null);
    setTransactionReport(null);
    setBusy(true);
    onSession(
      (sessionId) =>
        end === "commit"
          ? commands.commitTransaction(sessionId)
          : commands.rollbackTransaction(sessionId),
      () => !closed.current,
    ).then(
      () => {
        if (close) {
          closeTab(tab);
          return;
        }
        setBusy(false);
        setTransaction(tab, null);
        setTransactionReport({ kind: end === "commit" ? "committed" : "rolledBack" });
        reload();
      },
      (error: unknown) => {
        const failure = failureOf(error);
        setBusy(false);
        if (close) {
          cancelCloseTab();
        }
        if (failure.code === "TRANSACTION_COMMIT_FAILED") {
          // Whether it was committed is not known, so the line that says that nothing was saved does not show.
          setTransaction(tab, null);
        }
        // The line about the ended transaction already says this.
        if (failure.code !== "TRANSACTION_ENDED") {
          setTransactionReport({ kind: "failed", failure });
        }
      },
    );
  };

  const runApply = (request: EditRequest, rowOfEdit: number[]) => {
    // Rust applies nothing if the server does not agree: without the transaction, the edits would be saved at once.
    const within = useTabsStore.getState().transactions[tab] === "open";
    setDialog(null);
    setReport(null);
    setTransactionReport(null);
    setBusy(true);
    onSession(
      (sessionId) => commands.applyEdits(sessionId, database, name, request, within),
      () => !closed.current,
    ).then(
      (outcome) => {
        setBusy(false);
        if (within && !outcome.transactionOpen) {
          endTransaction(tab);
        }
        if (outcome.kind === "applied") {
          setReport({ kind: "applied", outcome });
          setEdits(NO_EDITS);
          reload();
        } else {
          setReport({ kind: "rolledBack", row: rowOfEdit[outcome.edit] ?? 0, outcome });
        }
      },
      (error: unknown) => {
        setBusy(false);
        if (failureOf(error).code === "TRANSACTION_OPEN" && !closed.current) {
          setTransaction(tab, "open");
        }
        setReport({ kind: "failed", failure: failureOf(error) });
      },
    );
  };

  const apply = () => {
    if (production) {
      showStatements("production");
      return;
    }
    const prepared = prepare();
    if (prepared !== null) {
      runApply(prepared.request, prepared.rowOfEdit);
    }
  };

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
          disabled={columns.length === 0 || dirty}
          onClick={() => {
            setPanelOpen((open) => !open);
          }}
        >
          <FilterIcon aria-hidden="true" />
          {filters > 0 ? t("data.filterCount", { count: filters }) : t("data.filter")}
        </Button>
        <CopyMenu disabled={pick.area === null} onCopy={copy} />
        <Button
          variant={viewerOpen ? "secondary" : "outline"}
          size="xs"
          aria-expanded={viewerOpen}
          aria-controls={viewerOpen ? viewerId : undefined}
          onClick={() => {
            setViewerOpen(!viewerOpen);
            if (!viewerOpen) {
              readWhole(pick.cell);
            }
          }}
        >
          <PanelBottomIcon aria-hidden="true" />
          {t("data.viewer.label")}
        </Button>
        <TransactionButtons
          open={transactionOpen}
          busy={busy}
          staged={dirty}
          onBegin={begin}
          onCommit={() => {
            endWith("commit", false);
          }}
          onRollback={() => {
            endWith("rollback", false);
          }}
        />
        <RefreshButton
          onClick={() => {
            // The rows that come are the saved ones, so the notes about the last transaction have been read.
            setTransactionReport(null);
            if (transaction === "ended") {
              setTransaction(tab, null);
            }
            reload();
          }}
          disabled={dirty || busy}
        />
      </Heading>
      <TransactionNotes ended={transaction === "ended"} report={transactionReport} />
      {panelOpen && !dirty ? (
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
          {editing === undefined ? (
            info?.readOnly == null ? null : (
              <p
                role="note"
                className="shrink-0 border-b px-3 py-1.5 text-xs text-muted-foreground"
              >
                {info.readOnly.kind === "noKey"
                  ? t("data.edit.readOnly.noKey")
                  : t("data.edit.readOnly.keyNotComparable", { column: info.readOnly.column })}
              </p>
            )
          ) : (
            <EditBar
              count={edited}
              busy={busy}
              deleting={deleting}
              canSetNull={canSetNull}
              onAddRow={() => {
                setReport(null);
                setEdits(addRow);
              }}
              onDelete={() => {
                setReport(null);
                setEdits((current) => toggleDeleted(current, shown.rows.length, pickedRows));
              }}
              onSetNull={() => {
                stage(null);
              }}
              onDiscard={() => {
                setReport(null);
                setEdits(NO_EDITS);
              }}
              onPreview={() => {
                showStatements("preview");
              }}
              onApply={apply}
            />
          )}
          {report === null ? null : (
            <EditReport
              report={report}
              onReconnect={() => {
                reconnect(
                  () => {
                    setReport(null);
                  },
                  (failure) => {
                    setReport({ kind: "failed", failure });
                  },
                );
              }}
            />
          )}
          {copyReport?.kind === "failed" ? (
            <div className="shrink-0 border-b px-3 py-2 text-xs">
              <FailureMessage failure={copyReport.failure} />
            </div>
          ) : null}
          <div className="min-h-0 flex-1">
            <DataGrid
              columns={shown.columns}
              rowCount={shown.rows.length + edits.inserts.length}
              getRow={getRow}
              sessionTimeZone={timeZone}
              label={t("data.label", { name })}
              sort={query.sort}
              {...(dirty
                ? {}
                : {
                    onHeaderClick: (column: string) => {
                      applyQuery({ ...query, sort: nextSort(query.sort, column) });
                    },
                  })}
              onPick={(next) => {
                setPick(next);
                setCopyReport(null);
                if (viewerOpen) {
                  readWhole(next.cell);
                }
              }}
              onCopy={() => {
                copy("values");
              }}
              {...(editing === undefined ? {} : { editing })}
            />
          </div>
          {viewerOpen ? (
            <CellViewer
              id={viewerId}
              selected={
                picked === null
                  ? null
                  : {
                      column: picked.column,
                      row: picked.cell.row + 1,
                      cell: picked.value,
                      isDefault: picked.isDefault,
                      draft: draftOf(edits, shown.rows.length, picked.cell.row, picked.cell.column),
                      whole: picked.findable
                        ? (wholes?.get(cellId(picked.cell.row, picked.cell.column)) ?? {
                            kind: "unread",
                          })
                        : undefined,
                      editing: picked.editing,
                      nullable: picked.nullable,
                    }
              }
              onEdit={stage}
              onUndo={() => {
                const cell = pick.cell;
                if (cell !== null) {
                  setReport(null);
                  setEdits((current) =>
                    clearCell(current, shown.rows.length, cell.row, cell.column),
                  );
                }
              }}
              onRetry={() => {
                readWhole(pick.cell, true);
              }}
            />
          ) : null}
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
            {copyReport?.kind === "copied" ? (
              <span role="status">
                {t("data.copy.copied", {
                  count: copyReport.rows,
                  format: t(`data.copy.formats.${copyReport.format}`),
                })}
              </span>
            ) : null}
            <span className="flex-1" />
            <label className="flex items-center gap-1">
              {t("data.pageSize")}
              <select
                className="h-6 rounded-md border bg-background px-1 text-xs text-foreground"
                value={page.size}
                disabled={load.kind === "loading" || dirty}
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
              disabled={load.kind === "loading" || dirty || page.offset === 0}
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
              disabled={load.kind === "loading" || dirty || page.offset === 0}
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
              disabled={load.kind === "loading" || dirty || shown.status?.truncated !== true}
              onClick={() => {
                showPage({ ...page, offset: page.offset + page.size });
              }}
            >
              <ChevronRightIcon aria-hidden="true" />
            </Button>
          </footer>
        </>
      ) : null}
      <StatementsDialog
        open={dialog !== null}
        title={
          dialog?.kind === "production"
            ? t("data.edit.productionTitle")
            : t("data.edit.previewTitle")
        }
        intro={
          dialog?.kind === "production"
            ? t(
                transactionOpen
                  ? "data.edit.inTransaction.productionIntro"
                  : "data.edit.productionIntro",
                { connection: connection?.settings.name ?? "" },
              )
            : t(transactionOpen ? "data.edit.inTransaction.previewIntro" : "data.edit.previewIntro")
        }
        statements={dialog?.statements ?? []}
        warn={production}
        {...(dialog?.kind === "production"
          ? {
              onApply: () => {
                runApply(dialog.request, dialog.rowOfEdit);
              },
            }
          : {})}
        onClose={() => {
          setDialog(null);
        }}
      />
      <CloseTransactionDialog
        open={asksToClose}
        name={name}
        staged={edited}
        busy={busy}
        onCommit={() => {
          endWith("commit", true);
        }}
        onRollback={() => {
          endWith("rollback", true);
        }}
        onClose={cancelCloseTab}
      />
    </div>
  );
}

/** What the last apply found: saved, rolled back with the edit's row, a value to correct, or a failure. */
function EditReport({ report, onReconnect }: { report: Report; onReconnect: () => void }) {
  const { t } = useTranslation();
  const box = "flex shrink-0 flex-col gap-1 border-b px-3 py-2 text-xs";
  switch (report.kind) {
    case "applied":
      return (
        <p role="status" className={box}>
          {t(
            report.outcome.transactionOpen
              ? "data.edit.inTransaction.applied"
              : "data.edit.applied",
            report.outcome,
          )}
        </p>
      );
    case "problem": {
      const { row, column, problem } = report.problem;
      return (
        <p role="alert" className={`${box} text-destructive`}>
          {t(`data.edit.problems.${problem}`, { row: row + 1, column })}
        </p>
      );
    }
    case "rolledBack": {
      const { reason, sql, transactionOpen } = report.outcome;
      const texts = transactionOpen ? "data.edit.inTransaction.rolledBack" : "data.edit.rolledBack";
      const row = report.row + 1;
      return (
        <div role="alert" className={box}>
          <p className="text-destructive">
            {reason.kind === "rows"
              ? t(`${texts}.rows`, { row, rows: reason.rows })
              : reason.kind === "warnings"
                ? t(`${texts}.warnings`, { row, count: reason.count })
                : t(`${texts}.failed`, { row })}
          </p>
          {reason.kind === "failed" ? <p>{failureText(t, failureOf(reason.error))}</p> : null}
          <pre
            aria-label={t("data.edit.statement")}
            className="font-mono break-all whitespace-pre-wrap text-muted-foreground select-text"
          >
            {sql}
          </pre>
        </div>
      );
    }
    case "failed":
      return (
        <div className={box}>
          <FailureMessage failure={report.failure} />
          {report.failure.code === "CONNECTION_LOST" ? (
            <Button variant="outline" size="xs" className="self-start" onClick={onReconnect}>
              {t("tree.menu.reconnect")}
            </Button>
          ) : null}
        </div>
      );
  }
}
