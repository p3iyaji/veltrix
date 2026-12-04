import tailwindcss from "@tailwindcss/vite";
import vue from "@vitejs/plugin-vue";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

// Tauri (src-tauri/) loads the dev server from this fixed port: `cargo run -p veltrix-desktop`.
export default defineConfig({
  plugins: [vue(), tailwindcss()],
  resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: "es2022", sourcemap: true },
  // tokens.css is read raw by the contrast test; Vitest blanks other CSS.
  test: { environment: "jsdom", setupFiles: ["src/test-setup.ts"], css: { include: [/tokens\.css/] } },
});
