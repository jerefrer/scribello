import { BookOpen, Plus, Settings as Gear } from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import type { Meta } from "../lib/api";
import { AUDIO_EXTENSIONS } from "../lib/api";
import { humanDuration, shortDate } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { useApp } from "../state";
import { Ring } from "./ui";

export async function pickAudioFiles(): Promise<string[]> {
  const picked = await open({ multiple: true, filters: [{ name: "Audio", extensions: AUDIO_EXTENSIONS }] });
  if (!picked) return [];
  return Array.isArray(picked) ? picked : [picked];
}

export function Sidebar() {
  const { transcripts, view, setView, info, setPendingFiles } = useApp();
  const { t } = useI18n();
  const ready = !!info?.installed.accurate || !!info?.installed.fast;

  const navItem = (active: boolean) =>
    `flex w-full items-center gap-2.5 rounded-lg px-2.5 h-8 text-[13.5px] transition-colors ${
      active ? "bg-[rgb(42_36_32/0.07)] text-ink font-medium" : "text-ink-soft hover:bg-[rgb(42_36_32/0.04)] hover:text-ink"
    }`;

  return (
    <aside className="flex w-[260px] flex-none flex-col border-r border-line bg-sidebar">
      <div className="drag h-[52px] flex-none" data-tauri-drag-region />
      <div className="px-3">
        <button
          disabled={!ready}
          onClick={async () => {
            const files = await pickAudioFiles();
            if (files.length) setPendingFiles(files);
          }}
          className="flex h-9 w-full items-center justify-center gap-2 rounded-lg bg-accent text-sm font-medium text-white shadow-sm transition-colors hover:bg-accent-strong disabled:bg-line-strong"
        >
          <Plus size={16} strokeWidth={2.2} />
          {t("app.newTranscription")}
        </button>
      </div>

      <div className="mt-5 px-5 pb-1.5 text-[11.5px] font-semibold uppercase tracking-wide text-muted">
        {t("app.transcriptions")}
      </div>
      <div className="scroll min-h-0 flex-1 overflow-y-auto px-3 pb-3">
        {transcripts.length === 0 && <p className="px-2.5 py-2 text-[13px] leading-relaxed text-muted">{t("app.empty")}</p>}
        {transcripts.map((m) => (
          <TranscriptItem
            key={m.id}
            meta={m}
            active={view.kind === "transcript" && view.id === m.id}
            onClick={() => setView({ kind: "transcript", id: m.id })}
          />
        ))}
      </div>

      <div className="flex-none border-t border-line px-3 py-2.5">
        <button className={navItem(view.kind === "glossary")} onClick={() => setView({ kind: "glossary" })}>
          <BookOpen size={16} strokeWidth={1.8} />
          {t("app.glossary")}
        </button>
        <button className={navItem(view.kind === "settings")} onClick={() => setView({ kind: "settings" })}>
          <Gear size={16} strokeWidth={1.8} />
          {t("app.settings")}
        </button>
      </div>
    </aside>
  );
}

function TranscriptItem({ meta, active, onClick }: { meta: Meta; active: boolean; onClick: () => void }) {
  const { t, lang } = useI18n();
  const { live } = useApp();
  const job = live[meta.id];

  let subtitle: React.ReactNode;
  let indicator: React.ReactNode = null;
  if (meta.status === "running") {
    const pct = job ? Math.round(job.fraction * 100) : 0;
    subtitle = <span className="text-accent">{t("status.running")} {pct > 0 ? `${pct} %` : ""}</span>;
    indicator = <Ring value={job ? job.fraction : null} size={15} />;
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
        <div className="truncate text-[12px] text-muted">{subtitle}</div>
      </div>
      {indicator && <div className="flex-none">{indicator}</div>}
    </button>
  );
}
