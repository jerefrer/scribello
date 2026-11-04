import { describe, expect, it } from "vitest";
import { getSchema } from "@tiptap/core";
import Text from "@tiptap/extension-text";
import { Node as PMNode } from "@tiptap/pm/model";
import { transcriptToDoc } from "../lib/doc";
import { EditorState } from "@tiptap/pm/state";
import { findMatches, indexWords, SpeakerParagraph, timeAtPos, TranscriptDocument, wordAt, WordMark } from "./extensions";

const schema = getSchema([TranscriptDocument, SpeakerParagraph, Text, WordMark]);

function doc() {
  const json = transcriptToDoc({
    language: "en",
    duration: 10,
    speakers: 2,
    paragraphs: [
      {
        speaker: 0,
        start: 0,
        words: [
          { text: "Hello", start: 0, end: 0.5, prob: 1 },
          { text: "Śāntideva.", start: 0.6, end: 1.2, prob: 1, heard: "Shantideva." },
        ],
      },
      { speaker: 1, start: 5, words: [{ text: "Yes,", start: 5, end: 5.3, prob: 1 }, { text: "hello.", start: 5.4, end: 6, prob: 1 }] },
    ],
  });
  return PMNode.fromJSON(schema, json);
}

describe("indexWords", () => {
  it("should list every timed word in document order when built from a transcript", () => {
    // Arrange
    const d = doc();

    // Act
    const words = indexWords(d);

    // Assert
    expect(words.map((w) => w.s)).toEqual([0, 0.6, 5, 5.4]);
    expect(d.textBetween(words[1].from, words[1].to)).toBe("Śāntideva.");
  });
});

describe("wordAt", () => {
  const words = indexWords(doc());

  it("should return the word being spoken when time falls inside it", () => {
    // Act
    const w = wordAt(words, 0.8);

    // Assert
    expect(w?.s).toBe(0.6);
  });

  it("should return nothing when time is in a long pause after a word", () => {
    // Act
    const w = wordAt(words, 3.5);

    // Assert
    expect(w).toBeNull();
  });

  it("should return nothing when time is before the first word", () => {
    // Act
    const w = wordAt(words, -1);

    // Assert
    expect(w).toBeNull();
  });
});

describe("timeAtPos", () => {
  it("should take the word before when the position is right after a word", () => {
    // Arrange
    const d = doc();
    const state = EditorState.create({ doc: d });
    const words = indexWords(d);

    // Act
    const t = timeAtPos(state, words[0].to);

    // Assert
    expect(t).toBe(0);
  });

  it("should take the word itself when the position is inside it", () => {
    // Arrange
    const d = doc();
    const state = EditorState.create({ doc: d });
    const words = indexWords(d);

    // Act
    const t = timeAtPos(state, words[1].from + 3);

    // Assert
    expect(t).toBe(0.6);
  });
});

describe("findMatches", () => {
  it("should find matches in every paragraph ignoring case", () => {
    // Arrange
    const d = doc();

    // Act
    const matches = findMatches(d, "HELLO");

    // Assert
    expect(matches).toHaveLength(2);
    expect(matches.map((m) => d.textBetween(m.from, m.to))).toEqual(["Hello", "hello"]);
  });

  it("should find nothing when the query is empty", () => {
    // Act
    const matches = findMatches(doc(), "");

    // Assert
    expect(matches).toEqual([]);
  });
});
