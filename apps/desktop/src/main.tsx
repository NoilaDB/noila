// Spike T1.6b: this branch renders the data grid spike page instead of the app shell.
import "./spike/csp-watch";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { GridSpike } from "./spike/GridSpike";

const container = document.getElementById("root");
if (container === null) {
  throw new Error("The #root element is missing from index.html.");
}

createRoot(container).render(
  <StrictMode>
    <GridSpike />
  </StrictMode>,
);
