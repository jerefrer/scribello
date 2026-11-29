import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { AppProvider } from "./state";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { UpdaterProvider } from "./lib/updater";
import { installUiLogging } from "./lib/log";
import "./styles.css";

// In a plain browser during development, stand in for the Rust side.
if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) await import("./devMock");

installUiLogging();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      <AppProvider>
        <UpdaterProvider>
          <App />
        </UpdaterProvider>
      </AppProvider>
    </ErrorBoundary>
  </React.StrictMode>,
);
