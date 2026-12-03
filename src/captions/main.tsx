// Entry point of the live captions window (captions.html), opened by the Rust
// side when a call starts with captions on.

import React from "react";
import ReactDOM from "react-dom/client";
import { ErrorBoundary } from "../components/ErrorBoundary";
import { CaptionsApp } from "./CaptionsApp";
import "../styles.css";

// captions.html always has #root.
ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      <CaptionsApp />
    </ErrorBoundary>
  </React.StrictMode>,
);
