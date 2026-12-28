import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

// Tauri expects a fixed dev port and serves `dist` in production.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: "safari15", assetsInlineLimit: 0 },
  test: { include: ["src/**/*.test.{ts,tsx}"] },
});
