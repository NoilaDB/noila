// Sample connections for the component tests. No real hosts or secrets.
import type { ConnectionGroup, SavedConnection } from "./connection-store";

export const STAGING: ConnectionGroup = { id: "a".repeat(32), name: "Staging" };
export const ANALYTICS: ConnectionGroup = { id: "b".repeat(32), name: "Analytics" };

export function savedConnection(
  id: string,
  name: string,
  overrides: Partial<SavedConnection["settings"]> = {},
  flags: Partial<
    Pick<
      SavedConnection,
      "hasPassword" | "hasClientKey" | "hasSshPassword" | "hasSshKey" | "hasSshPassphrase"
    >
  > = {},
): SavedConnection {
  return {
    id: id.padEnd(32, "0"),
    settings: {
      name,
      groupId: null,
      color: null,
      production: false,
      host: "db.example.test",
      port: 3306,
      user: "app",
      database: null,
      tlsMode: "preferred",
      tlsCaFile: null,
      tlsClientCertFile: null,
      ssh: null,
      ...overrides,
    },
    hasPassword: flags.hasPassword ?? false,
    hasClientKey: flags.hasClientKey ?? false,
    hasSshPassword: flags.hasSshPassword ?? false,
    hasSshKey: flags.hasSshKey ?? false,
    hasSshPassphrase: flags.hasSshPassphrase ?? false,
  };
}

export const ORDERS = savedConnection("1", "Orders", {
  groupId: STAGING.id,
  color: "red",
  production: true,
});
export const REPORTS = savedConnection("2", "Reports", { groupId: STAGING.id, color: "teal" });
export const LOCAL = savedConnection("3", "Local");
