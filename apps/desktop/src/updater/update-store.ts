// In-app updates in the UI (MASTER.md §9.2, ADR-0015): the state of the update dialog, the status-bar indicator
// and the automatic-check setting. The actions that change it are in update-actions.ts; this module loads no IPC
// code, so that the test setup can reset the state before a test mocks the IPC. Nothing here is persisted in the
// webview: the setting lives in the app database.

import { create } from "zustand";
import type { UpdateInfo_Serialize } from "../ipc/bindings";

export type UpdateInfo = UpdateInfo_Serialize;

/** A failed step, by its command error code; `code` is `UNKNOWN` when the rejection was not a command error. */
export interface UpdateFailure {
  code: string;
  detail?: string;
}

export type UpdatePhase =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "upToDate" }
  | { kind: "available"; update: UpdateInfo }
  | { kind: "installing"; update: UpdateInfo }
  | { kind: "failed"; failure: UpdateFailure; update?: UpdateInfo };

export interface UpdateState {
  phase: UpdatePhase;
  /** Whether the update dialog is open. */
  dialogOpen: boolean;
  /** The automatic-check setting; `null` until it is read, or when it cannot be read. */
  checkAutomatically: boolean | null;
}

export const INITIAL_UPDATE_STATE: UpdateState = {
  phase: { kind: "idle" },
  dialogOpen: false,
  checkAutomatically: null,
};

export const useUpdateStore = create<UpdateState>()(() => INITIAL_UPDATE_STATE);

/** The update that the dialog and the indicator show, if one was found. */
export function updateOf(phase: UpdatePhase): UpdateInfo | undefined {
  return phase.kind === "available" || phase.kind === "installing" || phase.kind === "failed"
    ? phase.update
    : undefined;
}
