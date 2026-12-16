// Running SQL on a tab session and keeping its results (MASTER.md §3.2, §7.3, T3.1b, ADR-0029). Rust streams the
// results over a channel (src-tauri/src/execute.rs); this module collects them into one entry per statement and
// acknowledges each chunk of rows once it holds it, which lets the next chunk come. The webview holds only the rows
// it asked for: each result set up to the row limit, and more only when the user loads more.

import { Channel } from "@tauri-apps/api/core";
import { commands } from "../ipc/bindings";
import type {
  BrowseRequest_Deserialize,
  Cell,
  CommandError_Deserialize,
  ExecEvent_Deserialize,
  ResultColumnItem,
} from "../ipc/bindings";

/** The rows of a result set that a run shows, and that "load more" adds, unless the user chooses otherwise (§7.3). */
export const DEFAULT_ROW_LIMIT = 1_000;

/** A statement's outcome. */
export interface Status {
  /** The rows that the statement changed. */
  affectedRows: number;
  /** The value generated for an AUTO_INCREMENT column, as text, because it can pass 2^53. */
  lastInsertId: string | null;
  /** The server's warnings, or `null` when the count could not be read (ADR-0028). */
  warnings: number | null;
  /** The server's information message. */
  info: string | null;
  /** The rows of the result set that the webview holds. */
  rows: number;
  /** Whether the result set has more rows after those. */
  truncated: boolean;
}

/** One statement of a run. */
export interface StatementResult {
  /** The columns of its result set, or `null` if it returned none. */
  columns: ResultColumnItem[] | null;
  /** The rows that the webview holds, each with one cell per column. */
  rows: Cell[][];
  /** Its outcome, or `null` while it runs, and for a statement that failed. */
  status: Status | null;
}

/** How a run ended. */
export type RunEnd =
  | { kind: "finished"; elapsedMs: number }
  /** A statement failed, or the run could not begin; the statements before it ran. */
  | { kind: "failed"; error: CommandError_Deserialize };

/** A run of SQL: its statements, in order, and how it ended. */
export interface Run {
  statements: StatementResult[];
  end: RunEnd;
}

export interface RunOptions {
  /** The most rows of each result set to hold. */
  rowLimit: number;
  /** Rows at the start of each result set that the webview holds already, from an earlier run of the same SQL. */
  skipRows?: number;
}

type ExecuteArgs = { rowLimit: number; skipRows?: number };

/** Runs a command that streams results with `start`, collects them, and resolves when every result has arrived. */
async function collect(
  options: RunOptions,
  start: (args: ExecuteArgs, channel: Channel<ExecEvent_Deserialize>) => Promise<null>,
): Promise<Run> {
  const statements: StatementResult[] = [];
  let executionId: string | null = null;
  let resolveEnd: (end: RunEnd) => void = () => undefined;
  const ended = new Promise<RunEnd>((resolve) => {
    resolveEnd = resolve;
  });

  const channel = new Channel<ExecEvent_Deserialize>((event) => {
    switch (event.kind) {
      case "started":
        executionId = event.executionId;
        break;
      case "resultStarted":
        statements.push({ columns: event.columns, rows: [], status: null });
        break;
      case "rows": {
        const current = statements.at(-1);
        if (current !== undefined) {
          for (const row of event.rows) {
            current.rows.push(row);
          }
        }
        // The rows are held: the next chunk may come. A failed acknowledgement leaves the run waiting until Rust ends
        // it with DB_RESULT_DELIVERY_FAILED, which the run reports.
        if (executionId !== null) {
          commands.acknowledgeRows(executionId).catch(() => undefined);
        }
        break;
      }
      case "statementEnded": {
        const current = statements.at(-1);
        const status: Status = {
          affectedRows: event.status.affectedRows,
          lastInsertId: event.status.lastInsertId ?? null,
          warnings: event.status.warnings ?? null,
          info: event.status.info ?? null,
          rows: event.status.rows,
          truncated: event.status.truncated,
        };
        if (current !== undefined && current.columns !== null && current.status === null) {
          current.status = status;
        } else {
          statements.push({ columns: null, rows: [], status });
        }
        break;
      }
      case "finished":
        resolveEnd({ kind: "finished", elapsedMs: event.elapsedMs });
        break;
      case "failed":
        resolveEnd({ kind: "failed", error: event.error });
        break;
    }
  });

  const args: ExecuteArgs = { rowLimit: options.rowLimit };
  if (options.skipRows !== undefined) {
    args.skipRows = options.skipRows;
  }
  // The command returns after it sent the last event, which may still be on its way.
  await start(args, channel);
  return { statements, end: await ended };
}

/**
 * Runs `sql`, which may hold several statements, on the tab session `sessionId`, and resolves when every result has
 * arrived. A failing statement ends the run with its error in {@link Run.end}; the promise rejects only when Tauri
 * could not run the command or deliver its results.
 */
export function execute(sessionId: string, sql: string, options: RunOptions): Promise<Run> {
  return collect(options, (args, channel) => commands.execute(sessionId, sql, args, channel));
}

/**
 * A SELECT that the app builds and that may run again, such as the rows of a table: only such a query can load more
 * rows, because loading more runs it again (ADR-0029). SQL that the user wrote is never one.
 */
export interface RerunnableQuery {
  run(options: RunOptions): Promise<Run>;
}

/**
 * One page of the rows of the table or view `name` in `database`, filtered and sorted as `request` asks, on the tab
 * session `sessionId` (T3.2, T3.3, ADR-0030, ADR-0031). Rust builds the SELECT through the engine's dialect (MASTER.md
 * §7.1). The result is marked truncated when another page follows. The promise rejects when Rust refuses the request,
 * as for a filter whose value is not a number, before anything runs.
 */
export function browseRows(
  sessionId: string,
  database: string,
  name: string,
  request: BrowseRequest_Deserialize,
): Promise<Run> {
  return collect({ rowLimit: request.pageSize }, (_args, channel) =>
    commands.browseTable(sessionId, database, name, request, channel),
  );
}

/** The codes of {@link loadMore}'s own failures. */
export type LoadMoreCode = "NOTHING_MORE_TO_LOAD" | "RESULT_CHANGED";

/** An Error with the fields of a command error, so that `isCommandError` accepts it as it accepts a command's. */
function failure(error: CommandError_Deserialize | { code: LoadMoreCode; message: string }): Error {
  return Object.assign(new Error(error.message), error);
}

function sameColumns(left: ResultColumnItem[], right: ResultColumnItem[]): boolean {
  return (
    left.length === right.length &&
    left.every((column, index) => {
      const other = right.at(index);
      return (
        other !== undefined && column.name === other.name && column.typeName === other.typeName
      );
    })
  );
}

/**
 * Loads up to `step` more rows of `result`, the result set of `query`: it runs the query again and receives only the
 * rows after those that `result` holds. Resolves to the result with the rows added. The rows may differ from a single
 * run's if the data changed in between, or if the query has no ORDER BY.
 *
 * Rejects with an Error that has the fields of a command error: `NOTHING_MORE_TO_LOAD` if `result` has no more rows,
 * `RESULT_CHANGED` if the query now returns other columns or several results, and the run's error if it fails.
 */
export async function loadMore(
  query: RerunnableQuery,
  result: StatementResult,
  step: number = DEFAULT_ROW_LIMIT,
): Promise<StatementResult> {
  if (result.columns === null || result.status?.truncated !== true) {
    throw failure({
      code: "NOTHING_MORE_TO_LOAD",
      message: "The result has no more rows to load.",
    });
  }
  const run = await query.run({ rowLimit: step, skipRows: result.rows.length });
  if (run.end.kind === "failed") {
    throw failure(run.end.error);
  }
  const [next, ...others] = run.statements;
  if (
    next?.columns == null ||
    next.status === null ||
    others.length > 0 ||
    !sameColumns(result.columns, next.columns)
  ) {
    throw failure({
      code: "RESULT_CHANGED",
      message: "The query now returns a different result. Run it again.",
    });
  }
  const rows = result.rows.concat(next.rows);
  return {
    columns: result.columns,
    rows,
    status: { ...next.status, rows: rows.length },
  };
}
