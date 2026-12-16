// A stand-in for Tauri's `Channel` in tests that mock `@tauri-apps/api/core`:
// `vi.mock("@tauri-apps/api/core", async () => ({ invoke, Channel: (await import("../test/channel")).FakeChannel }))`.
// A command's handler sends events to the webview with `streams`.

import type { Cell, ExecEvent_Deserialize } from "../ipc/bindings";
import type { Handler } from "./ipc";

/** The channel that a command receives: the test sends its events. */
export class FakeChannel {
  constructor(readonly onmessage: (event: ExecEvent_Deserialize) => void) {}
}

/** A handler for `execute` or `browse_table` that sends `events` over the command's channel. */
export function streams(
  events: ExecEvent_Deserialize[] | ((args: Record<string, unknown>) => ExecEvent_Deserialize[]),
): Handler {
  return (args) => {
    const channel = args.onEvent as FakeChannel;
    for (const event of typeof events === "function" ? events(args) : events) {
      channel.onmessage(event);
    }
    return null;
  };
}

/** The events of a run that returns one result set with `rows`, and `truncated` if more rows follow. */
export function resultEvents(
  columns: { name: string; typeName: string }[],
  rows: Cell[][],
  truncated: boolean,
): ExecEvent_Deserialize[] {
  return [
    { kind: "started", executionId: "execution-1" },
    { kind: "resultStarted", columns },
    ...(rows.length === 0 ? [] : [{ kind: "rows" as const, rows }]),
    {
      kind: "statementEnded",
      status: {
        affectedRows: 0,
        lastInsertId: null,
        warnings: 0,
        info: null,
        rows: rows.length,
        truncated,
      },
    },
    { kind: "finished", statements: 1, elapsedMs: 3 },
  ];
}
