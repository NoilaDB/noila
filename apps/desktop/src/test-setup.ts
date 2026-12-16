import "./i18n";
import { cleanup } from "@testing-library/react";
import { afterEach, beforeEach, vi } from "vitest";
import { INITIAL_CONNECTIONS_STATE, useConnectionsStore } from "./connections/connection-store";
import { INITIAL_HOST_KEY_STATE, useHostKeyStore } from "./connections/host-key-store";
import { INITIAL_VAULT_STATE, useVaultStore } from "./secrets/vault-store";
import { INITIAL_TREE_STATE, useTreeStore } from "./tree/tree-store";
import { INITIAL_TABS_STATE, useTabsStore } from "./workspace/tabs-store";
import { DEFAULT_UI_PREFERENCES, useUiStore } from "./state/ui-store";
import { installStubs, resetSystemDark } from "./test/stubs";
import { INITIAL_UPDATE_STATE, useUpdateStore } from "./updater/update-store";

installStubs();

// jsdom has no canvas and no layout, so the grid library's editor draws nothing: tests get a stand-in that renders the
// cells as a table (src/test/fake-data-editor.tsx). The rest of the library is the real one.
vi.mock("@glideapps/glide-data-grid", async (importOriginal) => {
  const actual = await importOriginal<Record<string, unknown>>();
  const { FakeDataEditor } = await import("./test/fake-data-editor");
  return { ...actual, DataEditor: FakeDataEditor };
});

// Every test starts from the default preferences, no update, connection, vault, host key, tree or tab state, empty
// storage and an unthemed document.
beforeEach(() => {
  resetSystemDark();
  useUiStore.setState(DEFAULT_UI_PREFERENCES);
  useUpdateStore.setState(INITIAL_UPDATE_STATE, true);
  useConnectionsStore.setState(INITIAL_CONNECTIONS_STATE, true);
  useVaultStore.setState(INITIAL_VAULT_STATE, true);
  useHostKeyStore.setState(INITIAL_HOST_KEY_STATE, true);
  useTreeStore.setState(INITIAL_TREE_STATE, true);
  useTabsStore.setState(INITIAL_TABS_STATE, true);
  localStorage.clear();
  document.documentElement.className = "";
  delete document.documentElement.dataset.theme;
});

// Vitest runs without globals, so Testing Library cannot register its own cleanup.
afterEach(() => {
  cleanup();
});
