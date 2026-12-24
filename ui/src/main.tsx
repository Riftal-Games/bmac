import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { markPointer } from "./pointerMark";
import "./styles/index.css";

async function start() {
  // The WebdriverIO bridge is only bundled into E2E builds.
  if (import.meta.env.VITE_BMAC_E2E === "1") {
    await import("@wdio/tauri-plugin");
  }
  const root = document.getElementById("root");
  if (!root) throw new Error("#root element missing from index.html");
  markPointer();
  createRoot(root).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}

void start();
