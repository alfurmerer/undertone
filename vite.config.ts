import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: { alias: { "@": new URL("./src", import.meta.url).pathname.replace(/^\/(\w:)/, "$1") } },
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**"] } },
  build: {
    // Windows and Android keep their web views up to date; iPhones follow iOS.
    target: process.env.TAURI_ENV_PLATFORM === "ios" ? "safari16.4" : "chrome111",
    // Vite would otherwise turn fonts into data addresses, which load eagerly.
    assetsInlineLimit: 0,
    rollupOptions: { input: { main: "index.html", mini: "mini.html" } },
  },
  test: { environment: "node", include: ["src/**/*.test.ts"] },
});
