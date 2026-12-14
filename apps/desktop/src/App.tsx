import { HostKeyDialog } from "./connections/HostKeyDialog";
import { VaultDialog } from "./secrets/VaultDialog";
import { AppShell } from "./shell/AppShell";
import { useThemeSync } from "./theme/theme";

export function App() {
  useThemeSync();
  return (
    <>
      <AppShell />
      <VaultDialog />
      <HostKeyDialog />
    </>
  );
}
