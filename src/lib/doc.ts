// Conversions between the engine's output, the editor document (TipTap JSON)
// and the neutral structure exports are built from.

import type { JSONContent } from "@tiptap/core";
import type { Transcript } from "./api";

/** Mark attributes carried by every recognised word in the editor. */
export interface WordAttrs {
  s: number; // start, seconds
  e: number; // end, seconds
  h: string | null; // what Whisper heard, when the glossary corrected it
}

/** `skippedLabel` describes a passage left untranscribed, given its length in seconds. */
export function transcriptToDoc(t: Transcript, skippedLabel: (seconds: number) => string): JSONContent {
  return {
    type: "doc",
    content: t.paragraphs.map((p) => {
      if (p.skippedUntil != null) {
        // One timed "word" spanning the passage, so a click plays it.
        const attrs: WordAttrs = { s: p.start, e: p.skippedUntil, h: null };
        const text = skippedLabel(p.skippedUntil - p.start);
        return { type: "paragraph", attrs: { speaker: p.speaker, skipped: true }, content: [{ type: "text", text, marks: [{ type: "w", attrs }] }] };
      }
      const content: JSONContent[] = [];
      p.words.forEach((w, i) => {
        if (i > 0) content.push({ type: "text", text: " " });
        const attrs: WordAttrs = { s: w.start, e: w.end, h: w.heard ?? null };
        content.push({ type: "text", text: w.text, marks: [{ type: "w", attrs }] });
      });
      return { type: "paragraph", attrs: { speaker: p.speaker }, content };
    }),
  };
}

export interface ExportWord {
  text: string;
  start: number | null;
  end: number | null;
}

export interface ExportParagraph {
  speaker: number;
  speakerName: string;
  /** Start time of the first timed word, if any. */
  start: number | null;
  text: string;
  words: ExportWord[];
}

export interface ExportDoc {
  title: string;
  duration: number | null;
  paragraphs: ExportParagraph[];
}

export function speakerName(names: string[], index: number, fallback: (n: number) => string) {
  return names[index]?.trim() || fallback(index + 1);
}

/**
 * Flatten the editor document. Words are re-split on whitespace so text the
 * user typed becomes untimed words next to the timed ones.
 */
export function docToExport(
  doc: JSONContent,
  title: string,
  duration: number | null,
  names: string[],
  fallbackName: (n: number) => string,
): ExportDoc {
  const paragraphs: ExportParagraph[] = [];
  for (const block of doc.content ?? []) {
    if (block.type !== "paragraph") continue;
    const speaker = Number(block.attrs?.speaker ?? 0);
    const words: ExportWord[] = [];
    let text = "";
    let pendingSpace = false;
    for (const node of block.content ?? []) {
      if (node.type !== "text" || !node.text) continue;
      const mark = node.marks?.find((m) => m.type === "w");
      const s = mark ? Number(mark.attrs?.s) : null;
      const e = mark ? Number(mark.attrs?.e) : null;
      text += node.text;
      // Split the node into tokens; a token continues the previous word when
      // no whitespace separates them (e.g. "Shanti" + "deva" after an edit).
      const parts = node.text.split(/(\s+)/);
      for (const part of parts) {
        if (part === "") continue;
        if (/^\s+$/.test(part)) {
          pendingSpace = true;
          continue;
        }
        const last = words[words.length - 1];
        if (last && !pendingSpace) {
          last.text += part;
          last.end = e ?? last.end;
          last.start = last.start ?? s;
        } else {
          words.push({ text: part, start: s, end: e });
        }
        pendingSpace = false;
      }
    }
    if (words.length === 0) continue;
    paragraphs.push({
      speaker,
      speakerName: speakerName(names, speaker, fallbackName),
      start: words.find((w) => w.start !== null)?.start ?? null,
      text: text.replace(/\s+/g, " ").trim(),
      words,
    });
  }
  return { title, duration, paragraphs };
}
