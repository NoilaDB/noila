import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

// The Tauri CLI starts this dev server (tauri.conf.json `build.devUrl`) and waits for the fixed port.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  test: {
    name: "desktop",
    environment: "jsdom",
    include: ["src/**/*.test.{ts,tsx}"],
    setupFiles: ["src/test-setup.ts"],
  },
});
