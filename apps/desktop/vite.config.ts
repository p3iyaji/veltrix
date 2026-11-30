import vue from "@vitejs/plugin-vue";
import { defineConfig } from "vitest/config";

// Tauri (src-tauri/) loads the dev server from this fixed port: `cargo run -p veltrix-desktop`.
export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: "es2022", sourcemap: true },
  test: { environment: "jsdom" },
});
