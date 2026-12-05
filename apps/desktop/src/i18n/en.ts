// English UI strings. English is the source language; Uzbek (Latin) and Russian follow in v1.0 (MASTER.md §1,
// T10.3). Every visible string in the UI comes from a resource like this one, never from a literal in a
// component.
export const en = {
  sidebar: {
    title: "Connections",
    empty: {
      title: "No connections yet",
      detail: "Your database connections and their objects will be listed here.",
    },
  },
  workspace: {
    empty: {
      title: "Nothing is open",
      detail: "Tables, query editors and tools open here as tabs.",
    },
  },
  ai: {
    title: "AI assistant",
    empty: {
      detail: "The assistant will help you write and explain queries in a later version.",
    },
    show: "Show the AI panel",
    hide: "Hide the AI panel",
    close: "Close the AI panel",
  },
  status: {
    label: "Status bar",
    notConnected: "Not connected",
    version: "Noila {{version}}",
  },
  help: {
    menu: "Help",
    openLogFolder: "Open the log folder",
    openLogFolderFailed: "The log folder could not be opened.",
  },
  theme: {
    menu: "Theme",
    light: "Light",
    dark: "Dark",
    system: "System",
  },
  layout: {
    resizeSidebar: "Resize the sidebar",
    resizeAiPanel: "Resize the AI panel",
  },
} as const;

export type Resources = typeof en;
