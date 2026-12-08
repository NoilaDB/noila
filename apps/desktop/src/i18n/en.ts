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
    openLogFolder: "Open log folder",
    openLogFolderFailed: "The log folder could not be opened.",
    releaseNotes: "Release notes",
    releaseNotesFailed: "The release notes could not be opened.",
  },
  update: {
    check: "Check for updates…",
    checkAutomatically: "Check for updates automatically",
    settingFailed: "The setting could not be saved.",
    indicator: "Update available",
    indicatorTitle: "Noila {{version}} is available",
    dialog: {
      title: "Software update",
      checking: "Checking for updates…",
      upToDate: "Noila {{version}} is the latest version.",
      available: "Noila {{version}} is available.",
      currentVersion: "You have version {{version}}.",
      released: "Released on {{date}}.",
      notes: "Release notes",
      noNotes: "This release has no notes.",
      restartNotice: "Noila closes and restarts to finish the update.",
      installing: "Downloading and installing the update…",
      install: "Install and restart",
      later: "Later",
      close: "Close",
      retry: "Try again",
      linkFailed: "The link could not be opened.",
    },
    errors: {
      checkFailed:
        "Noila could not check for updates. Check your internet connection and try again.",
      downloadFailed: "The update could not be downloaded. Try again later.",
      signatureInvalid:
        "The update was not installed: its signature is not valid. The download may be damaged or not from Noila.",
      installFailed: "The update could not be installed.",
      nonePending: "There is no update to install. Check for updates first.",
      unknown: "Something went wrong with the update.",
    },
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
