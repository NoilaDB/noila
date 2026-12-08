import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { useUpdateStore } from "../updater/update-store";
import { HelpMenu } from "./HelpMenu";

async function openMenu() {
  fireEvent.keyDown(screen.getByRole("button", { name: "Help" }), { key: "Enter" });
  await screen.findByRole("menu");
}

async function choose(name: string, role: "menuitem" | "menuitemcheckbox" = "menuitem") {
  await openMenu();
  const item = await screen.findByRole(role, { name });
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

    await choose("Open log folder");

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

    await choose("Open log folder");

    const alert = screen.getByRole("alert");
    expect(alert.textContent).toBe("The log folder could not be opened.");
    expect(alert.getAttribute("title")).toBe("access denied");

    await openMenu();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("opens the releases page through the open_external_link command", async () => {
    invoke.mockResolvedValue(undefined);
    render(<HelpMenu />);

    await openMenu();
    const item = screen.getByRole("menuitem", { name: "Release notes" });
    expect(item.getAttribute("title")).toBe("https://github.com/noiladb/noila/releases");
    await act(async () => {
      fireEvent.click(item);
      await Promise.resolve();
    });

    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith(
      "open_external_link",
      { url: "https://github.com/noiladb/noila/releases" },
      undefined,
    );
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("shows a message when the releases page cannot be opened, until the menu opens again", async () => {
    invoke.mockRejectedValue({
      code: "LINK_OPEN_FAILED",
      message: "The link could not be opened.",
      detail: "no default browser",
    });
    render(<HelpMenu />);

    await choose("Release notes");

    const alert = screen.getByRole("alert");
    expect(alert.textContent).toBe("The release notes could not be opened.");
    expect(alert.getAttribute("title")).toBe("no default browser");

    await openMenu();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("checks for updates in the update dialog", async () => {
    invoke.mockResolvedValue(null);
    render(<HelpMenu />);

    await choose("Check for updates…");

    expect(invoke).toHaveBeenCalledWith("check_for_update", undefined, undefined);
    expect(useUpdateStore.getState().dialogOpen).toBe(true);
    expect(useUpdateStore.getState().phase).toEqual({ kind: "upToDate" });
  });

  it("shows the automatic-check setting and turns it off", async () => {
    invoke.mockResolvedValue(null);
    useUpdateStore.setState({ checkAutomatically: true });
    render(<HelpMenu />);

    await openMenu();
    const item = screen.getByRole("menuitemcheckbox", { name: "Check for updates automatically" });
    expect(item.getAttribute("aria-checked")).toBe("true");
    await act(async () => {
      fireEvent.click(item);
      await Promise.resolve();
    });

    expect(invoke).toHaveBeenCalledWith(
      "set_update_check_automatically",
      { enabled: false },
      undefined,
    );
    expect(useUpdateStore.getState().checkAutomatically).toBe(false);
    expect(screen.queryByRole("menu")).toBeNull();
    fireEvent.keyDown(screen.getByRole("button", { name: "Help" }), { key: "Enter" });
    const reopened = await screen.findByRole("menuitemcheckbox", {
      name: "Check for updates automatically",
    });
    expect(reopened.getAttribute("aria-checked")).toBe("false");
  });

  it("disables the setting until it is known", async () => {
    render(<HelpMenu />);

    await openMenu();

    const item = screen.getByRole("menuitemcheckbox", { name: "Check for updates automatically" });
    expect(item.getAttribute("aria-disabled")).toBe("true");
  });

  it("shows a message when the setting cannot be saved, and keeps the old value", async () => {
    invoke.mockRejectedValue({
      code: "SETTING_FAILED",
      message: "The setting could not be saved.",
      detail: "database is locked",
    });
    useUpdateStore.setState({ checkAutomatically: true });
    render(<HelpMenu />);

    await choose("Check for updates automatically", "menuitemcheckbox");

    const alert = screen.getByRole("alert");
    expect(alert.textContent).toBe("The setting could not be saved.");
    expect(alert.getAttribute("title")).toBe("database is locked");
    expect(useUpdateStore.getState().checkAutomatically).toBe(true);
  });
});
