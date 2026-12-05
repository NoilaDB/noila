import { AppShell } from "./shell/AppShell";
import { IpcSpike } from "./spike/IpcSpike";
import { useThemeSync } from "./theme/theme";

export function App() {
  useThemeSync();
  return (
    <>
      <AppShell />
      {/* SPIKE T1.6d: only inside the Tauri webview, not in the jsdom tests. */}
      {"__TAURI_INTERNALS__" in window && <IpcSpike />}
    </>
  );
}
