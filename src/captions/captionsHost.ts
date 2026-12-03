// What the captions window asks of the app: saving its settings, and placing
// and watching its own window. Kept apart so the window can be tested without Tauri.

import { currentMonitor, getCurrentWindow, LogicalPosition, LogicalSize, primaryMonitor } from "@tauri-apps/api/window";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { api, type CallSettings, type CaptionShape, type WindowRect } from "../lib/api";
import { uiLog } from "../lib/log";
import { defaultRect } from "./captionsState";

/** Moves and resizes come in bursts while dragging: saved once they settle. */
const RECT_SAVE_DELAY_MS = 500;

let saving: Promise<void> = Promise.resolve();

/**
 * Saves `patch` into the call settings. The settings are read again first, so
 * a change made meanwhile in the main window is kept; saves run one at a time.
 */
export function saveCallSettings(patch: Partial<CallSettings>): Promise<void> {
  saving = saving
    .then(async () => {
      const { settings } = await api.appInfo();
      await api.setSettings({ ...settings, calls: { ...settings.calls, ...patch } });
    })
    .catch((e: unknown) => uiLog.error(`captions: could not save the settings: ${String(e)}`));
  return saving;
}

/** Puts the window where `shape` opens by default, on its current screen. Returns where. */
export async function placeForShape(shape: CaptionShape): Promise<WindowRect | null> {
  const monitor = (await currentMonitor()) ?? (await primaryMonitor());
  if (!monitor) return null;
  const position = monitor.workArea.position.toLogical(monitor.scaleFactor);
  const size = monitor.workArea.size.toLogical(monitor.scaleFactor);
  const rect = defaultRect(shape, { x: position.x, y: position.y, width: size.width, height: size.height });
  const win = getCurrentWindow();
  await win.setSize(new LogicalSize(rect.width, rect.height));
  await win.setPosition(new LogicalPosition(rect.x, rect.y));
  return rect;
}

/** Calls `cb` with the window's place, in logical pixels, once a move or resize settles. */
export async function watchWindowRect(cb: (rect: WindowRect) => void): Promise<UnlistenFn> {
  const win = getCurrentWindow();
  let timer: ReturnType<typeof setTimeout> | undefined;
  const changed = () => {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      const scale = await win.scaleFactor();
      const position = (await win.outerPosition()).toLogical(scale);
      const size = (await win.innerSize()).toLogical(scale);
      cb({ x: position.x, y: position.y, width: size.width, height: size.height });
    }, RECT_SAVE_DELAY_MS);
  };
  const unlisten = await Promise.all([win.onMoved(changed), win.onResized(changed)]);
  return () => {
    clearTimeout(timer);
    unlisten.forEach((un) => un());
  };
}
