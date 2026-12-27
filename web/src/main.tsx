import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import "@fontsource-variable/geist/wght.css";
import "@fontsource-variable/geist-mono";
import { App } from "./app/App";
import { setGlassTempo } from "./components/liquid-glass/engine";
import "./styles/index.css";

// Use Liquid Glass UI's quick timings page-wide: selects, menus, dropdowns
// and popovers open in 250 ms and close in 200 ms instead of their slower
// default, which keeps the console responsive over long shifts.
setGlassTempo("quick");

const container = document.getElementById("root");
if (container === null) {
  throw new Error("index.html is missing its #root element");
}

createRoot(container).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
