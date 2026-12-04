import "./index.css";
import "./i18n";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { installNativeFeel } from "./native-feel";
import { useUiStore } from "./state/ui-store";
import { applyTheme, resolveTheme, systemPrefersDark } from "./theme/theme";

const container = document.getElementById("root");
if (container === null) {
  throw new Error("The #root element is missing from index.html.");
}

installNativeFeel(window, { allowInspectMenu: import.meta.env.DEV });

// The stored preferences are already loaded (localStorage is synchronous), so the theme is applied before
// the first render and the window does not flash the wrong colors.
applyTheme(resolveTheme(useUiStore.getState().theme, systemPrefersDark()));

createRoot(container).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
