// Entry point of the call's floating window (captions.html), opened by the
// Rust side when a call starts: the live captions, or with `?mode=indicator`
// only the recording indicator.

import React from "react";
import ReactDOM from "react-dom/client";
import { ErrorBoundary } from "../components/ErrorBoundary";
import { CaptionsApp, captionsMode } from "./CaptionsApp";
import "../styles.css";

// captions.html always has #root.
ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      <CaptionsApp mode={captionsMode(window.location.search)} />
    </ErrorBoundary>
  </React.StrictMode>,
);
