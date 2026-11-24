import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource/m-plus-1/300.css";
import "@fontsource/m-plus-1/400.css";
import "@fontsource/m-plus-1/500.css";
import "@fontsource/m-plus-1-code/200.css";
import "@fontsource/m-plus-1-code/300.css";
import "@fontsource/m-plus-1-code/400.css";
import "./styles.css";
import { App } from "./App";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
