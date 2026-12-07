// The actions of the update dialog, the status-bar indicator and the automatic check (MASTER.md §9.2, ADR-0015).
// The Rust side checks, verifies and installs (src-tauri/src/updater.rs); these functions call its commands and
// keep the state in update-store.ts.

import { commands } from "../ipc/bindings";
import { isCommandError } from "../ipc/command-error";
import { type UpdateFailure, type UpdatePhase, updateOf, useUpdateStore } from "./update-store";

function failureOf(error: unknown): UpdateFailure {
  if (isCommandError(error)) {
    return error.detail === undefined
      ? { code: error.code }
      : { code: error.code, detail: error.detail };
  }
  return { code: "UNKNOWN" };
}

function isBusy(phase: UpdatePhase): boolean {
  return phase.kind === "checking" || phase.kind === "installing";
}

/** "Check for updates": opens the dialog and checks, showing the result or the failure. */
export async function checkNow(): Promise<void> {
  const { phase } = useUpdateStore.getState();
  useUpdateStore.setState({ dialogOpen: true });
  if (isBusy(phase)) {
    return;
  }
  useUpdateStore.setState({ phase: { kind: "checking" } });
  try {
    const update = await commands.checkForUpdate();
    useUpdateStore.setState({
      phase: update === null ? { kind: "upToDate" } : { kind: "available", update },
    });
  } catch (error: unknown) {
    useUpdateStore.setState({ phase: { kind: "failed", failure: failureOf(error) } });
  }
}

/** Whether an automatic check is waiting for its answer. */
let backgroundCheckRunning = false;

/**
 * The automatic check: silent unless it finds an update, which the status bar then shows. It leaves the state as it
 * is while it runs, so a known update stays in the status bar; a failure is only logged, on the Rust side. Skipped
 * while another check or an install runs, or while the dialog is open. Its answer is dropped if the user started
 * something else in the meantime.
 */
export async function checkInBackground(): Promise<void> {
  const { phase, dialogOpen } = useUpdateStore.getState();
  if (backgroundCheckRunning || isBusy(phase) || dialogOpen) {
    return;
  }
  backgroundCheckRunning = true;
  try {
    const update = await commands.checkForUpdate();
    const now = useUpdateStore.getState();
    if (now.phase === phase && !now.dialogOpen) {
      useUpdateStore.setState({
        phase: update === null ? { kind: "idle" } : { kind: "available", update },
      });
    }
  } catch {
    // Logged on the Rust side; the state stays as it was.
  } finally {
    backgroundCheckRunning = false;
  }
}

/** "Install and restart". On success Noila exits and the new version starts, so only a failure comes back. */
export async function install(): Promise<void> {
  const update = updateOf(useUpdateStore.getState().phase);
  if (update === undefined || useUpdateStore.getState().phase.kind === "installing") {
    return;
  }
  useUpdateStore.setState({ phase: { kind: "installing", update } });
  try {
    await commands.installUpdate();
  } catch (error: unknown) {
    useUpdateStore.setState({ phase: { kind: "failed", failure: failureOf(error), update } });
  }
}

/** Opens the dialog for the update that the automatic check found. */
export function openDialog(): void {
  useUpdateStore.setState({ dialogOpen: true });
}

/** Closes the dialog. An install in progress keeps it open. */
export function closeDialog(): void {
  const { phase } = useUpdateStore.getState();
  if (phase.kind === "installing") {
    return;
  }
  // A result the user has seen is cleared; an update that was found stays for the status bar.
  const update = updateOf(phase);
  useUpdateStore.setState({
    dialogOpen: false,
    phase:
      phase.kind === "checking"
        ? phase
        : update === undefined
          ? { kind: "idle" }
          : { kind: "available", update },
  });
}

/** Reads the automatic-check setting. If it cannot be read, it stays `null` and no automatic check runs. */
export async function loadUpdateSettings(): Promise<void> {
  try {
    const settings = await commands.getUpdateSettings();
    useUpdateStore.setState({ checkAutomatically: settings.checkAutomatically });
  } catch {
    // The Rust side logged it.
  }
}

/** Turns the automatic check on or off. Resolves to `null` when the setting was saved, or to the failure. */
export async function setCheckAutomatically(enabled: boolean): Promise<UpdateFailure | null> {
  try {
    await commands.setUpdateCheckAutomatically(enabled);
    useUpdateStore.setState({ checkAutomatically: enabled });
    return null;
  } catch (error: unknown) {
    return failureOf(error);
  }
}
