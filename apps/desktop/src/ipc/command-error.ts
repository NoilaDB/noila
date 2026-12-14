// The commands and their types are generated from Rust into `bindings.ts` (ADR-0007). Their wrappers reject with
// whatever the webview received, so the UI checks every rejection with `isCommandError` before reading it.
import type { CommandError_Serialize } from "./bindings";

/**
 * Whether `value`, the reason of a rejected command, is a command error (MASTER.md §7.6) as the Rust side sends
 * it: {@link CommandError_Serialize}, generated from `CommandError` in `src-tauri/src/error.rs`. Only a failure of
 * the command itself is one; a refusal by Tauri, such as a missing permission, rejects with a plain string
 * (ADR-0007).
 */
export function isCommandError(value: unknown): value is CommandError_Serialize {
  if (typeof value !== "object" || value === null) {
    return false;
  }
  const { code, message, detail, serverCode } = value as Record<string, unknown>;
  return (
    typeof code === "string" &&
    typeof message === "string" &&
    (detail === undefined || typeof detail === "string") &&
    (serverCode === undefined || typeof serverCode === "string")
  );
}
