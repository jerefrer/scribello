// What the interface sees, written to the app's log file next to the engine's
// lines (~/Library/Logs/me.frerejeremy.scribello/ on macOS): job stages as
// received, window visibility, errors, and stalls in drawing — the window can
// stop repainting while the engine keeps working, which only a log reveals.

import { error as pluginError, info as pluginInfo } from "@tauri-apps/plugin-log";

/** A drawing gap this long while the window is visible counts as a stall. */
const STALL_MS = 5000;

// Logging must never break the interface (no log plugin in the browser demo).
const quiet = (p: Promise<void>) => p.catch(() => {});

export const uiLog = {
  info: (message: string) => quiet(pluginInfo(`ui: ${message}`)),
  error: (message: string) => quiet(pluginError(`ui: ${message}`)),
};

/** Tracks animation frames against a clock and says when drawing stalls or resumes. */
export class FrameWatch {
  private lastFrame = 0;
  private stalledSince: number | null = null;
  private resumedAfter: number | null = null;

  frame(now: number) {
    if (this.stalledSince !== null) {
      this.resumedAfter = now - this.stalledSince;
      this.stalledSince = null;
    }
    this.lastFrame = now;
  }

  /** Called on a timer; returns a line to log, if any. */
  tick(now: number, visible: boolean): string | null {
    if (this.resumedAfter !== null) {
      const ms = this.resumedAfter;
      this.resumedAfter = null;
      return `rendering resumed after ${Math.round(ms / 1000)} s`;
    }
    if (!visible) {
      // A hidden window draws nothing by design.
      this.lastFrame = now;
      return null;
    }
    if (this.stalledSince === null && now - this.lastFrame >= STALL_MS) {
      this.stalledSince = this.lastFrame;
      return `rendering stalled: no frame for ${Math.round((now - this.lastFrame) / 1000)} s`;
    }
    return null;
  }
}

export function installUiLogging() {
  document.addEventListener("visibilitychange", () => uiLog.info(`window ${document.visibilityState}`));
  window.addEventListener("error", (e) => uiLog.error(`${e.message} at ${e.filename}:${e.lineno}`));
  window.addEventListener("unhandledrejection", (e) => uiLog.error(`unhandled rejection: ${String(e.reason)}`));

  const watch = new FrameWatch();
  const onFrame = (t: number) => {
    watch.frame(t);
    requestAnimationFrame(onFrame);
  };
  requestAnimationFrame(onFrame);
  window.setInterval(() => {
    const line = watch.tick(performance.now(), document.visibilityState === "visible");
    if (line) uiLog.info(line);
  }, 1000);
}
