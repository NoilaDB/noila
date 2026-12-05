// SPIKE T1.6d (spike branch only): calls the commands through the tauri-specta bindings and through the
// handwritten ts-rs wrappers in the running app, and shows what arrived.
import { Channel } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { isCommandError } from "../ipc/commands";
import { commands, type QueryEvent_Deserialize } from "../ipc/generated/specta";
import * as tsRs from "../ipc/spike/ts-rs-commands";
import type { QueryEvent } from "../ipc/generated/ts-rs/QueryEvent";

interface Outcome {
  name: string;
  value: unknown;
}

function describeRejection(error: unknown): unknown {
  return {
    rejected: true,
    typeof: typeof error,
    isCommandError: isCommandError(error),
    error,
  };
}

async function settle(name: string, run: () => Promise<unknown>): Promise<Outcome> {
  try {
    return { name, value: { resolved: await run() } };
  } catch (error: unknown) {
    return { name, value: describeRejection(error) };
  }
}

async function runAll(): Promise<Outcome[]> {
  const outcomes: Outcome[] = [];

  // The binding types the channel with the deserialize phase, although the payload is what Rust serializes
  // (QueryEvent_Serialize); typing it with the serialize phase fails the type check (finding).
  const spectaEvents: QueryEvent_Deserialize[] = [];
  const spectaChannel = new Channel<QueryEvent_Deserialize>((event) => {
    spectaEvents.push(event);
  });
  outcomes.push(
    await settle("specta runQuery", () =>
      commands.runQuery("SELECT 1", { flavor: "mysql" }, spectaChannel),
    ),
  );
  outcomes.push({ name: "specta channel events", value: spectaEvents });
  outcomes.push(
    await settle("specta runQuery empty", () =>
      commands.runQuery("", { flavor: "mysql" }, new Channel<QueryEvent_Deserialize>()),
    ),
  );
  outcomes.push(await settle("specta spikeDenied", () => commands.spikeDenied()));

  const tsRsEvents: QueryEvent[] = [];
  const tsRsChannel = new tsRs.Channel<QueryEvent>((event) => {
    tsRsEvents.push(event);
  });
  outcomes.push(
    await settle("ts-rs runQuery", () =>
      tsRs.runQuery(
        "SELECT 1",
        { rowLimit: null, timeoutMs: null, readOnly: false, flavor: "mariadb" },
        tsRsChannel,
      ),
    ),
  );
  outcomes.push({ name: "ts-rs channel events", value: tsRsEvents });

  const done = spectaEvents.find((event) => event.kind === "done");
  const rows = spectaEvents.find((event) => event.kind === "rows");
  outcomes.push({
    name: "precision",
    value: {
      rowsAffected: done?.rowsAffected,
      rowsAffectedIsSafeInteger: Number.isSafeInteger(done?.rowsAffected),
      secondRowFirstCell: rows?.rows[1]?.[0],
    },
  });
  return outcomes;
}

export function IpcSpike() {
  const [outcomes, setOutcomes] = useState<Outcome[] | null>(null);
  const text = outcomes === null ? "running…" : JSON.stringify(outcomes, null, 1);

  useEffect(() => {
    void runAll().then(setOutcomes);
  }, []);

  return (
    <div className="fixed inset-4 z-50 overflow-auto rounded border bg-background p-2 text-[11px] leading-tight shadow-lg">
      <div className="mb-1 flex gap-2">
        <strong>T1.6d IPC spike</strong>
        <button
          type="button"
          className="rounded border px-1"
          onClick={() => {
            void navigator.clipboard.writeText(text);
          }}
        >
          Copy results
        </button>
      </div>
      <pre className="whitespace-pre-wrap select-text" data-testid="ipc-spike-results">
        {text}
      </pre>
    </div>
  );
}
