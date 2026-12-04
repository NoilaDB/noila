import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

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
});
