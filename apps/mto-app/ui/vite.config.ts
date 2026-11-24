import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri が読み込む画面。開発中は Tauri が devUrl（5174）を開く。
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 5174, strictPort: true },
  build: { target: "es2022", outDir: "dist", emptyOutDir: true },
});
