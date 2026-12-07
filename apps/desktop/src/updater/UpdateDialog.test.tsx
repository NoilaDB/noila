import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { checkNow } from "./update-actions";
import { UpdateDialog } from "./UpdateDialog";
import { type UpdateInfo, useUpdateStore } from "./update-store";

const UPDATE: UpdateInfo = {
  version: "0.1.1",
  currentVersion: "0.1.0",
  date: "2026-12-07T10:00:00Z",
  notes:
    "### Fixed\n- The update dialog.\n\nSee [the release](https://github.com/noiladb/noila/releases/tag/v0.1.1).",
};

type Handler = (args: unknown) => unknown;

/** Answers each command with its handler: a returned value resolves, a thrown error rejects. */
function respond(handlers: Record<string, Handler>) {
  invoke.mockImplementation(async (command: string, args: unknown) => {
    const handler = handlers[command];
    if (handler === undefined) {
      throw new Error(`unexpected command ${command}`);
    }
    return await handler(args);
  });
}

/**
 * A rejection with the fields of a command error (`isCommandError` accepts it). Tauri rejects with a plain object;
 * an Error with the same fields keeps the lint rules for thrown values.
 */
function commandError(code: string, message: string, detail?: string): Error {
  return Object.assign(new Error(message), detail === undefined ? { code } : { code, detail });
}

function dialog(): HTMLDialogElement {
  const element = document.querySelector("dialog");
  if (element === null) {
    throw new Error("no dialog");
  }
  return element;
}

async function check() {
  await act(async () => {
    await checkNow();
  });
}

function commandsCalled(): string[] {
  return invoke.mock.calls.map(([command]) => command as string);
}

describe("UpdateDialog", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("is closed until a check starts", () => {
    render(<UpdateDialog />);
    expect(dialog().open).toBe(false);
    expect(invoke).not.toHaveBeenCalled();
  });

  it("shows that the app is up to date, and closes", async () => {
    respond({ check_for_update: () => null });
    render(<UpdateDialog />);

    await check();

    expect(dialog().open).toBe(true);
    expect(screen.getByRole("dialog", { name: "Software update" })).toBeTruthy();
    expect(screen.getByRole("status").textContent).toBe(
      `Noila ${__APP_VERSION__} is the latest version.`,
    );
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(dialog().open).toBe(false);
    expect(useUpdateStore.getState().phase).toEqual({ kind: "idle" });
  });

  it("shows the version, the date and the release notes, and installs only after the click", async () => {
    let finishInstall: (() => void) | undefined;
    respond({
      check_for_update: () => UPDATE,
      install_update: () =>
        new Promise<null>((resolve) => {
          finishInstall = () => {
            resolve(null);
          };
        }),
    });
    render(<UpdateDialog />);

    await check();

    expect(screen.getByText("Noila 0.1.1 is available.")).toBeTruthy();
    expect(screen.getByText(/You have version 0\.1\.0\./).textContent).toContain(
      "Released on December 7, 2026.",
    );
    const notes = screen.getByRole("region", { name: "Release notes" });
    expect(notes.querySelector("h5")?.textContent).toBe("Fixed");
    expect(notes.querySelector("li")?.textContent).toBe("The update dialog.");
    expect(screen.getByText("Noila closes and restarts to finish the update.")).toBeTruthy();
    expect(commandsCalled()).toEqual(["check_for_update"]);

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Install and restart" }));
      await Promise.resolve();
    });

    expect(commandsCalled()).toEqual(["check_for_update", "install_update"]);
    expect(screen.getByRole("status").textContent).toBe("Downloading and installing the update…");
    expect(
      screen.getByRole<HTMLButtonElement>("button", { name: "Install and restart" }).disabled,
    ).toBe(true);
    expect(screen.queryByRole("button", { name: "Later" })).toBeNull();
    // Escape does not close the dialog during the install.
    fireEvent(dialog(), new Event("cancel", { cancelable: true }));
    expect(dialog().open).toBe(true);

    await act(async () => {
      finishInstall?.();
      await Promise.resolve();
    });
  });

  it("says that the release has no notes", async () => {
    respond({ check_for_update: () => ({ ...UPDATE, notes: null, date: null }) });
    render(<UpdateDialog />);

    await check();

    expect(screen.getByText("This release has no notes.")).toBeTruthy();
    expect(screen.getByText("You have version 0.1.0.")).toBeTruthy();
  });

  it("keeps the update for later and closes on Escape", async () => {
    respond({ check_for_update: () => UPDATE });
    render(<UpdateDialog />);
    await check();

    fireEvent(dialog(), new Event("cancel", { cancelable: true }));

    expect(dialog().open).toBe(false);
    expect(useUpdateStore.getState().phase).toEqual({ kind: "available", update: UPDATE });
  });

  it("reports a failed signature check and lets the user try again", async () => {
    respond({
      check_for_update: () => UPDATE,
      install_update: () => {
        throw commandError(
          "UPDATE_SIGNATURE_INVALID",
          "The update was not installed: its signature is not valid.",
          "the signature does not match",
        );
      },
    });
    render(<UpdateDialog />);
    await check();

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Install and restart" }));
      await Promise.resolve();
    });

    const alert = screen.getByRole("alert");
    expect(alert.textContent).toContain(
      "The update was not installed: its signature is not valid. The download may be damaged or not from Noila.",
    );
    expect(alert.textContent).toContain("the signature does not match");
    expect(screen.getByText("Noila 0.1.1 is available.")).toBeTruthy();

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Try again" }));
      await Promise.resolve();
    });
    expect(commandsCalled()).toEqual(["check_for_update", "install_update", "install_update"]);
  });

  it("reports a failed check and checks again on request", async () => {
    respond({
      check_for_update: () => {
        throw commandError("UPDATE_CHECK_FAILED", "Noila could not check for updates.");
      },
    });
    render(<UpdateDialog />);
    await check();

    expect(screen.getByRole("alert").textContent).toBe(
      "Noila could not check for updates. Check your internet connection and try again.",
    );

    respond({ check_for_update: () => null });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Try again" }));
      await Promise.resolve();
    });
    expect(screen.getByRole("status").textContent).toBe(
      `Noila ${__APP_VERSION__} is the latest version.`,
    );
  });

  it("shows a general message for a rejection that is not a command error", async () => {
    respond({
      check_for_update: () => {
        // Tauri's refusal of a command without permission is not a command error.
        throw new Error("command check_for_update not allowed");
      },
    });
    render(<UpdateDialog />);
    await check();

    expect(screen.getByRole("alert").textContent).toBe("Something went wrong with the update.");
  });

  it("opens links from the release notes in the system browser", async () => {
    respond({ check_for_update: () => UPDATE, open_external_link: () => null });
    render(<UpdateDialog />);
    await check();

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "the release" }));
      await Promise.resolve();
    });

    expect(invoke).toHaveBeenLastCalledWith(
      "open_external_link",
      { url: "https://github.com/noiladb/noila/releases/tag/v0.1.1" },
      undefined,
    );
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("says when a link could not be opened", async () => {
    respond({
      check_for_update: () => UPDATE,
      open_external_link: () => {
        throw commandError("LINK_OPEN_FAILED", "The link could not be opened.");
      },
    });
    render(<UpdateDialog />);
    await check();

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "the release" }));
      await Promise.resolve();
    });

    expect(screen.getByRole("alert").textContent).toBe("The link could not be opened.");
  });
});
