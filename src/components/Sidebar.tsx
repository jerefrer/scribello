import { useEffect, useMemo, useState } from "react";
import { ArrowUpCircle, BookOpen, Phone, Plus, Search, Settings as Gear, X } from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import type { Meta, SearchHit, Support } from "../lib/api";
import { api, AUDIO_EXTENSIONS } from "../lib/api";
import { humanDuration, shortDate } from "../lib/format";
import { useI18n, type T } from "../lib/i18n";
import { useUpdater } from "../lib/updater";
import { useApp } from "../state";
import { RecordingRow } from "./CallRecording";
import { Ring } from "./ui";

export async function pickAudioFiles(): Promise<string[]> {
  const picked = await open({ multiple: true, filters: [{ name: "Audio", extensions: AUDIO_EXTENSIONS }] });
  if (!picked) return [];
  return Array.isArray(picked) ? picked : [picked];
}

/** Lowercase without diacritics, so "santideva" finds "Śāntideva". */
function fold(s: string) {
  return s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/** Titles match as you type; the text of every transcript is searched on the Rust side. */
function useLibrarySearch(transcripts: Meta[], query: string) {
  const [hits, setHits] = useState<SearchHit[]>([]);
  const q = query.trim();
  useEffect(() => {
    if (!q) return setHits([]);
    let stale = false;
    const timer = window.setTimeout(() => {
      api.searchTranscripts(q).then((h) => !stale && setHits(h));
    }, 150);
    return () => {
      stale = true;
      window.clearTimeout(timer);
    };
  }, [q]);
  return useMemo(() => {
    if (!q) return null;
    const byId = new Map(hits.map((h) => [h.id, h]));
    const f = fold(q);
    return transcripts
      .filter((m) => fold(m.title).includes(f) || byId.has(m.id))
      .map((meta) => ({ meta, hit: fold(meta.title).includes(f) ? undefined : byId.get(meta.id) }));
  }, [transcripts, hits, q]);
}

export function Sidebar() {
  const { transcripts, view, setView, info, setPendingFiles, recording } = useApp();
  const { t } = useI18n();
  const ready = !!info?.installed.accurate || !!info?.installed.fast;
  const [query, setQuery] = useState("");
  const results = useLibrarySearch(transcripts, query);

  const navItem = (active: boolean) =>
    `flex w-full items-center gap-2.5 rounded-lg px-2.5 h-9 text-[14px] transition-colors ${
      active ? "bg-[rgb(42_36_32/0.07)] text-ink font-medium" : "text-ink-soft hover:bg-[rgb(42_36_32/0.04)] hover:text-ink"
    }`;

  return (
    <aside className="flex w-[260px] flex-none flex-col border-r border-line bg-sidebar">
      <div className="drag h-[52px] flex-none" data-tauri-drag-region />
      <div className="flex gap-1.5 px-3">
        <button
          disabled={!ready}
          onClick={async () => {
            const files = await pickAudioFiles();
            if (files.length) setPendingFiles(files);
          }}
          className="flex h-9 min-w-0 flex-1 items-center justify-center gap-2 rounded-lg bg-accent text-sm font-medium text-white shadow-sm transition-colors hover:bg-accent-strong disabled:bg-line-strong"
        >
          <Plus size={16} strokeWidth={2.2} />
          {t("app.newTranscription")}
        </button>
        <RecordCallButton />
      </div>
      {recording && <RecordingRow meta={recording} />}

      {transcripts.length > 0 && (
        <div className="relative mt-3 px-3">
          <Search size={14} className="pointer-events-none absolute left-[22px] top-1/2 -translate-y-1/2 text-muted" />
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => e.key === "Escape" && setQuery("")}
            placeholder={t("app.search")}
            className="h-8 w-full rounded-lg border border-transparent bg-[rgb(42_36_32/0.05)] pl-8 pr-7 text-[13.5px] text-ink outline-none placeholder:text-muted focus:border-line-strong focus:bg-panel"
          />
          {query && (
            <button
              onClick={() => setQuery("")}
              aria-label="Esc"
              className="absolute right-[18px] top-1/2 flex h-5 w-5 -translate-y-1/2 items-center justify-center rounded-full text-muted hover:text-ink"
            >
              <X size={13} />
            </button>
          )}
        </div>
      )}

      <div className="mt-4 px-5 pb-1.5 text-[11.5px] font-semibold uppercase tracking-wide text-muted">
        {t("app.transcriptions")}
      </div>
      <div className="scroll min-h-0 flex-1 overflow-y-auto px-3 pb-3">
        {transcripts.length === 0 && <p className="px-2.5 py-2 text-[13px] leading-relaxed text-muted">{t("app.empty")}</p>}
        {results && results.length === 0 && (
          <p className="px-2.5 py-2 text-[13px] leading-relaxed text-muted">{t("app.noResults", { q: query.trim() })}</p>
        )}
        {(results ?? transcripts.map((meta) => ({ meta, hit: undefined }))).map(({ meta: m, hit }) => (
          <TranscriptItem
            key={m.id}
            meta={m}
            hit={hit}
            active={view.kind === "transcript" && view.id === m.id}
            onClick={() => setView({ kind: "transcript", id: m.id, find: hit ? query.trim() : undefined })}
          />
        ))}
      </div>

      <UpdateReady busy={transcripts.some((m) => m.status === "running" || m.status === "queued")} />
      <div className="flex-none border-t border-line px-3 py-2.5">
        <button className={navItem(view.kind === "glossary")} onClick={() => setView({ kind: "glossary" })}>
          <BookOpen size={17} strokeWidth={1.8} />
          {t("app.glossary")}
        </button>
        <button className={navItem(view.kind === "settings")} onClick={() => setView({ kind: "settings" })}>
          <Gear size={17} strokeWidth={1.8} />
          {t("app.settings")}
        </button>
      </div>
    </aside>
  );
}

/** Opens the "record a call" sheet; disabled, with the reason, where calls cannot be recorded. */
function RecordCallButton() {
  const { t } = useI18n();
  const { callSupport, recording, setRecordSheetOpen } = useApp();
  const reason = callUnavailable(t, callSupport, !!recording);
  return (
    <button
      disabled={!!reason}
      onClick={() => setRecordSheetOpen(true)}
      aria-label={t("app.recordCall")}
      title={reason ?? t("app.recordCall")}
      className="flex h-9 w-9 flex-none items-center justify-center rounded-lg border border-line bg-panel text-ink-soft transition-colors hover:border-line-strong hover:text-ink disabled:text-muted disabled:hover:border-line"
    >
      <Phone size={16} strokeWidth={1.9} />
    </button>
  );
}

/** Why "Record a call" is disabled, or null when it is not. */
export function callUnavailable(t: T, support: Support | null, recording: boolean): string | null {
  if (recording) return t("call.alreadyRecording");
  if (support?.kind === "unsupported") return t("call.unsupported", { reason: support.reason });
  return null;
}

/** Shown once an update has downloaded; restarting would cut a running transcription, so it waits. */
function UpdateReady({ busy }: { busy: boolean }) {
  const { t } = useI18n();
  const { status, restart } = useUpdater();
  if (status.kind !== "ready") return null;
  return (
    <div className="fade-in mx-3 mb-3 flex-none rounded-xl border border-accent/25 bg-accent-soft/60 p-3">
      <div className="flex items-center gap-2 text-[13px] font-medium text-ink">
        <ArrowUpCircle size={16} className="text-accent" />
        {t("update.ready", { version: status.version })}
      </div>
      {busy ? (
        <p className="mt-1 text-xs text-ink-soft">{t("update.afterJob")}</p>
      ) : (
        <button onClick={restart} className="mt-2 h-8 w-full rounded-lg bg-accent text-[13px] font-medium text-white hover:bg-accent-strong">
          {t("update.restart")}
        </button>
      )}
    </div>
  );
}

function TranscriptItem({ meta, hit, active, onClick }: { meta: Meta; hit?: SearchHit; active: boolean; onClick: () => void }) {
  const { t, lang } = useI18n();
  const { live } = useApp();
  const job = live[meta.id];

  let subtitle: React.ReactNode;
  let indicator: React.ReactNode = null;
  if (meta.status === "running") {
    const pct = job ? Math.round(job.fraction * 100) : 0;
    subtitle = <span className="text-accent">{t("status.running")} {pct > 0 ? `${pct} %` : ""}</span>;
    indicator = <Ring value={job && job.stage !== "loadingModel" && job.stage !== "findingSpeakers" && job.fraction > 0 ? job.fraction : null} size={15} />;
  } else if (meta.status === "recording") {
    subtitle = <span className="text-ink-soft">{t("status.recording")}</span>;
    indicator = <span className="pulse-soft h-2 w-2 rounded-full bg-rec" />;
  } else if (meta.status === "queued") {
    subtitle = t("status.queued");
    indicator = <span className="pulse-soft h-2 w-2 rounded-full bg-muted" />;
  } else if (meta.status === "failed") {
    subtitle = <span className="text-danger">{meta.error === "interrupted" ? t("status.interrupted") : t("status.failed")}</span>;
  } else if (meta.status === "cancelled") {
    subtitle = t("status.cancelled");
  } else {
    subtitle = [shortDate(meta.createdAt, lang), meta.duration ? humanDuration(meta.duration) : null].filter(Boolean).join(" · ");
  }

  return (
    <button
      onClick={onClick}
      className={`group mb-0.5 flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left transition-colors ${
        active ? "bg-[rgb(42_36_32/0.07)]" : "hover:bg-[rgb(42_36_32/0.04)]"
      }`}
    >
      <div className="min-w-0 flex-1">
        <div className={`truncate text-[13.5px] ${active ? "font-medium text-ink" : "text-ink"}`}>{meta.title}</div>
        {hit ? (
          <div className="mt-0.5 line-clamp-2 font-serif text-[12.5px] leading-snug text-ink-soft">
            {hit.before}
            <mark className="rounded-sm bg-highlight px-0.5 text-ink">{hit.matched}</mark>
            {hit.after}
          </div>
        ) : (
          <div className="truncate text-[12px] text-muted">{subtitle}</div>
        )}
      </div>
      {indicator && <div className="flex-none">{indicator}</div>}
    </button>
  );
}
