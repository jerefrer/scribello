import { open, save } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AlertCircle, AudioLines, Download, Keyboard, MoreHorizontal, RotateCcw, Search, Trash2, X } from "lucide-react";
import type { JSONContent } from "@tiptap/core";
import { api, AUDIO_EXTENSIONS, type Meta, type Transcript, type TranscriptData } from "../lib/api";
import { docToExport, transcriptToDoc } from "../lib/doc";
import { clock, humanDuration } from "../lib/format";
import { useI18n, type Key } from "../lib/i18n";
import { uiLog } from "../lib/log";
import { useApp, type LiveJob } from "../state";
import { ExportDialog } from "../editor/ExportDialog";
import { FindBar } from "../editor/FindBar";
import { ShortcutsHelp } from "../editor/ShortcutsHelp";
import { MOD } from "../lib/shortcuts";
import { PlayerBar } from "../editor/PlayerBar";
import { VideoPanel } from "../editor/VideoPanel";
import { readFlag, writeFlag } from "../lib/storedFlag";
import { TranscriptEditor, type EditorHandle } from "../editor/TranscriptEditor";
import { useGlobalShortcuts } from "../editor/useGlobalShortcuts";
import { useMediaKeys } from "../editor/mediaSession";
import { usePlayer } from "../editor/usePlayer";
import { Button, Modal, Popover, ProgressBar } from "./ui";
import { RecordingView } from "./CallRecording";

export function TranscriptView({ id, find }: { id: string; find?: string }) {
  const { transcripts, live } = useApp();
  const meta = transcripts.find((m) => m.id === id);
  if (!meta) return null;
  switch (meta.status) {
    case "done":
      return <DoneView meta={meta} find={find} />;
    case "running":
    case "queued":
      return <ProgressView meta={meta} job={live[id]} />;
    case "recording":
      return <RecordingView meta={meta} />;
    default:
      return <StoppedView meta={meta} />;
  }
}

function TopBar({ meta, children, editableTitle = false }: { meta: Meta; children?: React.ReactNode; editableTitle?: boolean }) {
  const { updateMeta } = useApp();
  const [title, setTitle] = useState(meta.title);
  useEffect(() => setTitle(meta.title), [meta.title]);
  const commit = async () => {
    const next = title.trim();
    if (!next || next === meta.title) return setTitle(meta.title);
    updateMeta(await api.updateMeta(meta.id, { title: next }));
  };
  return (
    <div className="flex h-[52px] flex-none items-center gap-3 border-b border-line px-6" data-tauri-drag-region="deep">
      {editableTitle ? (
        <input
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
          className="min-w-0 flex-1 rounded-md bg-transparent px-1.5 py-1 text-[14.5px] font-medium text-ink outline-none hover:bg-sunk focus:bg-panel focus:ring-1 focus:ring-line-strong"
        />
      ) : (
        <div className="min-w-0 flex-1 truncate px-1.5 text-[14.5px] font-medium">{meta.title}</div>
      )}
      <div className="flex items-center gap-1.5">
        {children}
      </div>
    </div>
  );
}

// ---------- In progress ----------

function ProgressView({ meta, job }: { meta: Meta; job?: LiveJob }) {
  const { t, lang } = useI18n();
  const previewRef = useRef<HTMLDivElement>(null);
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const i = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(i);
  }, []);
  useEffect(() => {
    const el = previewRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [job?.words.length]);

  const fraction = job?.fraction ?? 0;
  // Loading the model and telling voices apart report no progress: show motion so they do not look stuck.
  const indeterminate = !job || job.stage === "loadingModel" || job.stage === "findingSpeakers" || fraction === 0;
  let remaining: string | null = null;
  if (job?.transcribingSince && fraction - job.fractionAtTranscribing > 0.03) {
    const elapsed = (now - job.transcribingSince) / 1000;
    const rate = (fraction - job.fractionAtTranscribing) / elapsed;
    const left = (1 - fraction) / rate;
    remaining = left < 60 ? t("progress.remaining", { time: "1 min" }) : t("progress.remaining", { time: humanDuration(left) });
  }

  return (
    <div className="flex h-full flex-col">
      <TopBar meta={meta}>
        <Button size="sm" variant="ghost" onClick={() => api.cancelTranscription(meta.id)}>
          <X size={14} />
          {t("progress.cancel")}
        </Button>
      </TopBar>
      <div className="flex min-h-0 flex-1 flex-col items-center overflow-hidden px-10 pt-14">
        <div className="fade-in w-full max-w-[640px]">
          {meta.status === "queued" ? (
            <p className="text-center text-ink-soft">{t("progress.queued")}</p>
          ) : (
            <>
              <div className="flex items-baseline justify-between">
                <h2 className="font-serif text-[22px] font-medium tracking-tight">
                  {t(`progress.${job?.stage ?? "loadingModel"}` as Key)}
                </h2>
                {!indeterminate && <span className="text-[15px] tabular-nums text-ink-soft">{Math.floor(fraction * 100)} %</span>}
              </div>
              <ProgressBar value={indeterminate ? null : fraction} className="mt-3 h-2" />
              <div className="mt-2.5 flex justify-between text-[13px] text-muted">
                <span>{remaining ?? (job?.stage === "transcribing" ? t("progress.estimating") : "")}</span>
                <span>
                  {job && job.languages.length > 0
                    ? t(job.languages.length > 1 ? "progress.languages" : "progress.language", {
                        language: job.languages.map((l) => languageName(l, lang)).join(", "),
                      })
                    : ""}
                </span>
              </div>
            </>
          )}
        </div>
        {job && job.words.length > 0 && (
          <div className="relative mt-10 min-h-0 w-full max-w-[640px] flex-1">
            <div className="mb-2 text-[11.5px] font-semibold uppercase tracking-wide text-muted">{t("progress.preview")}</div>
            <div ref={previewRef} className="scroll h-full overflow-y-auto pb-24 font-serif text-[16px] leading-[1.75] text-ink-soft">
              {job.words.map((w, i) => (
                <span key={i} className={w.heard ? "underline decoration-accent decoration-dotted underline-offset-4" : ""}>
                  {w.text}{" "}
                </span>
              ))}
            </div>
            <div className="pointer-events-none absolute inset-x-0 bottom-0 h-20 bg-gradient-to-t from-paper to-transparent" />
          </div>
        )}
      </div>
    </div>
  );
}

function languageName(code: string, lang: string) {
  try {
    const name = new Intl.DisplayNames([lang], { type: "language" }).of(code);
    return name ? name.charAt(0).toUpperCase() + name.slice(1) : code;
  } catch {
    return code;
  }
}

// ---------- Failed / cancelled ----------

function StoppedView({ meta }: { meta: Meta }) {
  const { t } = useI18n();
  const { updateMeta } = useApp();
  const [details, setDetails] = useState(false);
  const interrupted = meta.error === "interrupted";
  return (
    <div className="flex h-full flex-col">
      <TopBar meta={meta}>
        <DeleteButton meta={meta} />
      </TopBar>
      <div className="flex flex-1 items-start justify-center px-10 pt-20">
        <div className="fade-in w-full max-w-[520px] rounded-[18px] bg-panel p-8 shadow-[var(--shadow-card)]">
          <div className="flex items-center gap-3">
            {meta.status === "failed" && <AlertCircle size={22} className="text-danger" />}
            <h2 className="font-serif text-[21px] font-medium tracking-tight">
              {meta.status === "cancelled" ? t("cancelled.title") : t("failed.title")}
            </h2>
          </div>
          {interrupted && <p className="mt-3 text-[14px] text-ink-soft">{t("failed.interrupted")}</p>}
          {meta.status === "failed" && !interrupted && meta.error && (
            <div className="mt-4">
              <button className="text-[13px] font-medium text-ink-soft hover:text-ink" onClick={() => setDetails(!details)}>
                {t("failed.details")}
              </button>
              {details && <pre className="mt-2 whitespace-pre-wrap rounded-lg bg-sunk p-3 text-xs text-ink-soft">{meta.error}</pre>}
            </div>
          )}
          <Button variant="primary" className="mt-6" onClick={async () => updateMeta(await api.retryTranscription(meta.id))}>
            <RotateCcw size={15} />
            {/* Queues a transcription: for a call, of what was recorded. */}
            {t(meta.source === "call" ? "failed.transcribeCall" : "failed.retry")}
          </Button>
        </div>
      </div>
    </div>
  );
}

function DeleteButton({ meta }: { meta: Meta }) {
  const { t } = useI18n();
  const [confirm, setConfirm] = useState(false);
  return (
    <>
      <Button size="sm" variant="ghost" onClick={() => setConfirm(true)}>
        <Trash2 size={14} />
        {t("delete")}
      </Button>
      <DeleteDialog meta={meta} open={confirm} onClose={() => setConfirm(false)} />
    </>
  );
}

function DeleteDialog({ meta, open, onClose }: { meta: Meta; open: boolean; onClose: () => void }) {
  const { t } = useI18n();
  const { removeTranscript } = useApp();
  const [error, setError] = useState<string | null>(null);
  return (
    <Modal open={open} onClose={onClose} width={400}>
      <div className="p-6">
        <p className="text-[14.5px] leading-relaxed">{t("delete.confirm", { title: meta.title })}</p>
        {/* A call's audio lives in its own entry, unlike an imported file's. */}
        {meta.source === "call" && <p className="mt-2 text-[14.5px] leading-relaxed">{t("delete.callAudio")}</p>}
        {/* The backend refuses while the entry is being recorded, for one. */}
        {error && <p className="mt-3 text-[13px] text-danger">{t("delete.failed", { error })}</p>}
        <div className="mt-6 flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>
            {t("delete.no")}
          </Button>
          <Button
            variant="danger"
            onClick={async () => {
              try {
                await api.deleteTranscript(meta.id);
                removeTranscript(meta.id);
              } catch (e) {
                setError(String(e));
              }
            }}
          >
            {t("delete.yes")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

// ---------- Recorded call ----------

/** "Save the audio as…" for a call entry: a save dialog, then a copy of its audio. */
function useSaveCallAudio(meta: Meta) {
  const { t } = useI18n();
  const [error, setError] = useState<string | null>(null);
  const run = async () => {
    setError(null);
    try {
      const to = await save({ defaultPath: `${meta.title}.wav`, filters: [{ name: "WAV", extensions: ["wav"] }] });
      if (to) await api.saveCallAudio(meta.id, to);
    } catch (e) {
      uiLog.error(`could not save the call audio: ${String(e)}`);
      setError(t("call.saveAudioFailed", { error: String(e) }));
    }
  };
  return { run, error };
}

/**
 * A recorded call that is not transcribed yet: its live draft, read-only, or only its audio.
 * The draft is never written to doc.json, which would win over the full transcript in the editor.
 */
function CallDraftView({ meta, data }: { meta: Meta; data: TranscriptData }) {
  const { t } = useI18n();
  const { info, setPendingCall } = useApp();
  const settings = info?.settings;
  const player = usePlayer(data.audioExists ? meta.audioPath : null);
  useGlobalShortcuts(player, settings);
  useMediaKeys(player, settings?.skipSeconds);
  const [draft, setDraft] = useState<Transcript | null>(null);
  useEffect(() => {
    api.getDraft(meta.id).then(setDraft, (e: unknown) => uiLog.error(`could not read the draft: ${String(e)}`));
  }, [meta.id]);
  const saveAudio = useSaveCallAudio(meta);
  const transcribe = () => setPendingCall({ entry: meta, languages: [], hint: false });
  const hasDraft = !!draft && draft.paragraphs.length > 0;

  return (
    <div className="relative flex h-full flex-col">
      <TopBar meta={meta}>
        <span className="mr-2 text-xs text-muted">{meta.duration ? clock(meta.duration) : ""}</span>
        <Button size="sm" variant="secondary" onClick={saveAudio.run}>
          <AudioLines size={14} />
          {t("call.saveAudio")}
        </Button>
        <DeleteButton meta={meta} />
      </TopBar>
      {saveAudio.error && <p className="flex-none bg-danger-soft px-6 py-2 text-[13px] text-danger">{saveAudio.error}</p>}
      <div className="flex flex-none items-center justify-between gap-4 border-b border-line bg-accent-soft/50 px-6 py-2.5">
        <div className="min-w-0 text-[13px] text-ink-soft">
          <span className="font-semibold text-ink">{hasDraft ? t("draft.banner") : t("recorded.title")}</span>
          {" · "}
          {hasDraft ? t("draft.hint") : t("recorded.body")}
        </div>
        <Button size="sm" variant="primary" onClick={transcribe}>
          {t("draft.transcribe")}
        </Button>
      </div>
      <div className="scroll min-h-0 flex-1 overflow-y-auto">
        {hasDraft && (
          <div className="mx-auto max-w-[720px] px-10 pt-10 font-serif text-[16px] leading-[1.75] text-ink-soft">
            {draft.paragraphs.map((p, i) => (
              <p key={i} className="mb-4">
                {p.skippedUntil != null ? t("doc.skipped", { duration: humanDuration(p.skippedUntil - p.start) }) : p.words.map((w) => w.text).join(" ")}
              </p>
            ))}
          </div>
        )}
      </div>
      {data.audioExists && (
        <PlayerBar player={player} settings={settings} fallbackDuration={meta.duration ?? 0} videoShown={false} onToggleVideo={() => {}} />
      )}
    </div>
  );
}

// ---------- Done: editor ----------

function DoneView({ meta, find }: { meta: Meta; find?: string }) {
  const [data, setData] = useState<TranscriptData | null>(null);
  useEffect(() => {
    api.getTranscript(meta.id).then(setData);
  }, [meta.id]);
  if (!data) return <TopBar meta={meta} />;
  // A recorded call has no text until it is transcribed in full: only its live draft, if it had captions.
  if (meta.source === "call" && !data.result && !data.doc) return <CallDraftView meta={meta} data={data} />;
  return <EditorView meta={meta} data={data} find={find} onRelocated={() => api.getTranscript(meta.id).then(setData)} />;
}

function EditorView({ meta, data, find, onRelocated }: { meta: Meta; data: TranscriptData; find?: string; onRelocated: () => void }) {
  const { t } = useI18n();
  const { info, updateMeta } = useApp();
  const settings = info?.settings;
  const player = usePlayer(data.audioExists ? meta.audioPath : null);
  useGlobalShortcuts(player, settings);
  useMediaKeys(player, settings?.skipSeconds);
  const [videoShown, setVideoShown] = useState(() => readFlag("showVideo"));
  const showVideo = (on: boolean) => {
    setVideoShown(on);
    writeFlag("showVideo", on);
  };
  const editorRef = useRef<EditorHandle>(null);
  const [exporting, setExporting] = useState(false);
  const [menu, setMenu] = useState<DOMRect | null>(null);
  const [help, setHelp] = useState<DOMRect | null>(null);
  const [deleting, setDeleting] = useState(false);
  const saveAudio = useSaveCallAudio(meta);
  const [finding, setFinding] = useState(!!find);
  // The editor instance exists only after the first render; re-render once it does so the find bar can mount.
  const [, setEditorReady] = useState(false);
  useEffect(() => setEditorReady(true), []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        setFinding(true);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const initial = useMemo<JSONContent>(
    () => (data.doc as JSONContent | null) ?? (data.result ? transcriptToDoc(data.result, (seconds) => t("doc.skipped", { duration: humanDuration(seconds) })) : { type: "doc", content: [{ type: "paragraph" }] }),
    [data],
  );

  const onSave = useCallback((doc: JSONContent) => api.saveDoc(meta.id, doc), [meta.id]);
  const onSpeakerNames = useCallback(
    async (names: string[]) => {
      updateMeta({ ...meta, speakerNames: names });
      updateMeta(await api.updateMeta(meta.id, { speakerNames: names }));
    },
    [meta, updateMeta],
  );

  const buildExport = () => {
    editorRef.current?.flush();
    const doc = editorRef.current?.editor?.getJSON() ?? initial;
    return docToExport(doc, meta.title, meta.duration ?? null, meta.speakerNames, (n) => t("editor.speaker", { n }));
  };

  const locate = async () => {
    const picked = await open({ multiple: false, filters: [{ name: "Audio", extensions: AUDIO_EXTENSIONS }] });
    if (typeof picked === "string") {
      updateMeta(await api.updateMeta(meta.id, { audioPath: picked }));
      onRelocated();
    }
  };

  return (
    <div className="relative flex h-full flex-col">
      <TopBar meta={meta} editableTitle>
        <span className="mr-2 text-xs text-muted">{meta.duration ? clock(meta.duration) : ""}</span>
        <button
          onClick={(e) => setHelp((e.currentTarget as HTMLElement).getBoundingClientRect())}
          title={t("editor.shortcuts")}
          aria-label={t("editor.shortcuts")}
          className="flex h-7 w-7 items-center justify-center rounded-md text-ink-soft hover:bg-sunk"
        >
          <Keyboard size={16} />
        </button>
        <button
          onClick={() => setFinding(true)}
          title={`${t("editor.find")} (${MOD}F)`}
          aria-label={t("editor.find")}
          className="flex h-7 w-7 items-center justify-center rounded-md text-ink-soft hover:bg-sunk"
        >
          <Search size={15} />
        </button>
        <Button size="sm" variant="secondary" onClick={() => setExporting(true)}>
          <Download size={14} />
          {t("editor.export")}
        </Button>
        <button
          onClick={(e) => setMenu((e.currentTarget as HTMLElement).getBoundingClientRect())}
          title={t("editor.more")}
          aria-label={t("editor.more")}
          className="flex h-7 w-7 items-center justify-center rounded-md text-ink-soft hover:bg-sunk"
        >
          <MoreHorizontal size={17} />
        </button>
      </TopBar>
      {saveAudio.error && <p className="flex-none bg-danger-soft px-6 py-2 text-[13px] text-danger">{saveAudio.error}</p>}
      {finding && editorRef.current?.editor && <FindBar editor={editorRef.current.editor} initialQuery={find} onClose={() => setFinding(false)} />}
      {!data.audioExists && (
        <div className="flex flex-none items-center justify-center gap-3 border-b border-line bg-accent-soft/50 px-6 py-2 text-[13px] text-ink-soft">
          {t("editor.audioMissing")}
          <Button size="sm" variant="secondary" onClick={locate}>
            {t("editor.locate")}
          </Button>
        </div>
      )}
      <div className="scroll min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto max-w-[720px] px-10 pt-10">
          <TranscriptEditor
            ref={editorRef}
            initial={initial}
            player={player}
            speakerNames={meta.speakerNames}
            onSpeakerNames={onSpeakerNames}
            onSave={onSave}
            clickToSeek={settings?.clickToSeek ?? true}
          />
        </div>
      </div>
      {data.audioExists && player.hasVideo && <VideoPanel player={player} open={videoShown} onClose={() => showVideo(false)} />}
      {data.audioExists && (
        <PlayerBar
          player={player}
          settings={settings}
          fallbackDuration={meta.duration ?? 0}
          videoShown={videoShown}
          onToggleVideo={() => showVideo(!videoShown)}
        />
      )}
      <ExportDialog open={exporting} onClose={() => setExporting(false)} build={buildExport} />
      {menu && (
        <Popover anchor={new DOMRect(menu.right - 200, menu.top, 200, menu.height)} onClose={() => setMenu(null)} width={200}>
          {meta.source === "call" && (
            <button
              onClick={() => {
                setMenu(null);
                saveAudio.run();
              }}
              className="flex h-8 w-full items-center gap-2.5 rounded-md px-2 text-[13.5px] hover:bg-sunk"
            >
              <AudioLines size={15} />
              {t("call.saveAudio")}
            </button>
          )}
          <button
            onClick={() => {
              setMenu(null);
              setDeleting(true);
            }}
            className="flex h-8 w-full items-center gap-2.5 rounded-md px-2 text-[13.5px] text-danger hover:bg-danger-soft"
          >
            <Trash2 size={15} />
            {t("delete")}…
          </button>
        </Popover>
      )}
      <DeleteDialog meta={meta} open={deleting} onClose={() => setDeleting(false)} />
      {help && settings && <ShortcutsHelp anchor={help} settings={settings} onClose={() => setHelp(null)} />}
    </div>
  );
}
