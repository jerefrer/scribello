// Typed wrappers around the Rust commands and events (src-tauri/src/lib.rs).

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Quality = "accurate" | "fast";
/** "recording": a call being recorded. A call entry is "done" once recorded, even before it is transcribed. */
export type Status = "queued" | "running" | "recording" | "done" | "failed" | "cancelled";
/** "call": a recorded call, whose audio lives in the entry's own folder. */
export type Source = "file" | "call";

export interface Word {
  text: string;
  start: number;
  end: number;
  prob: number;
  heard?: string;
}

export interface Paragraph {
  speaker: number;
  start: number;
  words: Word[];
  /** Set on a passage left untranscribed (singing, music, unknown language): where it ends. */
  skippedUntil?: number;
}

export interface Transcript {
  language: string;
  duration: number;
  speakers: number;
  paragraphs: Paragraph[];
}

export interface JobOptions {
  /** Languages spoken; empty means any. */
  languages: string[];
  speakers: number | null;
  quality: Quality;
  useGlossary: boolean;
}

export interface Meta {
  id: string;
  title: string;
  audioPath: string;
  createdAt: number;
  status: Status;
  error?: string | null;
  options: JobOptions;
  duration?: number | null;
  language?: string | null;
  speakerNames: string[];
  source: Source;
}

export interface Settings {
  quality: Quality;
  languages: string[];
  /** People speaking, as last chosen; null estimates it. */
  speakers: number | null;
  skipSeconds: number;
  shortcutPlayPause: string;
  shortcutBack: string;
  shortcutForward: string;
  clickToSeek: boolean;
  uiLanguage: string | null;
  autoUpdate: boolean;
  calls: CallSettings;
}

export type CaptionShape = "bar" | "panel";

/** A window's position and size, in logical pixels. */
export interface WindowRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** The choices of the "record a call" sheet and the captions window, as last made. */
export interface CallSettings {
  recordMic: boolean;
  /** Null uses the default microphone. */
  micId: string | null;
  captions: boolean;
  /** Null turns translation off. */
  translateTo: string | null;
  shape: CaptionShape;
  textSize: number;
  showTranslation: boolean;
  window: WindowRect | null;
}

export interface AppInfo {
  installed: { accurate: boolean; fast: boolean; speakers: boolean };
  settings: Settings;
  locale: string | null;
}

export interface Glossary {
  terms: string[];
  usage: Record<string, number>;
}

export interface TranscriptData {
  meta: Meta;
  result: Transcript | null;
  doc: unknown | null;
  audioExists: boolean;
}

/** A transcript whose text contains the searched words, with the first match in context. */
export interface SearchHit {
  id: string;
  before: string;
  matched: string;
  after: string;
}

export type Stage = "loadingModel" | "readingAudio" | "transcribing" | "findingSpeakers";

export type JobEvent =
  | { kind: "stage"; stage: Stage }
  | { kind: "progress"; fraction: number }
  | { kind: "duration"; seconds: number }
  | { kind: "language"; language: string }
  | { kind: "words"; words: Word[] };

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  listTranscripts: () => invoke<Meta[]>("list_transcripts"),
  getTranscript: (id: string) => invoke<TranscriptData>("get_transcript", { id }),
  startTranscription: (path: string, options: JobOptions) =>
    invoke<Meta>("start_transcription", { path, options }),
  cancelTranscription: (id: string) => invoke<void>("cancel_transcription", { id }),
  retryTranscription: (id: string) => invoke<Meta>("retry_transcription", { id }),
  deleteTranscript: (id: string) => invoke<void>("delete_transcript", { id }),
  updateMeta: (
    id: string,
    patch: { title?: string; speakerNames?: string[]; audioPath?: string },
  ) => invoke<Meta>("update_meta", { id, ...patch }),
  saveDoc: (id: string, doc: unknown) => invoke<void>("save_doc", { id, doc }),
  /** A call's live captions, until a full transcription replaces them. */
  getDraft: (id: string) => invoke<Transcript | null>("get_draft", { id }),
  searchTranscripts: (query: string) => invoke<SearchHit[]>("search_transcripts", { query }),
  getGlossary: () => invoke<Glossary>("get_glossary"),
  setGlossary: (terms: string[]) => invoke<Glossary>("set_glossary", { terms }),
  exampleGlossary: () => invoke<string[]>("example_glossary"),
  setSettings: (settings: Settings) => invoke<void>("set_settings", { settings }),
  downloadModels: (quality: Quality) => invoke<void>("download_models", { quality }),
  cancelDownload: () => invoke<void>("cancel_download"),
  initialFiles: () => invoke<string[]>("initial_files"),
  writeFile: (path: string, bytes: Uint8Array) =>
    invoke<void>("write_file", { path, bytes: Array.from(bytes) }),
};

export const events = {
  onJob: (cb: (id: string, e: JobEvent) => void): Promise<UnlistenFn> =>
    listen<{ id: string; event: JobEvent }>("job", (e) => cb(e.payload.id, e.payload.event)),
  onJobStatus: (cb: (m: Meta) => void): Promise<UnlistenFn> =>
    listen<Meta>("job-status", (e) => cb(e.payload)),
  onDownload: (cb: (p: { received: number; total: number }) => void): Promise<UnlistenFn> =>
    listen<{ received: number; total: number }>("download", (e) => cb(e.payload)),
};

export const AUDIO_EXTENSIONS = [
  "mp3", "m4a", "wav", "aac", "flac", "ogg", "oga", "opus", "mp4", "mov", "aiff", "aif", "caf", "webm",
];
