import React from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import "./index.css";

// Forward uncaught browser/JS errors and unhandled promise rejections into <AppData>/logs/szklana.log
window.addEventListener("error", (event) => {
  invoke("log_frontend_error", {
    level: "error",
    source: "window.onerror",
    message: event.message || "Uncaught window error",
    stack: event.error?.stack || `${event.filename || ""}:${event.lineno || 0}:${event.colno || 0}`,
  }).catch(() => {});
});

window.addEventListener("unhandledrejection", (event) => {
  const reason = event.reason;
  const msg = reason instanceof Error ? reason.message : String(reason);
  const stack = reason instanceof Error ? reason.stack || null : null;
  invoke("log_frontend_error", {
    level: "error",
    source: "unhandledrejection",
    message: msg,
    stack,
  }).catch(() => {});
});

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
