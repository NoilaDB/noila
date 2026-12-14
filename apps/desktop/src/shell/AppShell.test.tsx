import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

// The sidebar loads the saved connections: none here. Other commands fail, as without Tauri.
const { invoke } = vi.hoisted(() => ({
  invoke: vi.fn((command: string) =>
    command === "list_connections"
      ? Promise.resolve({ groups: [], connections: [] })
      : Promise.reject(new Error(`no ${command} in this test`)),
  ),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { UI_STORAGE_KEY, UI_STORAGE_VERSION, useUiStore } from "../state/ui-store";
import { AppShell, PANEL_IDS } from "./AppShell";

function seedStorage(state: unknown): void {
  localStorage.setItem(UI_STORAGE_KEY, JSON.stringify({ state, version: UI_STORAGE_VERSION }));
}

function storedState(): Record<string, unknown> {
  const raw = localStorage.getItem(UI_STORAGE_KEY);
  if (raw === null) {
    throw new Error("nothing stored");
  }
  return (JSON.parse(raw) as { state: Record<string, unknown> }).state;
}

/** Each panel's share of the group in percent, from the flex-grow values the library sets. */
function panelShares(ids: string[]): number[] {
  const grows = ids.map((id) => {
    const panel = document.getElementById(id);
    if (panel === null) {
      throw new Error(`panel ${id} is missing`);
    }
    return Number.parseFloat(panel.style.flexGrow);
  });
  const total = grows.reduce((sum, grow) => sum + grow, 0);
  return grows.map((grow) => (grow / total) * 100);
}

function expectShares(ids: string[], expected: number[]): void {
  const shares = panelShares(ids);
  expect(shares).toHaveLength(expected.length);
  shares.forEach((share, index) => {
    expect(share).toBeCloseTo(expected[index] ?? Number.NaN, 1);
  });
}

const WITH_AI = [PANEL_IDS.sidebar, PANEL_IDS.workspace, PANEL_IDS.ai];
const WITHOUT_AI = [PANEL_IDS.sidebar, PANEL_IDS.workspace];

const aiPanel = () => screen.queryByRole("complementary", { name: "AI assistant" });

describe("app shell layout", () => {
  it("shows the sidebar, workspace, AI panel and status bar with their empty states", async () => {
    render(<AppShell />);

    expect(screen.getByRole("navigation", { name: "Connections" })).toBeTruthy();
    expect(await screen.findByText("No connections yet")).toBeTruthy();
    expect(screen.getByRole("main")).toBeTruthy();
    expect(screen.getByText("Nothing is open")).toBeTruthy();
    expect(aiPanel()).toBeTruthy();
    const statusBar = screen.getByRole("contentinfo", { name: "Status bar" });
    expect(statusBar.textContent).toContain("Not connected");
    expect(statusBar.textContent).toContain(`Noila ${__APP_VERSION__}`);
  });

  it("has a labeled resize handle between the panels", () => {
    render(<AppShell />);
    expect(screen.getByRole("separator", { name: "Resize the sidebar" })).toBeTruthy();
    expect(screen.getByRole("separator", { name: "Resize the AI panel" })).toBeTruthy();
  });

  it("hides and shows the AI panel from the status bar and stores the choice", () => {
    render(<AppShell />);

    const hide = screen.getByRole("button", { name: "Hide the AI panel" });
    expect(hide.getAttribute("aria-expanded")).toBe("true");
    fireEvent.click(hide);

    expect(aiPanel()).toBeNull();
    expect(screen.queryByRole("separator", { name: "Resize the AI panel" })).toBeNull();
    expect(storedState().aiPanelOpen).toBe(false);

    const show = screen.getByRole("button", { name: "Show the AI panel" });
    expect(show.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(show);

    expect(aiPanel()).toBeTruthy();
    expect(storedState().aiPanelOpen).toBe(true);
  });

  it("closes the AI panel from its own close button", () => {
    render(<AppShell />);
    fireEvent.click(screen.getByRole("button", { name: "Close the AI panel" }));
    expect(aiPanel()).toBeNull();
    expect(storedState().aiPanelOpen).toBe(false);
  });

  it("restores a closed AI panel on start", async () => {
    seedStorage({ aiPanelOpen: false });
    await useUiStore.persist.rehydrate();

    render(<AppShell />);

    expect(aiPanel()).toBeNull();
    expect(screen.getByRole("button", { name: "Show the AI panel" })).toBeTruthy();
  });

  it("restores the stored panel widths on start", async () => {
    seedStorage({
      aiPanelOpen: true,
      layouts: {
        "with-ai": { [PANEL_IDS.sidebar]: 30, [PANEL_IDS.workspace]: 45, [PANEL_IDS.ai]: 25 },
      },
    });
    await useUiStore.persist.rehydrate();

    render(<AppShell />);

    expectShares(WITH_AI, [30, 45, 25]);
  });

  it("keeps separate widths for the layouts with and without the AI panel", async () => {
    seedStorage({
      aiPanelOpen: false,
      layouts: {
        "with-ai": { [PANEL_IDS.sidebar]: 20, [PANEL_IDS.workspace]: 50, [PANEL_IDS.ai]: 30 },
        "without-ai": { [PANEL_IDS.sidebar]: 35, [PANEL_IDS.workspace]: 65 },
      },
    });
    await useUiStore.persist.rehydrate();

    render(<AppShell />);
    expectShares(WITHOUT_AI, [35, 65]);
    expect(document.getElementById(PANEL_IDS.ai)).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Show the AI panel" }));
    expectShares(WITH_AI, [20, 50, 30]);
  });
});
