import { defineConfig } from "vitest/config";

// `pnpm test` (and `pnpm check`) run every test project from the repository root.
export default defineConfig({
  test: {
    projects: [
      "apps/desktop",
      {
        test: {
          name: "scripts",
          environment: "node",
          include: ["scripts/**/*.test.mjs"],
        },
      },
    ],
  },
});
