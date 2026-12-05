import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { HelpMenu } from "./HelpMenu";

async function chooseOpenLogFolder() {
  fireEvent.keyDown(screen.getByRole("button", { name: "Help" }), { key: "Enter" });
  const item = await screen.findByRole("menuitem", { name: "Open log folder" });
  await act(async () => {
    fireEvent.click(item);
    await Promise.resolve();
  });
}

describe("HelpMenu", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("opens the log folder through the open_log_folder command", async () => {
    invoke.mockResolvedValue(undefined);
    render(<HelpMenu />);

    await chooseOpenLogFolder();

    expect(invoke).toHaveBeenCalledTimes(1);
    // The generated wrapper (ipc/bindings.ts): no arguments and no invoke options.
    expect(invoke).toHaveBeenCalledWith("open_log_folder", undefined, undefined);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("shows a message when the folder cannot be opened, until the menu opens again", async () => {
    invoke.mockRejectedValue({
      code: "LOG_FOLDER_OPEN_FAILED",
      message: "The log folder could not be opened.",
      detail: "access denied",
    });
    render(<HelpMenu />);

    await chooseOpenLogFolder();

    const alert = screen.getByRole("alert");
    expect(alert.textContent).toBe("The log folder could not be opened.");
    expect(alert.getAttribute("title")).toBe("access denied");

    fireEvent.keyDown(screen.getByRole("button", { name: "Help" }), { key: "Enter" });
    await screen.findByRole("menuitem", { name: "Open log folder" });
    expect(screen.queryByRole("alert")).toBeNull();
  });
});
