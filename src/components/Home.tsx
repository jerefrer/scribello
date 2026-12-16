import { useEffect, useRef, useState } from "react";
import { Check, CheckCircle2, Download as DownloadIcon, FileAudio, Lock, Phone } from "lucide-react";
import type { Quality } from "../lib/api";
import { downloadAmounts, humanDuration } from "../lib/format";
import { useI18n, type Key } from "../lib/i18n";
import { acceleratorLabel } from "../lib/shortcuts";
import icon from "../assets/icon.png";
import { useApp } from "../state";
import { callUnavailable, pickAudioFiles } from "./Sidebar";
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
  const ready = !!info && (info.installed.accurate || info.installed.fast);
  // Greets the user once, right after the first model download.
  const wasSetup = useRef(false);
  if (info && !ready) wasSetup.current = true;
  if (!info) return null;
  return (
    <div className="flex h-full flex-col">
      <div className="drag h-[52px] flex-none" data-tauri-drag-region />
      <div className="flex min-h-0 flex-1 items-center justify-center overflow-auto px-10 pb-16">
        {ready ? <DropZone justInstalled={wasSetup.current} /> : <Setup />}
      </div>
    </div>
  );
}

function DropZone({ justInstalled }: { justInstalled: boolean }) {
  const { t } = useI18n();
  const { setPendingFiles, callSupport, recording, setRecordSheetOpen } = useApp();
  const callReason = callUnavailable(t, callSupport, !!recording);
  return (
    <div className="fade-in w-full max-w-[560px]">
      {justInstalled && (
        <p className="mb-5 flex items-center justify-center gap-2 text-[14px] font-medium text-ok">
          <CheckCircle2 size={17} />
          {t("home.ready")}
        </p>
      )}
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
      <div className="mt-4 flex flex-col items-center">
        <Button disabled={!!callReason} title={callReason ?? undefined} onClick={() => setRecordSheetOpen(true)}>
          <Phone size={15} strokeWidth={1.9} />
          {t("app.recordCall")}
        </Button>
        {callReason && <p className="mt-2 max-w-[420px] text-center text-xs leading-relaxed text-muted">{callReason}</p>}
      </div>
      <p className="mt-6 flex items-center justify-center gap-2 text-[13px] text-muted">
        <Lock size={13} />
        {t("home.private")}
      </p>
    </div>
  );
}

const TIPS: Key[] = ["tip.drop", "tip.glossary", "tip.click", "tip.shortcuts", "tip.private"];
const TIP_MS = 7000;

function Setup() {
  const { t, lang } = useI18n();
  const { download, startDownload } = useApp();
  const [quality, setQuality] = useState<Quality>("accurate");
  const active = !!download?.active;

  const option = (q: Quality, title: string, hint: string) => (
    <button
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
    <div className="fade-in w-full max-w-[540px] rounded-[22px] bg-panel p-9 shadow-[var(--shadow-card)]">
      <img src={icon} alt="" className="-ml-1 mb-5 h-16 w-16 drop-shadow-[0_6px_14px_rgba(35,71,134,0.25)]" />
      {active ? (
        <Downloading />
      ) : (
        <>
          <h1 className="font-serif text-[28px] font-medium tracking-tight">{t("setup.title")}</h1>
          <p className="mt-3 text-[14.5px] leading-relaxed text-ink-soft">{t("setup.body")}</p>
          <div className="mt-7 flex gap-3">
            {option("accurate", t("setup.accurate"), t("setup.accurateHint"))}
            {option("fast", t("setup.fast"), t("setup.fastHint"))}
          </div>
          <div className="mt-7">
            {download?.error && (
              <p className="mb-3 rounded-lg bg-danger-soft px-3 py-2 text-[13px] text-danger">
                {t("setup.failed", { error: download.error })} {t("setup.resume")}
              </p>
            )}
            <Button variant="primary" size="lg" className="w-full" onClick={() => startDownload(quality)}>
              <DownloadIcon size={17} />
              {download?.error ? t("setup.retry") : t("setup.download", { size: gb(MODEL_SIZE[quality], lang, t("unit.gb")) })}
            </Button>
            <p className="mt-3 flex items-center justify-center gap-1.5 text-xs text-muted">
              <Lock size={12} />
              {t("setup.once")}
            </p>
          </div>
        </>
      )}
    </div>
  );
}

/** Progress with time left, and a few tips to read while the model arrives. */
function Downloading() {
  const { t, lang } = useI18n();
  const { download, info } = useApp();
  const [tip, setTip] = useState(0);
  const start = useRef<{ at: number; received: number } | null>(null);

  useEffect(() => {
    const i = window.setInterval(() => setTip((n) => (n + 1) % TIPS.length), TIP_MS);
    return () => window.clearInterval(i);
  }, []);

  if (!download) return null;
  const total = download.total || MODEL_SIZE[download.quality];
  if (!start.current && download.received > 0) start.current = { at: Date.now(), received: download.received };
  let left: string | null = null;
  if (start.current) {
    const elapsed = (Date.now() - start.current.at) / 1000;
    const rate = (download.received - start.current.received) / elapsed;
    if (elapsed > 3 && rate > 0) left = t("setup.left", { time: humanDuration(Math.max(60, (total - download.received) / rate)) });
  }
  const keys = acceleratorLabel(info?.settings.shortcutPlayPause ?? "CommandOrControl+Alt+Space");

  return (
    <div>
      <h1 className="font-serif text-[28px] font-medium tracking-tight">{t("setup.preparing")}</h1>
      <ProgressBar value={download.received / total} className="mt-6 h-2" />
      <div className="mt-3 flex items-center justify-between text-[13px] text-ink-soft">
        <span className="tabular-nums">
          {t("setup.progress", downloadAmounts(download.received, total, lang, { gb: t("unit.gb"), mb: t("unit.mb") }))}
          {left && <span className="text-muted"> · {left}</span>}
        </span>
        <Button size="sm" variant="ghost" onClick={() => api.cancelDownload()}>
          {t("setup.cancel")}
        </Button>
      </div>

      <div className="mt-8 rounded-xl bg-paper px-5 py-4">
        <div className="text-[11.5px] font-semibold uppercase tracking-wide text-muted">{t("setup.meanwhile")}</div>
        <p key={tip} className="fade-in mt-1.5 min-h-[44px] text-[14px] leading-relaxed text-ink">
          {t(TIPS[tip], { keys })}
        </p>
        <div className="mt-3 flex gap-1.5">
          {TIPS.map((k, i) => (
            <button
              key={k}
              aria-label={String(i + 1)}
              onClick={() => setTip(i)}
              className={`h-1.5 rounded-full transition-all ${i === tip ? "w-5 bg-accent" : "w-1.5 bg-line-strong"}`}
            />
          ))}
        </div>
      </div>
      <p className="mt-4 text-center text-xs text-muted">{t("setup.closeOk")}</p>
    </div>
  );
}
