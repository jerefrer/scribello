import { useState } from "react";
import { Check, Download as DownloadIcon, FileAudio, Lock } from "lucide-react";
import type { Quality } from "../lib/api";
import { useI18n } from "../lib/i18n";
import { useApp } from "../state";
import { pickAudioFiles } from "./Sidebar";
import { Button, ProgressBar } from "./ui";
import { api } from "../lib/api";

export const MODEL_SIZE: Record<Quality, number> = {
  // Whisper model + the two speaker models.
  accurate: 3_095_033_483 + 46_552_205,
  fast: 1_624_555_275 + 46_552_205,
};

export function gb(bytes: number, lang: string, unit: string) {
  return `${(bytes / 1e9).toLocaleString(lang, { maximumFractionDigits: 1, minimumFractionDigits: bytes < 1e10 ? 1 : 0 })} ${unit}`;
}

export function Home() {
  const { info } = useApp();
  if (!info) return null;
  const ready = info.installed.accurate || info.installed.fast;
  return (
    <div className="flex h-full flex-col">
      <div className="drag h-[52px] flex-none" data-tauri-drag-region />
      <div className="flex min-h-0 flex-1 items-center justify-center overflow-auto px-10 pb-16">
        {ready ? <DropZone /> : <Setup />}
      </div>
    </div>
  );
}

function DropZone() {
  const { t } = useI18n();
  const { setPendingFiles } = useApp();
  return (
    <div className="fade-in w-full max-w-[560px]">
      <button
        onClick={async () => {
          const files = await pickAudioFiles();
          if (files.length) setPendingFiles(files);
        }}
        className="group flex w-full flex-col items-center rounded-[22px] border-[1.5px] border-dashed border-line-strong bg-panel/60 px-10 py-16 text-center transition-colors hover:border-accent hover:bg-panel"
      >
        <div className="mb-6 flex h-16 w-16 items-center justify-center rounded-2xl bg-accent-soft text-accent transition-transform group-hover:scale-105">
          <FileAudio size={30} strokeWidth={1.6} />
        </div>
        <h1 className="font-serif text-[26px] font-medium tracking-tight text-ink">{t("home.title")}</h1>
        <p className="mt-2 max-w-[380px] text-[14.5px] leading-relaxed text-ink-soft">{t("home.subtitle")}</p>
        <span className="mt-7 inline-flex h-10 items-center rounded-lg bg-accent px-5 text-sm font-medium text-white shadow-sm group-hover:bg-accent-strong">
          {t("home.choose")}
        </span>
        <span className="mt-4 text-xs text-muted">{t("home.formats")}</span>
      </button>
      <p className="mt-6 flex items-center justify-center gap-2 text-[13px] text-muted">
        <Lock size={13} />
        {t("home.private")}
      </p>
    </div>
  );
}

function Setup() {
  const { t, lang } = useI18n();
  const { download, startDownload } = useApp();
  const [quality, setQuality] = useState<Quality>("accurate");
  const active = download?.active;

  const option = (q: Quality, title: string, hint: string) => (
    <button
      disabled={active}
      onClick={() => setQuality(q)}
      className={`flex flex-1 flex-col items-start rounded-xl border p-4 text-left transition-colors ${
        quality === q ? "border-accent bg-accent-soft/50" : "border-line bg-panel hover:border-line-strong"
      }`}
    >
      <div className="flex w-full items-center justify-between">
        <span className="font-medium text-ink">{title}</span>
        <span
          className={`flex h-[18px] w-[18px] items-center justify-center rounded-full border ${
            quality === q ? "border-accent bg-accent text-white" : "border-line-strong"
          }`}
        >
          {quality === q && <Check size={12} strokeWidth={3} />}
        </span>
      </div>
      <span className="mt-1 text-[13px] leading-snug text-ink-soft">{hint}</span>
      <span className="mt-3 text-xs text-muted">{gb(MODEL_SIZE[q], lang, t("unit.gb"))}</span>
    </button>
  );

  return (
    <div className="fade-in w-full max-w-[520px] rounded-[22px] bg-panel p-9 shadow-[var(--shadow-card)]">
      <h1 className="font-serif text-[28px] font-medium tracking-tight">{t("setup.title")}</h1>
      <p className="mt-3 text-[14.5px] leading-relaxed text-ink-soft">{t("setup.body")}</p>
      <div className="mt-7 flex gap-3">
        {option("accurate", t("setup.accurate"), t("setup.accurateHint"))}
        {option("fast", t("setup.fast"), t("setup.fastHint"))}
      </div>
      <div className="mt-7">
        {active ? (
          <div>
            <ProgressBar value={download.total ? download.received / download.total : 0} className="h-2" />
            <div className="mt-3 flex items-center justify-between text-[13px] text-ink-soft">
              <span>
                {t("setup.downloading", {
                  done: gb(download.received, lang, t("unit.gb")),
                  total: gb(download.total || MODEL_SIZE[download.quality], lang, t("unit.gb")),
                })}
              </span>
              <Button size="sm" variant="ghost" onClick={() => api.cancelDownload()}>
                {t("setup.cancel")}
              </Button>
            </div>
          </div>
        ) : (
          <>
            {download?.error && (
              <p className="mb-3 rounded-lg bg-danger-soft px-3 py-2 text-[13px] text-danger">
                {t("setup.failed", { error: download.error })} {t("setup.resume")}
              </p>
            )}
            <Button variant="primary" size="lg" className="w-full" onClick={() => startDownload(quality)}>
              <DownloadIcon size={17} />
              {download?.error ? t("setup.retry") : t("setup.download", { size: gb(MODEL_SIZE[quality], lang, t("unit.gb")) })}
            </Button>
          </>
        )}
      </div>
    </div>
  );
}
