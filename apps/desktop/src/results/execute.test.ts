import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ExecEvent_Deserialize } from "../ipc/bindings";
import { isCommandError } from "../ipc/command-error";
import { argsOf, commandsCalled, respond } from "../test/ipc";
import {
  browseRows,
  execute,
  loadMore,
  type RerunnableQuery,
  type StatementResult,
} from "./execute";

const { invoke, FakeChannel } = vi.hoisted(() => {
  /** The channel that the command receives: a test sends its events. */
  class FakeChannel {
    constructor(readonly onmessage: (event: ExecEvent_Deserialize) => void) {}
  }
  return { invoke: vi.fn(), FakeChannel };
});

vi.mock("@tauri-apps/api/core", () => ({ invoke, Channel: FakeChannel }));

const columns = [
  { name: "id", typeName: "BIGINT UNSIGNED" },
  { name: "label", typeName: "VARCHAR" },
];

function status(rows: number, truncated: boolean) {
  return { affectedRows: 0, lastInsertId: null, warnings: 0, info: null, rows, truncated };
}

/**
 * Answers `execute` and `browse_table` by sending `events` over their channel, after the command has returned when
 * `late` is set.
 */
function streams(events: ExecEvent_Deserialize[], late = false) {
  const answer = ({ onEvent }: Record<string, unknown>) => {
    const channel = onEvent as InstanceType<typeof FakeChannel>;
    const send = () => {
      for (const event of events) {
        channel.onmessage(event);
      }
    };
    if (late) {
      setTimeout(send, 10);
    } else {
      send();
    }
    return null;
  };
  respond(invoke, { execute: answer, browse_table: answer, acknowledge_rows: () => null });
}

beforeEach(() => {
  invoke.mockReset();
});

describe("execute", () => {
  it("collects each statement's columns, rows and status, and acknowledges each chunk", async () => {
    streams([
      { kind: "started", executionId: "execution-7" },
      { kind: "resultStarted", columns },
      { kind: "rows", rows: [["18446744073709551615", "max"]] },
      { kind: "rows", rows: [[1, null]] },
      { kind: "statementEnded", status: status(2, false) },
      {
        kind: "statementEnded",
        status: {
          affectedRows: 3,
          lastInsertId: "42",
          warnings: null,
          info: "Records: 3  Duplicates: 0  Warnings: 0",
          rows: 0,
          truncated: false,
        },
      },
      { kind: "finished", statements: 2, elapsedMs: 12 },
    ]);
    const run = await execute("tab-1", "SELECT ...; INSERT ...", { rowLimit: 1_000 });
    expect(run).toEqual({
      statements: [
        {
          columns,
          rows: [
            ["18446744073709551615", "max"],
            [1, null],
          ],
          status: status(2, false),
        },
        {
          columns: null,
          rows: [],
          status: {
            affectedRows: 3,
            lastInsertId: "42",
            warnings: null,
            info: "Records: 3  Duplicates: 0  Warnings: 0",
            rows: 0,
            truncated: false,
          },
        },
      ],
      end: { kind: "finished", elapsedMs: 12 },
    });
    expect(commandsCalled(invoke)).toEqual(["execute", "acknowledge_rows", "acknowledge_rows"]);
    expect(argsOf(invoke, "acknowledge_rows")).toEqual([
      { executionId: "execution-7" },
      { executionId: "execution-7" },
    ]);
    const [args] = argsOf(invoke, "execute");
    expect(args).toMatchObject({
      sessionId: "tab-1",
      sql: "SELECT ...; INSERT ...",
      options: { rowLimit: 1_000 },
    });
  });

  it("reads missing optional fields as null", async () => {
    streams([
      { kind: "started", executionId: "execution-1" },
      { kind: "statementEnded", status: { affectedRows: 0, rows: 0, truncated: false } },
      { kind: "finished", statements: 1, elapsedMs: 0 },
    ]);
    const run = await execute("tab-1", "DO 1", { rowLimit: 1_000 });
    expect(run.statements).toEqual([
      {
        columns: null,
        rows: [],
        status: {
          affectedRows: 0,
          lastInsertId: null,
          warnings: null,
          info: null,
          rows: 0,
          truncated: false,
        },
      },
    ]);
  });

  it("waits for events that come after the command returned", async () => {
    streams(
      [
        { kind: "started", executionId: "execution-1" },
        { kind: "resultStarted", columns },
        { kind: "rows", rows: [[1, "one"]] },
        { kind: "statementEnded", status: status(1, false) },
        { kind: "finished", statements: 1, elapsedMs: 3 },
      ],
      true,
    );
    const run = await execute("tab-1", "SELECT", { rowLimit: 1_000 });
    expect(run.statements[0]?.rows).toEqual([[1, "one"]]);
    expect(run.end).toEqual({ kind: "finished", elapsedMs: 3 });
  });

  it("ends with the error of a failing statement, after the statements before it", async () => {
    const error = {
      code: "DB_SERVER_ERROR",
      message: "Table 'missing' doesn't exist",
      serverCode: "1146",
    };
    streams([
      { kind: "started", executionId: "execution-1" },
      { kind: "statementEnded", status: status(0, false) },
      { kind: "resultStarted", columns },
      { kind: "failed", error },
    ]);
    const run = await execute("tab-1", "DO 1; SELECT * FROM missing", { rowLimit: 1_000 });
    expect(run.statements).toHaveLength(2);
    expect(run.statements[1]).toEqual({ columns, rows: [], status: null });
    expect(run.end).toEqual({ kind: "failed", error });
    expect(isCommandError(error)).toBe(true);
  });

  it("rejects when Tauri refuses the command", async () => {
    respond(invoke, {
      execute: () => {
        throw new Error("execute not allowed");
      },
    });
    await expect(execute("tab-1", "SELECT 1", { rowLimit: 1_000 })).rejects.toThrow(
      "execute not allowed",
    );
  });
});

describe("browseRows", () => {
  it("browses a page of a table with browse_table, so that Rust builds its SQL", async () => {
    streams([
      { kind: "started", executionId: "execution-1" },
      { kind: "resultStarted", columns },
      { kind: "rows", rows: [[1, "one"]] },
      { kind: "statementEnded", status: status(1, true) },
      { kind: "finished", statements: 1, elapsedMs: 3 },
    ]);
    const request = {
      filters: [
        {
          column: "label",
          operator: "startsWith" as const,
          value: { kind: "text" as const, text: "uz" },
        },
      ],
      matchAny: false,
      condition: "id < 8",
      order: [{ column: "id", descending: true }],
      pageSize: 1,
      offset: 3,
    };
    const run = await browseRows("tab-1", "noila_fixture", "texts", request);
    expect(commandsCalled(invoke)).toEqual(["browse_table", "acknowledge_rows"]);
    expect(argsOf(invoke, "browse_table")[0]).toMatchObject({
      sessionId: "tab-1",
      database: "noila_fixture",
      name: "texts",
      request,
    });
    expect(run.statements).toEqual([{ columns, rows: [[1, "one"]], status: status(1, true) }]);
  });
});

describe("loadMore", () => {
  // A SELECT that the app builds, run again with the rows that the webview holds.
  const query: RerunnableQuery = {
    run: (options) => execute("tab-1", "SELECT id, label FROM t", options),
  };
  const held: StatementResult = {
    columns,
    rows: [
      [1, "one"],
      [2, "two"],
    ],
    status: status(2, true),
  };

  it("runs the query again for the rows after those it holds, and adds them", async () => {
    streams([
      { kind: "started", executionId: "execution-2" },
      { kind: "resultStarted", columns },
      { kind: "rows", rows: [[3, "three"]] },
      { kind: "statementEnded", status: status(1, false) },
      { kind: "finished", statements: 1, elapsedMs: 4 },
    ]);
    const more = await loadMore(query, held, 2);
    expect(argsOf(invoke, "execute")[0]).toMatchObject({
      sessionId: "tab-1",
      sql: "SELECT id, label FROM t",
      options: { rowLimit: 2, skipRows: 2 },
    });
    expect(more).toEqual({
      columns,
      rows: [
        [1, "one"],
        [2, "two"],
        [3, "three"],
      ],
      status: status(3, false),
    });
    expect(held.rows).toHaveLength(2);
  });

  it("asks for a thousand rows by default", async () => {
    streams([
      { kind: "started", executionId: "execution-3" },
      { kind: "resultStarted", columns },
      { kind: "statementEnded", status: status(0, false) },
      { kind: "finished", statements: 1, elapsedMs: 4 },
    ]);
    const more = await loadMore(query, held);
    expect(argsOf(invoke, "execute")[0]).toMatchObject({
      options: { rowLimit: 1_000, skipRows: 2 },
    });
    expect(more.rows).toHaveLength(2);
    expect(more.status).toEqual(status(2, false));
  });

  it("refuses a result without more rows", async () => {
    await expect(loadMore(query, { ...held, status: status(2, false) })).rejects.toMatchObject({
      code: "NOTHING_MORE_TO_LOAD",
      message: "The result has no more rows to load.",
    });
    await expect(
      loadMore(query, { columns: null, rows: [], status: status(0, false) }),
    ).rejects.toMatchObject({
      code: "NOTHING_MORE_TO_LOAD",
    });
    expect(commandsCalled(invoke)).toEqual([]);
  });

  it("refuses a result that changed", async () => {
    streams([
      { kind: "started", executionId: "execution-4" },
      { kind: "resultStarted", columns: [{ name: "id", typeName: "INT" }] },
      { kind: "rows", rows: [[3]] },
      { kind: "statementEnded", status: status(1, false) },
      { kind: "finished", statements: 1, elapsedMs: 4 },
    ]);
    const changed = loadMore(query, held, 2);
    await expect(changed).rejects.toMatchObject({
      code: "RESULT_CHANGED",
      message: "The query now returns a different result. Run it again.",
    });
    await changed.catch((error: unknown) => {
      expect(isCommandError(error)).toBe(true);
    });
  });

  it("rejects with the error of a failed run", async () => {
    streams([
      { kind: "started", executionId: "execution-5" },
      {
        kind: "failed",
        error: { code: "CONNECTION_LOST", message: "the server closed the connection" },
      },
    ]);
    const failed = loadMore(query, held, 2);
    await expect(failed).rejects.toMatchObject({
      code: "CONNECTION_LOST",
      message: "the server closed the connection",
    });
    await failed.catch((error: unknown) => {
      expect(isCommandError(error)).toBe(true);
    });
  });
});
