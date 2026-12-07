import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { StatusBar } from "../shell/StatusBar";
import { checkInBackground } from "./update-actions";
import { CHECK_INTERVAL_MS, FIRST_CHECK_DELAY_MS } from "./use-automatic-update-checks";
import { useUpdateStore } from "./update-store";

const UPDATE = {
  version: "0.1.1",
  currentVersion: "0.1.0",
  date: "2026-12-07T10:00:00Z",
  notes: "- Fixes.",
};

interface Answers {
  settings: () => unknown;
  check: () => unknown;
}

function respond({ settings, check }: Answers) {
  invoke.mockImplementation(async (command: string) => {
    switch (command) {
      case "get_update_settings":
        return await settings();
      case "check_for_update":
        return await check();
      default:
        throw new Error(`unexpected command ${command}`);
    }
  });
}

/** A rejection with the fields of a command error (`isCommandError` accepts it). */
function commandError(code: string, message: string): Error {
  return Object.assign(new Error(message), { code });
}

function checks(): number {
  return invoke.mock.calls.filter(([command]) => command === "check_for_update").length;
}

async function advance(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

/** Renders the status bar, which runs the automatic check, and lets the setting load. */
async function start() {
  render(<StatusBar />);
  await advance(0);
}

describe("automatic update checks", () => {
  beforeEach(() => {
    invoke.mockReset();
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("checks shortly after start-up, then once a day, and shows the update in the status bar", async () => {
    respond({ settings: () => ({ checkAutomatically: true }), check: () => UPDATE });
    await start();

    expect(checks()).toBe(0);
    await advance(FIRST_CHECK_DELAY_MS - 1);
    expect(checks()).toBe(0);
    await advance(1);
    expect(checks()).toBe(1);

    const indicator = screen.getByRole("button", { name: "Update available" });
    expect(indicator.getAttribute("title")).toBe("Noila 0.1.1 is available");
    // A background check never opens the dialog by itself.
    expect(useUpdateStore.getState().dialogOpen).toBe(false);

    await advance(CHECK_INTERVAL_MS - FIRST_CHECK_DELAY_MS - 1);
    expect(checks()).toBe(1);
    await advance(FIRST_CHECK_DELAY_MS + 1);
    expect(checks()).toBe(2);

    fireEvent.click(indicator);
    expect(useUpdateStore.getState().dialogOpen).toBe(true);
    expect(screen.getByText("Noila 0.1.1 is available.")).toBeTruthy();
    // No check runs while the dialog shows the update.
    await advance(CHECK_INTERVAL_MS);
    expect(checks()).toBe(2);
  });

  it("does not check when the user turned the setting off", async () => {
    respond({ settings: () => ({ checkAutomatically: false }), check: () => UPDATE });
    await start();

    await advance(2 * CHECK_INTERVAL_MS);

    expect(checks()).toBe(0);
    expect(screen.queryByRole("button", { name: "Update available" })).toBeNull();
  });

  it("does not check when the setting cannot be read", async () => {
    respond({
      settings: () => {
        throw commandError("SETTING_FAILED", "The setting could not be read.");
      },
      check: () => UPDATE,
    });
    await start();

    await advance(2 * CHECK_INTERVAL_MS);

    expect(checks()).toBe(0);
    expect(useUpdateStore.getState().checkAutomatically).toBeNull();
  });

  it("stops checking when the setting is turned off, and starts again when it is turned on", async () => {
    respond({ settings: () => ({ checkAutomatically: true }), check: () => null });
    await start();

    act(() => {
      useUpdateStore.setState({ checkAutomatically: false });
    });
    await advance(2 * CHECK_INTERVAL_MS);
    expect(checks()).toBe(0);

    act(() => {
      useUpdateStore.setState({ checkAutomatically: true });
    });
    await advance(FIRST_CHECK_DELAY_MS);
    expect(checks()).toBe(1);
  });

  it("stays silent when there is no update or the check fails", async () => {
    let fail = false;
    respond({
      settings: () => ({ checkAutomatically: true }),
      check: () => {
        if (fail) {
          throw commandError("UPDATE_CHECK_FAILED", "Noila could not check for updates.");
        }
        return null;
      },
    });
    await start();

    await advance(FIRST_CHECK_DELAY_MS);
    expect(checks()).toBe(1);
    expect(useUpdateStore.getState().phase).toEqual({ kind: "idle" });

    fail = true;
    await advance(CHECK_INTERVAL_MS);
    expect(checks()).toBe(2);
    expect(useUpdateStore.getState().phase).toEqual({ kind: "idle" });
    expect(useUpdateStore.getState().dialogOpen).toBe(false);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByRole("button", { name: "Update available" })).toBeNull();
  });

  it("clears its timers when the status bar unmounts", async () => {
    respond({ settings: () => ({ checkAutomatically: true }), check: () => null });
    render(<StatusBar />).unmount();
    await advance(2 * CHECK_INTERVAL_MS);
    expect(checks()).toBe(0);
  });

  it("drops its answer when the user opened the dialog while it ran", async () => {
    let answer: ((update: typeof UPDATE) => void) | undefined;
    invoke.mockImplementation(
      () =>
        new Promise((resolve) => {
          answer = resolve;
        }),
    );

    const running = checkInBackground();
    // A second automatic check does not start while the first one runs.
    void checkInBackground();
    expect(checks()).toBe(1);
    useUpdateStore.setState({ dialogOpen: true });
    answer?.(UPDATE);
    await running;

    expect(useUpdateStore.getState().phase).toEqual({ kind: "idle" });
  });
});
