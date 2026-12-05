import comments from "@eslint-community/eslint-plugin-eslint-comments/configs";
import js from "@eslint/js";
import { defineConfig, globalIgnores } from "eslint/config";
import reactHooks from "eslint-plugin-react-hooks";
import globals from "globals";
import tseslint from "typescript-eslint";

// Lint rules for the whole repository (MASTER.md §11.1). R4: rules are not loosened to make code pass.
export default defineConfig(
  globalIgnores([
    "**/dist/",
    "target/",
    "apps/desktop/src-tauri/gen/",
    // SPIKE T1.6d: generated bindings, serde samples with 64-bit literals, and copies of results.
    "apps/desktop/src/ipc/generated/",
    "apps/desktop/src/ipc/spike/samples.*.ts",
    "spikes/t1-6d-ipc-types/results/",
  ]),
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
  {
    files: ["**/*.mjs", "apps/desktop/vite.config.ts"],
    languageOptions: {
      globals: globals.node,
    },
  },
);
