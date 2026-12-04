import { AppShell } from "./shell/AppShell";
import { useThemeSync } from "./theme/theme";

export function App() {
  useThemeSync();
  return <AppShell />;
}
