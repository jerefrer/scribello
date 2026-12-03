import { describe, expect, it } from "vitest";
import type { Caption } from "../lib/api";
import {
  barLines,
  captionsReducer,
  defaultRect,
  MAX_LINES,
  nextTextSize,
  type CaptionsState,
} from "./captionsState";

const empty: CaptionsState = { lines: [] };

function caption(utterance: number, text: string, isFinal: boolean): Caption {
  return { utterance, start: 0, end: 1, text, language: "en", isFinal };
}

function apply(...captions: Caption[]): CaptionsState {
  return captions.reduce((s, c) => captionsReducer(s, { type: "caption", caption: c }), empty);
}

describe("captionsReducer", () => {
  it("should replace a partial with the next partial of the same utterance (partial_replaces_partial_of_same_utterance)", () => {
    // Arrange + Act
    const state = apply(caption(1, "Hello", false), caption(1, "Hello there", false));

    // Assert
    expect(state.lines).toEqual([{ utterance: 1, text: "Hello there", final: false }]);
  });

  it("should fix a line on its final and start a new line for the next partial (final_fixes_line_and_next_partial_starts_new_line)", () => {
    // Arrange + Act
    const state = apply(caption(1, "Hello", false), caption(1, "Hello there.", true), caption(2, "How", false));

    // Assert
    expect(state.lines).toEqual([
      { utterance: 1, text: "Hello there.", final: true },
      { utterance: 2, text: "How", final: false },
    ]);
  });

  it("should attach a translation to its utterance even when it arrives late (translation_attaches_to_its_utterance_even_if_late)", () => {
    // Arrange
    const before = apply(caption(1, "Hello.", true), caption(2, "How are", false));

    // Act
    const state = captionsReducer(before, {
      type: "translation",
      translation: { utterance: 1, text: "Bonjour.", target: "fr" },
    });

    // Assert
    expect(state.lines[0]).toEqual({ utterance: 1, text: "Hello.", final: true, translation: "Bonjour." });
    expect(state.lines[1].translation).toBeUndefined();
  });

  it("should keep at most 200 lines (keeps_at_most_200_lines)", () => {
    // Arrange
    const captions = Array.from({ length: 250 }, (_, i) => caption(i, `Line ${i}.`, true));

    // Act
    const state = apply(...captions);

    // Assert
    expect(MAX_LINES).toBe(200);
    expect(state.lines).toHaveLength(200);
    expect(state.lines[0].utterance).toBe(50);
  });

  it("should drop the partial line when its final comes back empty", () => {
    // Arrange + Act
    const state = apply(caption(1, "Hello.", true), caption(2, "uh", false), caption(2, "", true));

    // Assert
    expect(state.lines.map((l) => l.utterance)).toEqual([1]);
  });

  it("should not add a line for an empty caption of an unknown utterance", () => {
    // Arrange + Act
    const state = apply(caption(3, "  ", true));

    // Assert
    expect(state.lines).toEqual([]);
  });

  it("should ignore a translation whose line is gone", () => {
    // Arrange
    const before = apply(caption(5, "Hi.", true));

    // Act
    const state = captionsReducer(before, { type: "translation", translation: { utterance: 1, text: "Salut.", target: "fr" } });

    // Assert
    expect(state).toBe(before);
  });

  it("should clear every line on reset", () => {
    // Arrange
    const before = apply(caption(1, "Hi.", true));

    // Act
    const state = captionsReducer(before, { type: "reset" });

    // Assert
    expect(state.lines).toEqual([]);
  });
});

describe("barLines", () => {
  it("should show the previous final above the current partial", () => {
    // Arrange
    const { lines } = apply(caption(1, "One.", true), caption(2, "Two.", true), caption(3, "Thr", false));

    // Act
    const bar = barLines(lines);

    // Assert
    expect(bar.map((l) => l.utterance)).toEqual([2, 3]);
  });

  it("should show the last two finals when nothing is being heard", () => {
    // Arrange
    const { lines } = apply(caption(1, "One.", true), caption(2, "Two.", true), caption(3, "Three.", true));

    // Act + Assert
    expect(barLines(lines).map((l) => l.utterance)).toEqual([2, 3]);
  });

  it("should show nothing before the first caption", () => {
    expect(barLines([])).toEqual([]);
  });
});

describe("nextTextSize", () => {
  it("should step the size by 2 px", () => {
    expect(nextTextSize(20, 1)).toBe(22);
    expect(nextTextSize(20, -1)).toBe(18);
  });

  it("should keep the size between 14 and 36 px", () => {
    expect(nextTextSize(36, 1)).toBe(36);
    expect(nextTextSize(14, -1)).toBe(14);
    expect(nextTextSize(35, 1)).toBe(36);
  });
});

describe("defaultRect", () => {
  const area = { x: 0, y: 25, width: 1440, height: 875 };

  it("should centre the bar 120 px above the bottom of the work area", () => {
    expect(defaultRect("bar", area)).toEqual({ x: 270, y: 25 + 875 - 120 - 140, width: 900, height: 140 });
  });

  it("should put the panel at the top right of the work area", () => {
    expect(defaultRect("panel", area)).toEqual({ x: 1440 - 340 - 24, y: 25 + 24, width: 340, height: 420 });
  });

  it("should narrow the bar on a screen smaller than it", () => {
    const small = { x: 0, y: 0, width: 800, height: 600 };
    expect(defaultRect("bar", small)).toEqual({ x: 24, y: 600 - 120 - 140, width: 752, height: 140 });
  });
});
