// Browser-only stand-in for the Rust side, for working on the interface with
// `npm run dev` in a normal browser. Never loaded inside the Tauri app.

import { mockConvertFileSrc, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { Glossary, Meta, Settings, Transcript, Word } from "./lib/api";

const TEXT = [
  [0, "Welcome back to Music Notes. My guest today has spent twenty years with the letters of Antonin Dvorak, and we are going to talk about the New World Symphony."],
  [1, "Thank you for having me. What people often forget is that Dvorak wrote it in New York, homesick, while he was teaching at the National Conservatory."],
  [0, "So is it an American piece or a Czech one?"],
  [1, "Both, really. He listens to spirituals, but the melodies keep turning towards Bohemia. You hear the same longing in Smetana and, later, in Janacek."],
  [0, "And Martinu, who also wrote far from home."],
  [1, "Exactly. Martinu spent the war in the United States too. There is a whole family of exiled Czech music, and the Largo of the New World is its most famous page."],
] as const;

/** Spellings the glossary would correct, as Whisper tends to write them. */
const CORRECTIONS: Record<string, string> = { Antonin: "Antonín", Dvorak: "Dvořák", Janacek: "Janáček", Martinu: "Martinů" };

function sample(): Transcript {
  let t = 3.2;
  const paragraphs = TEXT.map(([speaker, text]) => {
    const start = t;
    const words: Word[] = text.split(" ").map((w) => {
      const d = 0.18 + w.length * 0.045;
      const word: Word = { text: w, start: t, end: t + d, prob: 0.9 };
      const bare = w.replace(/[^A-Za-z]/g, "");
      if (CORRECTIONS[bare]) {
        word.heard = w;
        word.text = w.replace(bare, CORRECTIONS[bare]);
      }
      t += d + 0.08;
      return word;
    });
    t += 1.2;
    return { speaker, start, words };
  });
  // ?music: the Largo is then played, which Scribello leaves untranscribed.
  if (new URLSearchParams(location.search).has("music")) {
    paragraphs.push({ speaker: 1, start: t, words: [], skippedUntil: t + 48 } as (typeof paragraphs)[number]);
    t += 48;
  }
  return { language: "en", duration: t, speakers: 2, paragraphs };
}

const now = Date.now();
const transcripts: Meta[] = [
  {
    id: "running",
    title: "Team meeting — 12 March",
    audioPath: "/x/team-meeting.m4a",
    createdAt: now - 60_000,
    status: "running",
    options: { languages: [], speakers: null, quality: "accurate", useGlossary: true },
    speakerNames: [],
    source: "file",
  },
  {
    id: "done",
    title: "Music Notes — The New World Symphony",
    audioPath: "/x/music-notes-dvorak.mp3",
    createdAt: now - 3600_000 * 26,
    status: "done",
    duration: 1512,
    language: "en",
    options: { languages: [], speakers: null, quality: "accurate", useGlossary: true },
    speakerNames: ["Claire Martin", "Tomáš Novák"],
    source: "file",
  },
  {
    id: "failed",
    title: "Lecture — A history of printing",
    audioPath: "/x/printing-lecture.m4a",
    createdAt: now - 3600_000 * 24 * 40,
    status: "failed",
    error: "interrupted",
    options: { languages: ["fr"], speakers: 1, quality: "fast", useGlossary: true },
    speakerNames: [],
    source: "file",
  },
];

let settings: Settings = {
  quality: "accurate",
  languages: [],
  speakers: null,
  skipSeconds: 3,
  shortcutPlayPause: "CommandOrControl+Alt+Space",
  shortcutBack: "Control+Alt+Left",
  shortcutForward: "Control+Alt+Right",
  clickToSeek: true,
  uiLanguage: new URLSearchParams(location.search).get("lang"),
  autoUpdate: true,
  calls: {
    recordMic: true,
    micId: null,
    captions: true,
    translateTo: "fr",
    shape: "bar",
    textSize: 20,
    showTranslation: true,
    window: null,
  },
};
let glossary: Glossary = {
  terms: ["Dvořák", "Janáček", "Martinů", "Antonín", "Smetana", "Bohuslav", "Vltava", "Kubelík", "Brno", "Leoš"],
  usage: { "Dvořák": 41, "Janáček": 12, "Martinů": 9 },
};
const setup = new URLSearchParams(location.search).has("setup");
let installed = !setup;

/** Plays a model download over about forty seconds. */
async function fakeDownload() {
  const { emit } = await import("@tauri-apps/api/event");
  const total = 3_141_585_688;
  for (let i = 1; i <= 80; i++) {
    await new Promise((r) => setTimeout(r, 500));
    await emit("download", { received: Math.round((total * i) / 80), total });
  }
  installed = true;
  return null;
}
if (new URLSearchParams(location.search).has("noglossary")) glossary = { terms: [], usage: {} };

mockWindows("main");
mockIPC((cmd, args) => {
  const a = args as Record<string, unknown>;
  switch (cmd) {
    case "app_info":
      return { installed: { accurate: installed, fast: false, speakers: installed }, settings, locale: "fr-FR" };
    case "download_models":
      return fakeDownload();
    case "list_transcripts":
      return transcripts;
    case "get_transcript":
      return { meta: transcripts.find((m) => m.id === a.id), result: sample(), doc: null, audioExists: true };
    case "get_glossary":
      return glossary;
    case "set_glossary":
      glossary = { ...glossary, terms: a.terms as string[] };
      return glossary;
    case "example_glossary":
      return ["Rinpoche", "saṃsāra", "Śāntideva", "Nāgārjuna", "bodhicitta"];
    case "set_settings":
      settings = a.settings as Settings;
      return null;
    case "update_meta": {
      const m = transcripts.find((x) => x.id === a.id)!;
      Object.assign(m, Object.fromEntries(Object.entries(a).filter(([k, v]) => k !== "id" && v != null)));
      return { ...m };
    }
    case "plugin:app|version":
      return "0.1.0";
    case "initial_files":
      return [];
    case "search_transcripts": {
      const q = String(a.query).toLowerCase();
      const text = sample().paragraphs.map((p) => p.words.map((w) => w.text).join(" ")).join(" ");
      const i = text.toLowerCase().indexOf(q);
      if (i < 0) return [];
      return transcripts
        .filter((m) => m.status === "done")
        .map((m) => ({ id: m.id, before: "…" + text.slice(Math.max(0, i - 40), i), matched: text.slice(i, i + q.length), after: text.slice(i + q.length, i + q.length + 40) + "…" }));
    }
    case "call_support":
      return { kind: "ready" };
    case "call_microphones":
      return [{ id: "built-in", name: "MacBook Pro Microphone", isDefault: true }];
    case "translation_targets":
      return [
        { code: "fr", name: "French", installed: true, size: 156_866_560 },
        { code: "es", name: "Spanish", installed: false, size: 163_082_240 },
      ];
    case "plugin:event|listen":
      return Math.floor(Math.random() * 1e6);
    default:
      return null;
  }
}, { shouldMockEvents: true });
mockConvertFileSrc("macos");

// A silent recording as long as the demo transcript says, so the player,
// click-to-listen and the highlight really work in the browser.
const silence = URL.createObjectURL(silentWav(1512));
(window as unknown as { __TAURI_INTERNALS__: { convertFileSrc: () => string } }).__TAURI_INTERNALS__.convertFileSrc = () => silence;

function silentWav(seconds: number): Blob {
  const rate = 3000;
  const n = rate * seconds;
  const buf = new ArrayBuffer(44 + n);
  const v = new DataView(buf);
  const ascii = (o: number, s: string) => [...s].forEach((c, i) => v.setUint8(o + i, c.charCodeAt(0)));
  ascii(0, "RIFF");
  v.setUint32(4, 36 + n, true);
  ascii(8, "WAVEfmt ");
  v.setUint32(16, 16, true);
  v.setUint16(20, 1, true); // PCM
  v.setUint16(22, 1, true); // mono
  v.setUint32(24, rate, true);
  v.setUint32(28, rate, true);
  v.setUint16(32, 1, true);
  v.setUint16(34, 8, true);
  ascii(36, "data");
  v.setUint32(40, n, true);
  new Uint8Array(buf, 44).fill(128);
  return new Blob([buf], { type: "audio/wav" });
}


// Simulate a running job's progress events.
import("@tauri-apps/api/event").then(({ emit }) => {
  const words = sample().paragraphs.flatMap((p) => p.words);
  let i = 0;
  setInterval(() => {
    // Repeated each tick: events sent before the app subscribes would be lost.
    emit("job", { id: "running", event: { kind: "stage", stage: "transcribing" } });
    emit("job", { id: "running", event: { kind: "language", language: "en" } });
    i = (i + 4) % words.length;
    emit("job", { id: "running", event: { kind: "words", words: words.slice(i, i + 4) } });
    emit("job", { id: "running", event: { kind: "progress", fraction: Math.min(0.97, 0.05 + i / words.length / 2) } });
  }, 400);
});
