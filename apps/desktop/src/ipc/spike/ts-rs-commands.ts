// SPIKE T1.6d: with ts-rs only the types are generated; the command wrappers stay handwritten like these.
import { Channel, invoke } from "@tauri-apps/api/core";
import type { QueryEvent } from "../generated/ts-rs/QueryEvent";
import type { QueryId } from "../generated/ts-rs/QueryId";
import type { QueryOptions } from "../generated/ts-rs/QueryOptions";

export function openLogFolder(): Promise<null> {
  return invoke<null>("open_log_folder");
}

export function runQuery(
  sql: string,
  options: QueryOptions,
  onEvent: Channel<QueryEvent>,
): Promise<QueryId> {
  return invoke<QueryId>("run_query", { sql, options, onEvent });
}

export function spikeDenied(): Promise<null> {
  return invoke<null>("spike_denied");
}

export { Channel };
