// App-wide state: the library, live job progress, model downloads, navigation.

import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, events, type AppInfo, type CallOptions, type CallSettings, type JobOptions, type Meta, type Quality, type Settings, type Stage, type Support, type Word } from "./lib/api";
import { uiLog } from "./lib/log";

export type View =
  | { kind: "home" }
  /** `find` opens the transcript with the find bar showing these words. */
  | { kind: "transcript"; id: string; find?: string }
  | { kind: "glossary" }
  | { kind: "settings" };

/** `list` with `language` added at the end if it is not there yet. */
export function withLanguage(list: string[], language: string): string[] {
  return list.includes(language) ? list : [...list, language];
}

export interface LiveJob {
  stage: Stage;
  fraction: number;
  words: Word[];
  startedAt: number;
  /** When transcription proper began, for the time-left estimate. */
  transcribingSince: number | null;
  fractionAtTranscribing: number;
  /** Languages detected so far, in order of first appearance. */
  languages: string[];
}

export interface Download {
  quality: Quality;
  received: number;
  total: number;
  error: string | null;
  active: boolean;
}

/** A translation model download, from the "record a call" sheet. */
export interface TranslationDownload {
  code: string;
  received: number;
  total: number;
  error: string | null;
  active: boolean;
}

/** A recorded call offered for full transcription. */
export interface PendingCall {
  entry: Meta;
  /** Languages chosen when the call started; empty means any. */
  languages: string[];
  /** Explain, right after a call, why a full transcription is worth it. */
  hint: boolean;
}

/** Why a call could not be recorded, to show the user. */
export interface CallFailure {
  message: string;
}

interface AppState {
  info: AppInfo | null;
  transcripts: Meta[];
  live: Record<string, LiveJob>;
  view: View;
  setView: (v: View) => void;
  pendingFiles: string[] | null;
  setPendingFiles: (f: string[] | null) => void;
  refresh: () => Promise<void>;
  submit: (paths: string[], options: JobOptions) => Promise<void>;
  /** Queues the full transcription of a recorded call, and opens it. */
  transcribeEntry: (id: string, options: JobOptions) => Promise<void>;
  updateMeta: (m: Meta) => void;
  removeTranscript: (id: string) => void;
  download: Download | null;
  startDownload: (q: Quality) => Promise<boolean>;
  /** Saves every setting but `calls` (see `saveCallSettings`). */
  saveSettings: (s: Settings) => Promise<void>;
  /** Changes only the call settings `patch` names. */
  saveCallSettings: (patch: Partial<CallSettings>) => Promise<void>;
  /** Whether this machine can record calls; null until known. */
  callSupport: Support | null;
  /** The entry being recorded, if any. */
  recording: Meta | null;
  recordSheetOpen: boolean;
  setRecordSheetOpen: (open: boolean) => void;
  /** Starts recording; throws the backend's message if it cannot. */
  startCall: (options: CallOptions, languages: string[]) => Promise<void>;
  /** False if the call could not be stopped; `callFailure` then says why. */
  stopCall: () => Promise<boolean>;
  pendingCall: PendingCall | null;
  setPendingCall: (p: PendingCall | null) => void;
  callFailure: CallFailure | null;
  setCallFailure: (f: CallFailure | null) => void;
  translationDownload: TranslationDownload | null;
  /** False if it failed, was cancelled, or another download is running. */
  startTranslationDownload: (code: string) => Promise<boolean>;
}

const Ctx = createContext<AppState | null>(null);

/** Live preview keeps the latest words only; the full text arrives when done. */
const PREVIEW_WORDS = 1500;

export function AppProvider({ children }: { children: ReactNode }) {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [transcripts, setTranscripts] = useState<Meta[]>([]);
  const [live, setLive] = useState<Record<string, LiveJob>>({});
  const [view, setView] = useState<View>({ kind: "home" });
  const [pendingFiles, setPendingFiles] = useState<string[] | null>(null);
  const [download, setDownload] = useState<Download | null>(null);
  const downloadRef = useRef(download);
  downloadRef.current = download;
  const [translationDownload, setTranslationDownload] = useState<TranslationDownload | null>(null);
  const translationDownloadRef = useRef(translationDownload);
  translationDownloadRef.current = translationDownload;
  const [callSupport, setCallSupport] = useState<Support | null>(null);
  const [recordSheetOpen, setRecordSheetOpen] = useState(false);
  const [pendingCall, setPendingCall] = useState<PendingCall | null>(null);
  const [callFailure, setCallFailure] = useState<CallFailure | null>(null);
  const transcriptsRef = useRef(transcripts);
  transcriptsRef.current = transcripts;
  /** Languages chosen in the sheet for the call being recorded. */
  const callLanguages = useRef<string[]>([]);

  const refresh = useCallback(async () => {
    const [i, list] = await Promise.all([api.appInfo(), api.listTranscripts()]);
    setInfo(i);
    setTranscripts(list);
  }, []);

  useEffect(() => {
    refresh();
    api.callSupport().then(setCallSupport, (e: unknown) => {
      uiLog.error(`call support unknown: ${String(e)}`);
      setCallSupport({ kind: "unsupported", reason: String(e) });
    });
    const subs = [
      events.onJobStatus((m) => {
        uiLog.info(`job ${m.id} status ${m.status}`);
        // A call just ended, from this window or the captions window.
        const before = transcriptsRef.current.find((x) => x.id === m.id);
        if (before?.status === "recording" && m.status === "done") {
          setPendingCall({ entry: m, languages: callLanguages.current, hint: true });
        } else if (before?.status === "recording" && m.status === "failed") {
          setCallFailure({ message: m.error ?? "" });
        }
        setTranscripts((list) => {
          const i = list.findIndex((x) => x.id === m.id);
          if (i < 0) return [m, ...list];
          const copy = list.slice();
          copy[i] = m;
          return copy;
        });
        if (m.status !== "running") {
          setLive((l) => {
            if (!(m.id in l)) return l;
            const { [m.id]: _, ...rest } = l;
            return rest;
          });
        }
      }),
      events.onJob((id, e) => {
        if (e.kind === "stage") uiLog.info(`job ${id} stage ${e.stage}`);
        setLive((l) => {
          const now = Date.now();
          const cur: LiveJob = l[id] ?? {
            stage: "loadingModel",
            fraction: 0,
            words: [],
            startedAt: now,
            transcribingSince: null,
            fractionAtTranscribing: 0,
            languages: [],
          };
          let next = cur;
          switch (e.kind) {
            case "stage":
              next = {
                ...cur,
                stage: e.stage,
                ...(e.stage === "transcribing" ? { transcribingSince: now, fractionAtTranscribing: cur.fraction } : {}),
              };
              break;
            case "progress":
              next = { ...cur, fraction: Math.max(cur.fraction, e.fraction) };
              break;
            case "language":
              next = { ...cur, languages: withLanguage(cur.languages, e.language) };
              break;
            case "words":
              next = { ...cur, words: cur.words.concat(e.words).slice(-PREVIEW_WORDS) };
              break;
            case "duration":
              return l;
          }
          return { ...l, [id]: next };
        });
      }),
      // The captions window changes them too: keep this copy current.
      events.onCallSettings((calls) => setInfo((i) => (i ? { ...i, settings: { ...i.settings, calls } } : i))),
      // One download at a time (see the starts below): the active one gets it.
      events.onDownload((p) => {
        setDownload((d) => (d?.active ? { ...d, received: p.received, total: p.total } : d));
        setTranslationDownload((d) => (d?.active ? { ...d, received: p.received, total: p.total } : d));
      }),
    ];
    return () => subs.forEach((s) => s.then((un) => un()));
  }, [refresh]);

  const startDownload = useCallback(
    async (quality: Quality) => {
      if (downloadRef.current?.active || translationDownloadRef.current?.active) return false;
      setDownload({ quality, received: 0, total: 0, error: null, active: true });
      try {
        await api.downloadModels(quality);
        setDownload(null);
        await refresh();
        return true;
      } catch (e) {
        const msg = String(e);
        setDownload((d) => (d ? { ...d, active: false, error: msg === "cancelled" ? null : msg } : d));
        if (msg === "cancelled") setDownload(null);
        return false;
      }
    },
    [refresh],
  );

  const startTranslationDownload = useCallback(async (code: string) => {
    // They share the backend's progress event and cancel switch.
    if (downloadRef.current?.active || translationDownloadRef.current?.active) return false;
    setTranslationDownload({ code, received: 0, total: 0, error: null, active: true });
    try {
      await api.downloadTranslation(code);
      setTranslationDownload(null);
      return true;
    } catch (e) {
      const msg = String(e);
      setTranslationDownload(msg === "cancelled" ? null : { code, received: 0, total: 0, error: msg, active: false });
      return false;
    }
  }, []);

  const startCall = useCallback(async (options: CallOptions, languages: string[]) => {
    callLanguages.current = languages;
    const m = await api.startCall(options);
    setTranscripts((list) => (list.some((x) => x.id === m.id) ? list : [m, ...list]));
  }, []);

  const stopCall = useCallback(async () => {
    try {
      // The entry's new status arrives as an event, which opens what follows.
      await api.stopCall();
      return true;
    } catch (e) {
      uiLog.error(`stop call failed: ${String(e)}`);
      setCallFailure({ message: String(e) });
      return false;
    }
  }, []);

  const recording = useMemo(() => transcripts.find((m) => m.status === "recording") ?? null, [transcripts]);

  const submit = useCallback(async (paths: string[], options: JobOptions) => {
    let first: Meta | null = null;
    for (const p of paths) {
      const m = await api.startTranscription(p, options);
      first ??= m;
      setTranscripts((list) => (list.some((x) => x.id === m.id) ? list : [m, ...list]));
    }
    if (first) setView({ kind: "transcript", id: first.id });
  }, []);

  const transcribeEntry = useCallback(async (id: string, options: JobOptions) => {
    const m = await api.transcribeEntry(id, options);
    setTranscripts((list) => list.map((x) => (x.id === m.id ? m : x)));
    setView({ kind: "transcript", id: m.id });
  }, []);

  const updateMeta = useCallback((m: Meta) => {
    setTranscripts((list) => list.map((x) => (x.id === m.id ? m : x)));
  }, []);

  const removeTranscript = useCallback((id: string) => {
    setTranscripts((list) => list.filter((x) => x.id !== id));
    setView({ kind: "home" });
  }, []);

  const saveSettings = useCallback(async (s: Settings) => {
    await api.setSettings(s);
    // `s.calls` may be stale: the backend kept its own, and so does this copy.
    setInfo((i) => (i ? { ...i, settings: { ...s, calls: i.settings.calls } } : i));
  }, []);

  const saveCallSettings = useCallback(async (patch: Partial<CallSettings>) => {
    const calls = await api.setCallSettings(patch);
    setInfo((i) => (i ? { ...i, settings: { ...i.settings, calls } } : i));
  }, []);

  const value = useMemo(
    () => ({
      info,
      transcripts,
      live,
      view,
      setView,
      pendingFiles,
      setPendingFiles,
      refresh,
      submit,
      transcribeEntry,
      updateMeta,
      removeTranscript,
      download,
      startDownload,
      saveSettings,
      saveCallSettings,
      callSupport,
      recording,
      recordSheetOpen,
      setRecordSheetOpen,
      startCall,
      stopCall,
      pendingCall,
      setPendingCall,
      callFailure,
      setCallFailure,
      translationDownload,
      startTranslationDownload,
    }),
    [
      info,
      transcripts,
      live,
      view,
      pendingFiles,
      refresh,
      submit,
      transcribeEntry,
      updateMeta,
      removeTranscript,
      download,
      startDownload,
      saveSettings,
      saveCallSettings,
      callSupport,
      recording,
      recordSheetOpen,
      startCall,
      stopCall,
      pendingCall,
      callFailure,
      translationDownload,
      startTranslationDownload,
    ],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useApp() {
  const v = useContext(Ctx);
  if (!v) throw new Error("useApp outside AppProvider");
  return v;
}
