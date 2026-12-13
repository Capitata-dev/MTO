import { defineConfig, mergeConfig } from "vite";
import base from "./vite.config";

// セットアップ（apps/mto-setup）に入れる画面。setup.html だけを dist-setup に作る。
export default mergeConfig(
  base,
  defineConfig({
    build: { outDir: "dist-setup", rollupOptions: { input: "setup.html" } },
  }),
);
