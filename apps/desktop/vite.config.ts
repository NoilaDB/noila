import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";
import packageJson from "./package.json" with { type: "json" };
import tauriConf from "./src-tauri/tauri.conf.json" with { type: "json" };

// Spike T1.6b: `vite preview` sends the app's CSP as a header, so a browser shows the same violations
// as the Tauri window would.
const csp = Object.entries(tauriConf.app.security.csp)
  .map(([directive, value]) => `${directive} ${value}`)
  .join("; ");

// The Tauri CLI starts this dev server (tauri.conf.json `build.devUrl`) and waits for the fixed port.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  define: {
    // The app version shown in the status bar.
    __APP_VERSION__: JSON.stringify(packageJson.version),
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  preview: {
    port: 4173,
    strictPort: true,
    headers: { "Content-Security-Policy": csp },
  },
  test: {
    name: "desktop",
    environment: "jsdom",
    include: ["src/**/*.test.{ts,tsx}"],
    setupFiles: ["src/test-setup.ts"],
  },
});
