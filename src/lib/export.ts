// Export builders: plain text, SRT subtitles and Word, all fed by ExportDoc.

import { Document, HeadingLevel, Packer, Paragraph, TextRun } from "docx";
import type { ExportDoc, ExportParagraph } from "./doc";

export interface ExportOptions {
  timestamps: boolean;
  speakers: boolean;
}

/** "4:05" under an hour, "1:02:05" from one hour up. */
export function timestamp(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const ss = String(s).padStart(2, "0");
  if (h > 0) return `${h}:${String(m).padStart(2, "0")}:${ss}`;
  return `${m}:${ss}`;
}

// ---------------------------------------------------------------------------
// Shared layout logic for text and Word
// ---------------------------------------------------------------------------

interface LayoutItem {
  /** Speaker name, set when a header is printed above the paragraph. */
  header: string | null;
  /** Timestamp shown next to the header, when any. */
  headerTime: string | null;
  /** Paragraph text, already prefixed with "[timestamp] " when needed. */
  text: string;
}

function layout(doc: ExportDoc, opts: ExportOptions): LayoutItem[] {
  const multiSpeaker = new Set(doc.paragraphs.map((p) => p.speaker)).size > 1;
  const showHeaders = opts.speakers && multiSpeaker;
  let previous: ExportParagraph | null = null;
  return doc.paragraphs.map((p) => {
    const time = opts.timestamps && p.start !== null ? timestamp(p.start) : null;
    const hasHeader = showHeaders && (previous === null || previous.speaker !== p.speaker);
    previous = p;
    if (hasHeader) return { header: p.speakerName, headerTime: time, text: p.text };
    return { header: null, headerTime: null, text: time ? `[${time}] ${p.text}` : p.text };
  });
}

export function toText(doc: ExportDoc, opts: ExportOptions): string {
  const blocks = layout(doc, opts).map((item) => {
    if (item.header === null) return item.text;
    const head = item.headerTime ? `${item.header} (${item.headerTime})` : item.header;
    return `${head}\n${item.text}`;
  });
  return [doc.title, ...blocks].join("\n\n") + "\n";
}

// ---------------------------------------------------------------------------
// SRT
// ---------------------------------------------------------------------------

const MAX_CUE_CHARS = 84;
const MAX_CUE_SECONDS = 6;
const MAX_GAP_SECONDS = 0.8;
const SENTENCE_MIN_CHARS = 30;
const LINE_CHARS = 42;
const MIN_CUE_SECONDS = 0.5;
const SENTENCE_END = /[.?!…]["'”’)\]»]*$/;

interface Cue {
  speaker: number;
  words: string[];
  start: number | null;
  end: number | null;
}

function buildCues(doc: ExportDoc): Cue[] {
  const cues: Cue[] = [];
  let cur: Cue | null = null;
  let textLen = 0;
  let prevWord = "";
  let prevTimedEnd: number | null = null;

  for (const p of doc.paragraphs) {
    for (const w of p.words) {
      const timed = w.start !== null && w.end !== null;
      let split = cur === null || cur.speaker !== p.speaker;
      if (!split && cur !== null && timed) {
        const start = w.start as number;
        const end = w.end as number;
        if (textLen + 1 + w.text.length > MAX_CUE_CHARS) split = true;
        else if (cur.start !== null && end - cur.start > MAX_CUE_SECONDS) split = true;
        else if (prevTimedEnd !== null && start - prevTimedEnd > MAX_GAP_SECONDS) split = true;
        else if (SENTENCE_END.test(prevWord) && textLen >= SENTENCE_MIN_CHARS) split = true;
      }
      if (split) {
        cur = { speaker: p.speaker, words: [], start: null, end: null };
        cues.push(cur);
        textLen = 0;
      }
      const c = cur as Cue;
      textLen += (c.words.length > 0 ? 1 : 0) + w.text.length;
      c.words.push(w.text);
      if (timed) {
        if (c.start === null) c.start = w.start;
        c.end = w.end;
        prevTimedEnd = w.end;
      }
      prevWord = w.text;
    }
  }

  // Cues without any timed word cannot be shown: fold them into the previous cue.
  const kept: Cue[] = [];
  for (const c of cues) {
    if (c.start !== null) kept.push(c);
    else if (kept.length > 0) kept[kept.length - 1].words.push(...c.words);
  }
  return kept;
}

function wrapCue(text: string): string {
  if (text.length <= LINE_CHARS) return text;
  const middle = text.length / 2;
  let best = -1;
  for (let i = 0; i < text.length; i++) {
    if (text[i] === " " && (best === -1 || Math.abs(i - middle) < Math.abs(best - middle))) best = i;
  }
  if (best === -1) return text;
  return `${text.slice(0, best)}\n${text.slice(best + 1)}`;
}

function srtTime(seconds: number): string {
  const totalMs = Math.max(0, Math.round(seconds * 1000));
  const h = Math.floor(totalMs / 3_600_000);
  const m = Math.floor((totalMs % 3_600_000) / 60_000);
  const s = Math.floor((totalMs % 60_000) / 1000);
  const ms = totalMs % 1000;
  const p = (n: number, l = 2) => String(n).padStart(l, "0");
  return `${p(h)}:${p(m)}:${p(s)},${p(ms, 3)}`;
}

export function toSrt(doc: ExportDoc): string {
  const cues = buildCues(doc);
  let out = "";
  cues.forEach((cue, i) => {
    const start = cue.start as number;
    let end = Math.max(cue.end ?? start, start + MIN_CUE_SECONDS);
    const next = cues[i + 1];
    if (next && next.start !== null && end > next.start - 0.01) {
      const limit = next.start - 0.01;
      end = limit >= start + 0.1 ? limit : Math.max(limit, start);
    }
    out += `${i + 1}\n${srtTime(start)} --> ${srtTime(end)}\n${wrapCue(cue.words.join(" "))}\n\n`;
  });
  return out;
}

// ---------------------------------------------------------------------------
// Word
// ---------------------------------------------------------------------------

const FONT = "Georgia";

export async function toDocx(doc: ExportDoc, opts: ExportOptions): Promise<Uint8Array> {
  const children: Paragraph[] = [
    new Paragraph({ heading: HeadingLevel.HEADING_1, children: [new TextRun({ text: doc.title, font: FONT })] }),
  ];
  for (const item of layout(doc, opts)) {
    if (item.header !== null) {
      const runs = [new TextRun({ text: item.header, bold: true, font: FONT, size: 24 })];
      if (item.headerTime) {
        runs.push(new TextRun({ text: ` (${item.headerTime})`, bold: false, color: "8A7F74", font: FONT, size: 24 }));
      }
      children.push(new Paragraph({ children: runs, spacing: { before: 240 } }));
    }
    children.push(
      new Paragraph({
        children: [new TextRun({ text: item.text, font: FONT, size: 24 })],
        spacing: { line: 324, after: 160 },
      }),
    );
  }
  const document = new Document({
    styles: { default: { document: { run: { font: FONT } } } },
    sections: [{ children }],
  });
  const blob = await Packer.toBlob(document);
  return new Uint8Array(await blob.arrayBuffer());
}
