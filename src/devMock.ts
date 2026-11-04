// Browser-only stand-in for the Rust side, for working on the interface with
// `npm run dev` in a normal browser. Never loaded inside the Tauri app.

import { mockConvertFileSrc, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { Glossary, Meta, Settings, Transcript, Word } from "./lib/api";

const TEXT = [
  [0, "So today we continue with the ninth chapter of the Bodhicharyavatara, the chapter on wisdom. Shantideva begins by saying that all these branches of practice were taught by the Buddha for the sake of wisdom."],
  [0, "This is a very important point. Generosity, discipline, patience, diligence and concentration are all said to be like the blind, and wisdom is like the one who has eyes."],
  [1, "Rinpoche, could you say more about how the Madhyamaka view relates to the Chittamatra position on the alaya consciousness?"],
  [0, "Yes. In the Chittamatra system, the alaya is the basis of all the habitual tendencies. Chandrakirti refutes this in the Madhyamakavatara. From the Prasangika point of view, there is no need to posit such a basis, because karma and its result can be explained conventionally without anything truly existent."],
  [2, "Thank you."],
  [0, "And this is what Nagarjuna also says in the root verses on the middle way. Samsara and nirvana are not different in their ultimate nature."],
] as const;

function sample(): Transcript {
  let t = 3.2;
  const paragraphs = TEXT.map(([speaker, text]) => {
    const start = t;
    const words: Word[] = text.split(" ").map((w) => {
      const d = 0.18 + w.length * 0.045;
      const word: Word = { text: w, start: t, end: t + d, prob: 0.9 };
      if (/^Shantideva|^Chittamatra|^Chandrakirti|^Nagarjuna|^Madhyamaka|^Samsara|^nirvana/.test(w)) {
        word.heard = w;
        word.text = w
          .replace("Shantideva", "Śāntideva")
          .replace("Chittamatra", "Cittamātra")
          .replace("Chandrakirti", "Candrakīrti")
          .replace("Nagarjuna", "Nāgārjuna")
          .replace("Samsara", "Saṃsāra")
          .replace("nirvana", "nirvāṇa");
      }
      t += d + 0.08;
      return word;
    });
    t += 1.2;
    return { speaker, start, words };
  });
  return { language: "en", duration: t, speakers: 3, paragraphs };
}

const now = Date.now();
const transcripts: Meta[] = [
  {
    id: "running",
    title: "KPS — Questions et réponses",
    audioPath: "/x/225 Questions.mp3",
    createdAt: now - 60_000,
    status: "running",
    options: { language: null, speakers: null, quality: "accurate", useGlossary: true },
    speakerNames: [],
  },
  {
    id: "done",
    title: "Shantideva's Ninth Chapter — Verse 151-154",
    audioPath: "/x/242 Verse 151-154.mp3",
    createdAt: now - 3600_000 * 26,
    status: "done",
    duration: 1512,
    language: "en",
    options: { language: null, speakers: null, quality: "accurate", useGlossary: true },
    speakerNames: ["Khenpo Pema Sherab", "Wulstan Fletcher"],
  },
  {
    id: "failed",
    title: "Enseignement du matin",
    audioPath: "/x/matin.m4a",
    createdAt: now - 3600_000 * 24 * 40,
    status: "failed",
    error: "interrupted",
    options: { language: "fr", speakers: 1, quality: "fast", useGlossary: true },
    speakerNames: [],
  },
];

let settings: Settings = {
  quality: "accurate",
  language: null,
  skipSeconds: 3,
  shortcutPlayPause: "Control+Alt+Space",
  shortcutBack: "Control+Alt+Left",
  shortcutForward: "Control+Alt+Right",
  clickToSeek: true,
  uiLanguage: new URLSearchParams(location.search).get("lang"),
};
let glossary: Glossary = {
  terms: ["Rinpoche", "saṃsāra", "Mipham", "Mahāyāna", "Madhyamaka", "Śāntideva", "nirvāṇa", "Nāgārjuna", "Candrakīrti", "Cittamātra"],
  usage: { Rinpoche: 41, "saṃsāra": 12, "Śāntideva": 9 },
};
const setup = new URLSearchParams(location.search).has("setup");
if (new URLSearchParams(location.search).has("noglossary")) glossary = { terms: [], usage: {} };

mockWindows("main");
mockIPC((cmd, args) => {
  const a = args as Record<string, unknown>;
  switch (cmd) {
    case "app_info":
      return { installed: { accurate: !setup, fast: false, speakers: !setup }, settings, locale: "fr-FR" };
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
    case "plugin:event|listen":
      return Math.floor(Math.random() * 1e6);
    default:
      return null;
  }
}, { shouldMockEvents: true });
mockConvertFileSrc("macos");


// Simulate a running job's progress events.
import("@tauri-apps/api/event").then(({ emit }) => {
  const words = sample().paragraphs.flatMap((p) => p.words);
  let i = 0;
  emit("job", { id: "running", event: { kind: "stage", stage: "transcribing" } });
  emit("job", { id: "running", event: { kind: "language", language: "en" } });
  setInterval(() => {
    i = (i + 4) % words.length;
    emit("job", { id: "running", event: { kind: "words", words: words.slice(i, i + 4) } });
    emit("job", { id: "running", event: { kind: "progress", fraction: Math.min(0.97, 0.05 + i / words.length / 2) } });
  }, 400);
});
