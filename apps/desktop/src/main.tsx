import "@fontsource/host-grotesk/400.css";
import "@fontsource/host-grotesk/500.css";
import "@fontsource/atkinson-hyperlegible-mono/400.css";
import "./app.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";

document.documentElement.dataset.platform = /Mac/.test(navigator.userAgent) ? "macos" : "other";

const root = document.getElementById("root");
if (root === null) throw new Error("index.html is missing #root");

createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
