import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// The dev port is fixed because `tauri.conf.json` points `devUrl` at it.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1427, strictPort: true, host: "127.0.0.1" },
  preview: { host: "127.0.0.1" },
  build: { target: "es2022", outDir: "dist", emptyOutDir: true },
});
