import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import "@fontsource-variable/schibsted-grotesk";
import "@fontsource-variable/geist-mono";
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
