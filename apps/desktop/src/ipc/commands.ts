// Handwritten wrappers of the Rust IPC commands. They are replaced by generated bindings once spike T1.6d
// (ADR-0007) decides how TypeScript types are generated from Rust (KI-10).
import { invoke } from "@tauri-apps/api/core";

/**
 * The error of every command (MASTER.md §7.6), the same shape as `CommandError` in
 * `src-tauri/src/error.rs`. `code` is stable; `message` is English and shown only when the UI has no
 * translation for the code.
 */
export interface CommandError {
  code: string;
  message: string;
  detail?: string;
}

/** Whether `value`, the reason of a rejected command, is a {@link CommandError}. */
export function isCommandError(value: unknown): value is CommandError {
  if (typeof value !== "object" || value === null) {
    return false;
  }
  const { code, message, detail } = value as Record<string, unknown>;
  return (
    typeof code === "string" &&
    typeof message === "string" &&
    (detail === undefined || typeof detail === "string")
  );
}

/** Opens the log folder in the file manager. Rejects with a {@link CommandError}. */
export function openLogFolder(): Promise<void> {
  return invoke<undefined>("open_log_folder");
}
