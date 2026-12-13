import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource/m-plus-1/200.css";
import "@fontsource/m-plus-1/300.css";
import "@fontsource/m-plus-1/400.css";
import "@fontsource/poiret-one/400.css";
import "./styles.css";
import { App } from "./App";
import { applyMotion } from "./prefs";
import { installEdgeFade } from "./edgefade";
import { installTitleFit } from "./titlefit";
import { api } from "./api";
import { isJa } from "./text";

// アプリの中から出るエラーの文も、画面と同じ言語にする。
void api.setLanguage(!isJa).catch(console.error);

applyMotion();
installEdgeFade();
installTitleFit();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
