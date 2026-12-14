// Helpers for tests that mock the IPC layer: `vi.mock("@tauri-apps/api/core", () => ({ invoke }))` with a hoisted
// `invoke = vi.fn()`, then these to answer and inspect the commands.

import type { Mock } from "vitest";

export type Handler = (args: Record<string, unknown>) => unknown;

/** Answers each command with its handler: a returned value resolves, a thrown error rejects. */
export function respond(invoke: Mock, handlers: Record<string, Handler>): void {
  invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
    const handler = handlers[command];
    if (handler === undefined) {
      throw new Error(`unexpected command ${command}`);
    }
    return await handler(args ?? {});
  });
}

/**
 * A rejection with the fields of a command error (`isCommandError` accepts it). Tauri rejects with a plain object;
 * an Error with the same fields keeps the lint rules for thrown values.
 */
export function commandError(
  code: string,
  message: string,
  extra: { detail?: string; serverCode?: string } = {},
): Error {
  return Object.assign(new Error(message), { code }, extra);
}

/** The commands called so far, in order. */
export function commandsCalled(invoke: Mock): string[] {
  return invoke.mock.calls.map(([command]) => command as string);
}

/** The arguments of each call of `command`. */
export function argsOf(invoke: Mock, command: string): Record<string, unknown>[] {
  return invoke.mock.calls
    .filter(([called]) => called === command)
    .map(([, args]) => (args ?? {}) as Record<string, unknown>);
}
