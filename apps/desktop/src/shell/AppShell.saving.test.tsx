// Saving panel widths. jsdom has no layout, so a real drag or arrow key cannot resize the panels here; the
// panel group is replaced by a stand-in that hands its `onLayoutChanged` callback to the test. Dragging in
// the real app is on the human visual check list (docs/PROGRESS.md, T1.3).

import { act, render } from "@testing-library/react";
import type { ReactNode } from "react";
import type { GroupProps } from "react-resizable-panels";
import { describe, expect, it, vi } from "vitest";
import { UI_STORAGE_KEY, useUiStore } from "../state/ui-store";
import { AppShell } from "./AppShell";

const groups = vi.hoisted(() => ({ latest: undefined as GroupProps | undefined }));

vi.mock("../components/ui/resizable", () => ({
  ResizablePanelGroup: (props: GroupProps) => {
    groups.latest = props;
    return <div>{props.children}</div>;
  },
  ResizablePanel: ({ children }: { children?: ReactNode }) => <div>{children}</div>,
  ResizableHandle: () => <div />,
}));

function changeLayout(...args: Parameters<NonNullable<GroupProps["onLayoutChanged"]>>): void {
  const onLayoutChanged = groups.latest?.onLayoutChanged;
  if (onLayoutChanged === undefined) {
    throw new Error("the panel group has no onLayoutChanged callback");
  }
  act(() => {
    onLayoutChanged(...args);
  });
}

describe("saving panel widths", () => {
  it("stores the layout the user asked for, before the window size constrained it", () => {
    render(<AppShell />);

    changeLayout(
      { "noila-sidebar": 30, "noila-workspace": 40, "noila-ai": 30 },
      {
        isUserInteraction: true,
        requestedLayout: { "noila-sidebar": 28, "noila-workspace": 42, "noila-ai": 30 },
      },
    );

    expect(useUiStore.getState().layouts["with-ai"]).toEqual({
      "noila-sidebar": 28,
      "noila-workspace": 42,
      "noila-ai": 30,
    });
    expect(localStorage.getItem(UI_STORAGE_KEY)).toContain('"noila-sidebar":28');
  });

  it("stores the applied layout when there is no requested layout", () => {
    render(<AppShell />);
    changeLayout(
      { "noila-sidebar": 25, "noila-workspace": 50, "noila-ai": 25 },
      {
        isUserInteraction: true,
      },
    );
    expect(useUiStore.getState().layouts["with-ai"]).toEqual({
      "noila-sidebar": 25,
      "noila-workspace": 50,
      "noila-ai": 25,
    });
  });

  it("stores the layout without the AI panel under its own key", () => {
    useUiStore.getState().setAiPanelOpen(false);
    render(<AppShell />);
    changeLayout({ "noila-sidebar": 40, "noila-workspace": 60 }, { isUserInteraction: true });
    const { layouts } = useUiStore.getState();
    expect(layouts["without-ai"]).toEqual({ "noila-sidebar": 40, "noila-workspace": 60 });
    expect(layouts["with-ai"]).toBeUndefined();
  });
});
