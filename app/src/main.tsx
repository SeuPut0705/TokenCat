import "@fontsource-variable/jetbrains-mono/wght.css";
import "./styles/app.css";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "./App";
import { Widget } from "./components/Widget";
import { HubProvider } from "./hub";

// `?view=widget` is the floating mini widget's window; it shares everything but its root component.
const widget = new URLSearchParams(window.location.search).get("view") === "widget";
if (widget) document.documentElement.dataset.view = "widget";

const root = document.getElementById("root");
if (!root) throw new Error("#root is missing from index.html");

createRoot(root).render(
  <StrictMode>
    <HubProvider>
      {widget ? <Widget /> : <App />}
    </HubProvider>
  </StrictMode>,
);
