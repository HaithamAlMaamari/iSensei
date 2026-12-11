import { resolve } from "node:path";
import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

const host = process.env.TAURI_DEV_HOST;
const root = import.meta.dirname;

// https://vite.dev/config/
export default defineConfig({
  plugins: [react()],

  // One HTML page per Tauri window. Add a page here when you add a window.
  build: {
    rollupOptions: {
      input: {
        main: resolve(root, "index.html"),
        overlay: resolve(root, "overlay.html"),
        question: resolve(root, "question.html"),
      },
    },
  },

  // Vite options for `tauri dev` and `tauri build`.
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**", "**/sidecar/**"] },
  },

  test: {
    include: ["src/**/*.test.{ts,tsx}"],
  },
});
