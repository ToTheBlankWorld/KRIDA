import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import "@fontsource-variable/archivo/wdth.css";
import "@fontsource-variable/geist-mono";
// Glisse inserts its stylesheet once, first in <head>, so KRIDA's own CSS below
// still wins ties. Importing it here installs the glass styles before the first
// route chunk mounts.
import "glisse";
import { App } from "./app/App";
import "./styles/index.css";

const container = document.getElementById("root");
if (container === null) {
  throw new Error("index.html is missing its #root element");
}

createRoot(container).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
