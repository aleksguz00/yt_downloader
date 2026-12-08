import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

// Tauri задаёт эти переменные при запуске `tauri dev` / `tauri build`.
const devHost = process.env.TAURI_DEV_HOST;
const isWindows = process.env.TAURI_ENV_PLATFORM === "windows";

export default defineConfig({
  plugins: [react()],
  // Не очищать терминал: иначе не видно ошибок компиляции Rust.
  clearScreen: false,
  server: {
    // Порт зафиксирован: на него смотрит devUrl в tauri.conf.json.
    port: 1420,
    strictPort: true,
    host: devHost || false,
    hmr: devHost ? { protocol: "ws", host: devHost, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    // Windows — WebView2 (Chromium), Linux — WebKitGTK (движок Safari).
    target: isWindows ? "chrome110" : "safari16",
    sourcemap: !!process.env.TAURI_ENV_DEBUG,
  },
  test: {
    include: ["src/**/*.test.ts"],
  },
});
