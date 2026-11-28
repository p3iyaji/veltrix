import vue from "@vitejs/plugin-vue";
import { defineConfig } from "vitest/config";

// Tauri expects a fixed dev port and no browser auto-open (E09-01 wires up src-tauri/).
export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: "es2022", sourcemap: true },
  test: { environment: "jsdom" },
});
