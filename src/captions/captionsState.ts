// What the captions window shows, built from the `caption` and
// `caption-translation` events, plus the pure rules of its controls.

import type { Caption, CaptionShape, CaptionTranslation, WindowRect } from "../lib/api";

export interface Line {
  utterance: number;
  text: string;
  /** A partial may still change; a final is the utterance's last word. */
  final: boolean;
  translation?: string;
}

export interface CaptionsState {
  lines: Line[];
}

export type CaptionsAction =
  | { type: "caption"; caption: Caption }
  | { type: "translation"; translation: CaptionTranslation }
  | { type: "reset" };

/** Lines kept for the panel; older ones are dropped. */
export const MAX_LINES = 200;

export const initialCaptions: CaptionsState = { lines: [] };

/** Index of the utterance's line, or -1. Searched from the end, where new lines go.
 * A loop, not `findLastIndex`: the app runs on macOS 12, whose WebKit may lack it. */
function lineOf(lines: Line[], utterance: number): number {
  for (let i = lines.length - 1; i >= 0; i--) {
    if (lines[i].utterance === utterance) return i;
  }
  return -1;
}

export function captionsReducer(state: CaptionsState, action: CaptionsAction): CaptionsState {
  switch (action.type) {
    case "reset":
      return initialCaptions;
    case "caption": {
      const c = action.caption;
      const empty = c.text.trim() === "";
      const i = lineOf(state.lines, c.utterance);
      if (i < 0) {
        if (empty) return state;
        const lines = [...state.lines, { utterance: c.utterance, text: c.text, final: c.isFinal }];
        return { lines: lines.slice(-MAX_LINES) };
      }
      // An empty final clears the partial it replaces: nothing was said.
      if (empty) return { lines: state.lines.filter((_, j) => j !== i) };
      const lines = state.lines.slice();
      lines[i] = { ...lines[i], text: c.text, final: c.isFinal };
      return { lines };
    }
    case "translation": {
      const t = action.translation;
      const i = lineOf(state.lines, t.utterance);
      // Its line may already be gone past MAX_LINES.
      if (i < 0) return state;
      const lines = state.lines.slice();
      lines[i] = { ...lines[i], translation: t.text };
      return { lines };
    }
  }
}

/** The bar shows the line being heard (or the last one) under the final before it. */
export function barLines(lines: Line[]): Line[] {
  if (lines.length === 0) return [];
  const current = lines[lines.length - 1];
  for (let i = lines.length - 2; i >= 0; i--) {
    if (lines[i].final) return [lines[i], current];
  }
  return [current];
}

export const MIN_TEXT_SIZE = 14;
export const MAX_TEXT_SIZE = 36;
const TEXT_STEP = 2;

/** The caption size after one A− (`-1`) or A+ (`1`) press, in px. */
export function nextTextSize(size: number, direction: 1 | -1): number {
  return Math.min(MAX_TEXT_SIZE, Math.max(MIN_TEXT_SIZE, size + direction * TEXT_STEP));
}

const BAR = { width: 900, height: 140, aboveBottom: 120 };
const PANEL = { width: 340, height: 420 };
/** Space kept between the window and the edges of the screen. */
const MARGIN = 24;

/**
 * Where each shape opens by default, in logical pixels, on a monitor's work
 * area (the screen without the menu bar and the Dock). Mirrored by
 * `default_captions_rect` in src-tauri/src/lib.rs.
 */
export function defaultRect(shape: CaptionShape, area: WindowRect): WindowRect {
  if (shape === "panel") {
    return { x: area.x + area.width - PANEL.width - MARGIN, y: area.y + MARGIN, width: PANEL.width, height: PANEL.height };
  }
  const width = Math.min(BAR.width, area.width - 2 * MARGIN);
  return {
    x: area.x + (area.width - width) / 2,
    y: area.y + area.height - BAR.aboveBottom - BAR.height,
    width,
    height: BAR.height,
  };
}
