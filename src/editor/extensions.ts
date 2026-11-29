// Editor schema and behaviour: timed words, speaker labels, the playing-word
// highlight and click-to-seek.

import { Extension, Mark } from "@tiptap/core";
import Document from "@tiptap/extension-document";
import Paragraph from "@tiptap/extension-paragraph";
import type { Node as PMNode } from "@tiptap/pm/model";
import { Plugin, PluginKey, type EditorState } from "@tiptap/pm/state";
import { Decoration, DecorationSet, type EditorView } from "@tiptap/pm/view";
import { clock } from "../lib/format";

export const TranscriptDocument = Document.extend({ content: "paragraph+" });

export const SpeakerParagraph = Paragraph.extend({
  addAttributes() {
    return {
      speaker: {
        default: 0,
        keepOnSplit: true,
        parseHTML: (el) => Number(el.getAttribute("data-speaker") ?? 0),
        renderHTML: (attrs) => ({ "data-speaker": attrs.speaker }),
      },
      /** A passage left untranscribed; its text only describes it. */
      skipped: {
        default: false,
        keepOnSplit: false,
        parseHTML: (el) => el.hasAttribute("data-skipped"),
        renderHTML: (attrs) => (attrs.skipped ? { "data-skipped": "" } : {}),
      },
    };
  },
});

/** A recognised word. Not inclusive: text typed right after a word is untimed. */
export const WordMark = Mark.create({
  name: "w",
  inclusive: false,
  addAttributes() {
    return {
      s: { default: null, parseHTML: (el) => numberAttr(el, "data-s"), renderHTML: (a) => (a.s == null ? {} : { "data-s": a.s }) },
      e: { default: null, parseHTML: (el) => numberAttr(el, "data-e"), renderHTML: (a) => (a.e == null ? {} : { "data-e": a.e }) },
      h: {
        default: null,
        parseHTML: (el) => el.getAttribute("data-h"),
        renderHTML: (a) => (a.h ? { "data-h": a.h, class: "w-fixed" } : {}),
      },
    };
  },
  parseHTML() {
    return [{ tag: "span[data-s]" }];
  },
  renderHTML({ HTMLAttributes }) {
    return ["span", HTMLAttributes, 0];
  },
});

function numberAttr(el: HTMLElement, name: string) {
  const v = el.getAttribute(name);
  return v == null ? null : Number(v);
}

// ---------- Word index ----------

export interface WordSpan {
  from: number;
  to: number;
  s: number;
  e: number;
}

/** Timed words in document order. */
export function indexWords(doc: PMNode): WordSpan[] {
  const out: WordSpan[] = [];
  doc.descendants((node, pos) => {
    if (!node.isText) return true;
    const m = node.marks.find((mk) => mk.type.name === "w");
    if (m && m.attrs.s != null) {
      const last = out[out.length - 1];
      // Adjacent nodes of one word (split by an edit) count once.
      if (last && last.to === pos && last.s === m.attrs.s) last.to = pos + node.nodeSize;
      else out.push({ from: pos, to: pos + node.nodeSize, s: m.attrs.s, e: m.attrs.e ?? m.attrs.s });
    }
    return false;
  });
  return out;
}

/** The word being spoken at time t: the last word starting at or before t. */
export function wordAt(words: WordSpan[], t: number): WordSpan | null {
  let lo = 0;
  let hi = words.length - 1;
  let found = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (words[mid].s <= t) {
      found = mid;
      lo = mid + 1;
    } else hi = mid - 1;
  }
  if (found < 0) return null;
  const w = words[found];
  // Past the end of the word by more than a pause: nothing is being said.
  return t - w.e > 1.5 ? null : w;
}

/** How far before a clicked word the decoder may land after seeking (MP3 seeks are approximate). */
const SEEK_SLACK = 0.75;

/**
 * The word to highlight at time t. `pin` is the start of a word the user just
 * clicked: it stays highlighted while the audio sits just before it or inside
 * it, so an imprecise seek does not jump the highlight back to the previous
 * word. Returns the pin to keep, or null once playback has moved on.
 */
export function activeWord(words: WordSpan[], t: number, pin: number | null): { word: WordSpan | null; pin: number | null } {
  if (pin !== null) {
    const clicked = wordAt(words, pin);
    if (clicked && t >= pin - SEEK_SLACK && t < clicked.e) return { word: clicked, pin };
  }
  return { word: wordAt(words, t), pin: null };
}

/** Time of the timed word at or nearest before `pos`. */
export function timeAtPos(state: EditorState, pos: number): number | null {
  const $pos = state.doc.resolve(pos);
  // Inside a word, nodeAfter is that word. Between nodes, a click at the end
  // of a word lands here too: prefer the word before, then the one after.
  const candidates = $pos.textOffset > 0 ? [$pos.nodeAfter] : [$pos.nodeBefore, $pos.nodeAfter];
  for (const n of candidates) {
    const m = n?.marks.find((mk) => mk.type.name === "w");
    if (m && m.attrs.s != null) return m.attrs.s;
  }
  // Untimed text: use the nearest timed word before it in the paragraph.
  let t: number | null = null;
  const start = $pos.start();
  state.doc.nodesBetween(start, pos, (node) => {
    const m = node.marks.find((mk) => mk.type.name === "w");
    if (m && m.attrs.s != null) t = m.attrs.s;
  });
  return t;
}

// ---------- Playback highlight + speaker labels ----------

export interface TranscriptOptions {
  speakerName: (index: number) => string;
  speakerColor: (index: number) => string;
  onSeek: (t: number) => void;
  onSpeakerClick: (paragraphPos: number, speaker: number, rect: DOMRect) => void;
  clickToSeek: () => boolean;
}

export const highlightKey = new PluginKey<{ active: WordSpan | null; deco: DecorationSet }>("highlight");
const labelsKey = new PluginKey<DecorationSet>("labels");

/** Dispatch on the view to move the highlight. */
export function setActiveWord(view: EditorView, word: WordSpan | null) {
  const cur = highlightKey.getState(view.state)?.active;
  if (cur?.from === word?.from && cur?.to === word?.to) return;
  view.dispatch(view.state.tr.setMeta(highlightKey, word).setMeta("addToHistory", false));
}

/** Dispatch on the view after speaker names change. */
export function refreshLabels(view: EditorView) {
  view.dispatch(view.state.tr.setMeta(labelsKey, true).setMeta("addToHistory", false));
}

function firstTime(node: PMNode): number | null {
  let t: number | null = null;
  node.descendants((child) => {
    if (t !== null) return false;
    const m = child.marks.find((mk) => mk.type.name === "w");
    if (m && m.attrs.s != null) t = m.attrs.s;
    return false;
  });
  return t;
}

function buildLabels(doc: PMNode, opts: TranscriptOptions): DecorationSet {
  const decos: Decoration[] = [];
  let prevSpeaker: number | null = null;
  doc.forEach((node, offset) => {
    const speaker = Number(node.attrs.speaker ?? 0);
    if (speaker !== prevSpeaker) {
      const time = firstTime(node);
      const name = opts.speakerName(speaker);
      const color = opts.speakerColor(speaker);
      decos.push(
        Decoration.widget(
          offset + 1,
          () => {
            const el = document.createElement("span");
            el.className = "speaker-label";
            el.contentEditable = "false";
            el.style.display = "flex";
            el.dataset.paragraph = String(offset);
            el.dataset.speaker = String(speaker);
            const dot = document.createElement("span");
            dot.style.cssText = `width:8px;height:8px;border-radius:50%;background:${color};flex:none`;
            const nameEl = document.createElement("span");
            nameEl.className = "speaker-name";
            nameEl.style.color = color;
            nameEl.textContent = name;
            el.append(dot, nameEl);
            if (time !== null) {
              const timeEl = document.createElement("span");
              timeEl.className = "speaker-time";
              timeEl.dataset.time = String(time);
              timeEl.textContent = clock(time);
              el.append(timeEl);
            }
            return el;
          },
          { side: -1, ignoreSelection: true, key: `${speaker}|${name}|${color}|${time}` },
        ),
      );
    }
    prevSpeaker = speaker;
  });
  return DecorationSet.create(doc, decos);
}

export const TranscriptBehaviour = Extension.create<TranscriptOptions>({
  name: "transcriptBehaviour",

  addOptions() {
    return {
      speakerName: (i) => `Speaker ${i + 1}`,
      speakerColor: () => "#888",
      onSeek: () => {},
      onSpeakerClick: () => {},
      clickToSeek: () => true,
    };
  },

  addProseMirrorPlugins() {
    const opts = this.options;
    const highlight = new Plugin({
      key: highlightKey,
      state: {
        init: (): { active: WordSpan | null; deco: DecorationSet } => ({ active: null, deco: DecorationSet.empty }),
        apply(tr, prev) {
          const meta = tr.getMeta(highlightKey) as WordSpan | null | undefined;
          if (meta !== undefined) {
            return {
              active: meta,
              deco: meta
                ? DecorationSet.create(tr.doc, [Decoration.inline(meta.from, meta.to, { class: "w-now" })])
                : DecorationSet.empty,
            };
          }
          if (!tr.docChanged) return prev;
          return { active: null, deco: prev.deco.map(tr.mapping, tr.doc) };
        },
      },
      props: {
        decorations: (state) => highlightKey.getState(state)?.deco,
      },
    });

    const labels = new Plugin({
      key: labelsKey,
      state: {
        init: (_, state) => buildLabels(state.doc, opts),
        apply(tr, prev) {
          if (!tr.docChanged && !tr.getMeta(labelsKey)) return prev;
          return buildLabels(tr.doc, opts);
        },
      },
      props: {
        decorations: (state) => labelsKey.getState(state),
        handleDOMEvents: {
          mousedown(_view, event) {
            const target = event.target as HTMLElement;
            const timeEl = target.closest(".speaker-time") as HTMLElement | null;
            if (timeEl) {
              opts.onSeek(Number(timeEl.dataset.time));
              event.preventDefault();
              return true;
            }
            const label = target.closest(".speaker-label") as HTMLElement | null;
            if (label) {
              const nameEl = label.querySelector(".speaker-name") as HTMLElement;
              opts.onSpeakerClick(Number(label.dataset.paragraph), Number(label.dataset.speaker), nameEl.getBoundingClientRect());
              event.preventDefault();
              return true;
            }
            return false;
          },
        },
        handleClick(view, pos, event) {
          if (!opts.clickToSeek() || event.shiftKey || event.metaKey || event.ctrlKey) return false;
          if (!view.state.selection.empty) return false;
          const t = timeAtPos(view.state, pos);
          if (t !== null) opts.onSeek(t);
          return false;
        },
      },
    });

    return [highlight, labels];
  },
});

// ---------- Find & replace ----------

export interface Match {
  from: number;
  to: number;
}

interface SearchState {
  query: string;
  matches: Match[];
  current: number;
  deco: DecorationSet;
}

export const searchKey = new PluginKey<SearchState>("search");

/** Case-insensitive matches of `query`, within paragraphs. */
export function findMatches(doc: PMNode, query: string): Match[] {
  const q = query.toLowerCase();
  if (!q) return [];
  const out: Match[] = [];
  doc.forEach((block, offset) => {
    const text = block.textContent.toLowerCase();
    let i = text.indexOf(q);
    while (i >= 0) {
      // Paragraph content holds only text nodes, so offsets map one to one.
      out.push({ from: offset + 1 + i, to: offset + 1 + i + q.length });
      i = text.indexOf(q, i + q.length);
    }
  });
  return out;
}

function searchDecos(doc: PMNode, matches: Match[], current: number) {
  return DecorationSet.create(
    doc,
    matches.map((m, i) => Decoration.inline(m.from, m.to, { class: i === current ? "find-current" : "find-match" })),
  );
}

export function setSearch(view: EditorView, query: string, current = 0) {
  view.dispatch(view.state.tr.setMeta(searchKey, { query, current }).setMeta("addToHistory", false));
}

/** Replace every match, keeping each word's timing. Returns the count. */
export function replaceAll(view: EditorView, query: string, replacement: string): number {
  const { state } = view;
  const matches = findMatches(state.doc, query);
  const tr = state.tr;
  for (const m of matches.slice().reverse()) {
    if (replacement === "") tr.delete(m.from, m.to);
    else tr.replaceWith(m.from, m.to, state.schema.text(replacement, state.doc.nodeAt(m.from)?.marks ?? []));
  }
  if (matches.length) view.dispatch(tr);
  return matches.length;
}

export const SearchHighlight = Extension.create({
  name: "searchHighlight",
  addProseMirrorPlugins() {
    return [
      new Plugin<SearchState>({
        key: searchKey,
        state: {
          init: () => ({ query: "", matches: [], current: 0, deco: DecorationSet.empty }),
          apply(tr, prev) {
            const meta = tr.getMeta(searchKey) as { query: string; current: number } | undefined;
            if (!meta && !tr.docChanged) return prev;
            const query = meta?.query ?? prev.query;
            const matches = findMatches(tr.doc, query);
            const current = Math.min(meta?.current ?? prev.current, Math.max(0, matches.length - 1));
            return { query, matches, current, deco: searchDecos(tr.doc, matches, current) };
          },
        },
        props: {
          decorations: (state) => searchKey.getState(state)?.deco,
        },
      }),
    ];
  },
});
