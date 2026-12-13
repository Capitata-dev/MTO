import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource/m-plus-1/200.css";
import "@fontsource/m-plus-1/300.css";
import "@fontsource/m-plus-1/400.css";
import "@fontsource/poiret-one/400.css";
import "../styles.css";
import { installEdgeFade } from "../edgefade";
import { Setup } from "./Setup";

installEdgeFade();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <div className="su-page">
      <Setup />
    </div>
  </StrictMode>,
);
