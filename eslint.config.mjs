import comments from "@eslint-community/eslint-plugin-eslint-comments/configs";
import js from "@eslint/js";
import { defineConfig, globalIgnores } from "eslint/config";
import reactHooks from "eslint-plugin-react-hooks";
import globals from "globals";
import tseslint from "typescript-eslint";

// Lint rules for the whole repository (MASTER.md §11.1). R4: rules are not loosened to make code pass.
export default defineConfig(
  globalIgnores(["**/dist/", "target/", "apps/desktop/src-tauri/gen/"]),
  {
    linterOptions: {
      reportUnusedDisableDirectives: "error",
    },
  },
  js.configs.recommended,
  // Every eslint-disable comment must say why (MASTER.md §11.1: no `any` without an explaining comment).
  comments.recommended,
  {
    rules: {
      "@eslint-community/eslint-comments/require-description": "error",
    },
  },
  {
    files: ["**/*.{ts,tsx}"],
    extends: [tseslint.configs.strictTypeChecked],
    languageOptions: {
      parserOptions: {
        project: ["./apps/desktop/tsconfig.json", "./apps/desktop/tsconfig.node.json"],
        tsconfigRootDir: import.meta.dirname,
      },
    },
  },
  {
    files: ["apps/desktop/src/**/*.{ts,tsx}"],
    extends: [reactHooks.configs.flat["recommended-latest"]],
    languageOptions: {
      globals: globals.browser,
    },
  },
  // Only the grid's wrapper may import the grid library, so that it can be replaced (ADR-0005, ADR-0030).
  {
    files: ["apps/desktop/src/**/*.{ts,tsx}"],
    ignores: [
      "apps/desktop/src/results/DataGrid.tsx",
      "apps/desktop/src/test/fake-data-editor.tsx",
    ],
    rules: {
      "no-restricted-imports": [
        "error",
        {
          patterns: [
            {
              group: ["@glideapps/glide-data-grid", "@glideapps/glide-data-grid/*"],
              message: "Use the DataGrid component in src/results/DataGrid.tsx (ADR-0005).",
            },
          ],
        },
      ],
    },
  },
  {
    files: ["**/*.mjs", "apps/desktop/vite.config.ts"],
    languageOptions: {
      globals: globals.node,
    },
  },
);
