import "./i18n";
import { cleanup } from "@testing-library/react";
import { afterEach, beforeEach } from "vitest";
import { DEFAULT_UI_PREFERENCES, useUiStore } from "./state/ui-store";
import { installStubs, resetSystemDark } from "./test/stubs";
import { INITIAL_UPDATE_STATE, useUpdateStore } from "./updater/update-store";

installStubs();

// Every test starts from the default preferences, no update state, empty storage and an unthemed document.
beforeEach(() => {
  resetSystemDark();
  useUiStore.setState(DEFAULT_UI_PREFERENCES);
  useUpdateStore.setState(INITIAL_UPDATE_STATE, true);
  localStorage.clear();
  document.documentElement.className = "";
  delete document.documentElement.dataset.theme;
});

// Vitest runs without globals, so Testing Library cannot register its own cleanup.
afterEach(() => {
  cleanup();
});
