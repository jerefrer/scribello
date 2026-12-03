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

/** Whether this machine can record a call. */
export type Support = { kind: "ready" } | { kind: "unsupported"; reason: string };

export interface MicInfo {
  id: string;
  name: string;
  isDefault: boolean;
}

/** A language live captions can be translated into, and its model. */
export interface TranslationTarget {
  code: string;
  /** English name; the interface shows its own. */
  name: string;
  installed: boolean;
  /** Download size, in bytes. */
  size: number;
}

/** What the "record a call" sheet sends. */
export interface CallOptions {
  recordMic: boolean;
  /** Null uses the default microphone. */
  micId: string | null;
  captions: boolean;
  /** Language spoken in the call; null detects it. */
  language: string | null;
  translateTo: string | null;
}

/** One line of live captions: a partial may still change, a final is the utterance's last word. */
export interface Caption {
  utterance: number;
  /** Seconds from the start of the recording. */
  start: number;
  end: number;
  /** A final with empty text clears the partial line of its utterance. */
  text: string;
  language: string;
  isFinal: boolean;
}

/** A final caption translated into `target`. */
export interface CaptionTranslation {
  utterance: number;
  text: string;
  target: string;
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
  /** Queues the full transcription of an entry already in the library (a recorded call). */
  transcribeEntry: (id: string, options: JobOptions) => invoke<Meta>("transcribe_entry", { id, options }),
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
  /** Saves every setting but `calls`, which only changes through `setCallSettings`. */
  setSettings: (settings: Settings) => invoke<void>("set_settings", { settings }),
  /** Changes only the call settings named in `patch`; returns them as saved. */
  setCallSettings: (patch: Partial<CallSettings>) => invoke<CallSettings>("set_call_settings", { patch }),
  downloadModels: (quality: Quality) => invoke<void>("download_models", { quality }),
  /** Also cancels a translation model download. */
  cancelDownload: () => invoke<void>("cancel_download"),
  translationTargets: () => invoke<TranslationTarget[]>("translation_targets"),
  /** Reports progress with the same `download` event as `downloadModels`. */
  downloadTranslation: (code: string) => invoke<void>("download_translation", { code }),
  deleteTranslation: (code: string) => invoke<void>("delete_translation", { code }),
  initialFiles: () => invoke<string[]>("initial_files"),
  writeFile: (path: string, bytes: Uint8Array) =>
    invoke<void>("write_file", { path, bytes: Array.from(bytes) }),
  callSupport: () => invoke<Support>("call_support"),
  callMicrophones: () => invoke<MicInfo[]>("call_microphones"),
  /** Creates the entry, with status "recording". */
  startCall: (options: CallOptions) => invoke<Meta>("start_call", { options }),
  /** Finishes the recording; the entry becomes "done" (recorded, not yet transcribed). */
  stopCall: () => invoke<Meta>("stop_call"),
  /** Copies a call's audio to `to`; the entry keeps its own. */
  saveCallAudio: (id: string, to: string) => invoke<void>("save_call_audio", { id, to }),
};

export const events = {
  onJob: (cb: (id: string, e: JobEvent) => void): Promise<UnlistenFn> =>
    listen<{ id: string; event: JobEvent }>("job", (e) => cb(e.payload.id, e.payload.event)),
  onJobStatus: (cb: (m: Meta) => void): Promise<UnlistenFn> =>
    listen<Meta>("job-status", (e) => cb(e.payload)),
  onDownload: (cb: (p: { received: number; total: number }) => void): Promise<UnlistenFn> =>
    listen<{ received: number; total: number }>("download", (e) => cb(e.payload)),
  /** The call settings, each time a window changes them. */
  onCallSettings: (cb: (calls: CallSettings) => void): Promise<UnlistenFn> =>
    listen<CallSettings>("call-settings", (e) => cb(e.payload)),
  /** Each second while a call is recorded: seconds since it started. */
  onCallTick: (cb: (id: string, elapsed: number) => void): Promise<UnlistenFn> =>
    listen<{ id: string; elapsed: number }>("call-tick", (e) => cb(e.payload.id, e.payload.elapsed)),
  /** Quit, or closing the main window, while a call is recorded: the main window asks first. */
  onQuitRequested: (cb: () => void): Promise<UnlistenFn> => listen("quit-requested", () => cb()),
  onCaption: (cb: (c: Caption) => void): Promise<UnlistenFn> => listen<Caption>("caption", (e) => cb(e.payload)),
  onCaptionTranslation: (cb: (t: CaptionTranslation) => void): Promise<UnlistenFn> =>
    listen<CaptionTranslation>("caption-translation", (e) => cb(e.payload)),
};

export const AUDIO_EXTENSIONS = [
  "mp3", "m4a", "wav", "aac", "flac", "ogg", "oga", "opus", "mp4", "mov", "aiff", "aif", "caf", "webm",
];
