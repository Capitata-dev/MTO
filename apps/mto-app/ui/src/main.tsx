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

applyMotion();
installEdgeFade();
installTitleFit();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
