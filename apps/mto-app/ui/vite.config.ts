import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// M PLUS 1 は上の余白（ascent 1.16em）が下（descent 0.288em）より大きく、
// 高さを決めた部品の中で文字の中心がおよそ 0.077em 下にずれる。
// 上下の合計（1.448em）は変えずに配分だけ直し、文字の中心を箱の中心に合わせる。
const mplusMetrics = {
  postcssPlugin: "mplus-metrics",
  AtRule: {
    "font-face"(rule: {
      nodes?: { type: string; prop?: string; value?: string }[];
      append: (decl: { prop: string; value: string }) => void;
    }) {
      const family = rule.nodes?.find((n) => n.type === "decl" && n.prop === "font-family");
      if (!family?.value?.includes("M PLUS 1")) return;
      rule.append({ prop: "ascent-override", value: "108.3%" });
      rule.append({ prop: "descent-override", value: "36.5%" });
      rule.append({ prop: "line-gap-override", value: "0%" });
    },
  },
};

// Tauri が読み込む画面。開発中は Tauri が devUrl（5174）を開く。
export default defineConfig({
  plugins: [react()],
  css: { postcss: { plugins: [mplusMetrics] } },
  clearScreen: false,
  server: { port: 5174, strictPort: true },
  build: { target: "es2022", outDir: "dist", emptyOutDir: true },
});
