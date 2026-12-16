// The workspace's tabs (MASTER.md §4.1, T2.8, ADR-0025). A tab shows one object of a connection: the rows of a table
// or view (T3.2, ADR-0030), its structure, or the DDL of any object. Opening the same view of the same object again
// selects its tab. Tabs are not kept across runs yet (KI-34). A data tab with edits that are not applied asks before
// it closes (MASTER.md §7.2, T3.4). This module loads no IPC code, so that the test setup
// can reset it.

import { create } from "zustand";
import type { ObjectKindName } from "../ipc/bindings";

export type TabView = "data" | "structure" | "ddl";

/** The object that a tab shows. */
export interface TabTarget {
  connectionId: string;
  database: string;
  kind: ObjectKindName;
  name: string;
}

export interface Tab {
  /** Stable for the view and the object, so that opening it again finds the tab. */
  id: string;
  view: TabView;
  target: TabTarget;
}

export interface TabsState {
  tabs: Tab[];
  activeId: string | null;
  /** The rows with edits that are not applied, by tab, for the tabs that have any. */
  unapplied: Readonly<Record<string, number>>;
  /** The tab whose close waits for the user's answer, because it has edits that are not applied. */
  closing: string | null;
}

export const INITIAL_TABS_STATE: TabsState = {
  tabs: [],
  activeId: null,
  unapplied: {},
  closing: null,
};

export const useTabsStore = create<TabsState>()(() => INITIAL_TABS_STATE);

export function tabId(view: TabView, target: TabTarget): string {
  return JSON.stringify([view, target.connectionId, target.database, target.kind, target.name]);
}

/** Opens a tab for `view` of `target`, or selects the one that is open. */
export function openTab(view: TabView, target: TabTarget): void {
  const id = tabId(view, target);
  useTabsStore.setState(({ tabs }) => ({
    tabs: tabs.some((tab) => tab.id === id) ? tabs : [...tabs, { id, view, target }],
    activeId: id,
  }));
}

export function selectTab(id: string): void {
  useTabsStore.setState({ activeId: id });
}

/** Closes a tab. If it was the selected one, the tab after it is selected, or the one before it. */
export function closeTab(id: string): void {
  useTabsStore.setState(({ tabs, activeId, unapplied, closing }) => {
    const index = tabs.findIndex((tab) => tab.id === id);
    if (index === -1) {
      return {};
    }
    const rest = tabs.filter((tab) => tab.id !== id);
    const kept = { unapplied: without(unapplied, id), closing: closing === id ? null : closing };
    if (activeId !== id) {
      return { tabs: rest, ...kept };
    }
    const next = rest[index] ?? rest[index - 1] ?? null;
    return { tabs: rest, activeId: next === null ? null : next.id, ...kept };
  });
}

function without(record: Readonly<Record<string, number>>, id: string): Record<string, number> {
  return Object.fromEntries(Object.entries(record).filter(([key]) => key !== id));
}

/** Closes a tab as the user asked: a tab with edits that are not applied first asks (§7.2). */
export function requestCloseTab(id: string): void {
  if ((useTabsStore.getState().unapplied[id] ?? 0) > 0) {
    useTabsStore.setState({ closing: id });
  } else {
    closeTab(id);
  }
}

/** Keeps the tab open: the user did not want its edits discarded. */
export function cancelCloseTab(): void {
  useTabsStore.setState({ closing: null });
}

/** Records how many rows of tab `id` have edits that are not applied. */
export function setUnapplied(id: string, rows: number): void {
  useTabsStore.setState(({ unapplied }) => {
    if ((unapplied[id] ?? 0) === rows) {
      return {};
    }
    const others = without(unapplied, id);
    return { unapplied: rows > 0 ? { ...others, [id]: rows } : others };
  });
}

/** Closes every tab of a connection, as when it is deleted. */
export function closeTabsOf(connectionId: string): void {
  for (const tab of useTabsStore.getState().tabs) {
    if (tab.target.connectionId === connectionId) {
      closeTab(tab.id);
    }
  }
}
