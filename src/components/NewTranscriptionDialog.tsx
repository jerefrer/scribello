import { useEffect, useState } from "react";
import { ChevronRight, FileAudio } from "lucide-react";
import type { Quality } from "../lib/api";
import { fileName } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { useApp } from "../state";
import { gb, MODEL_SIZE } from "./Home";
import { LanguagePicker } from "./LanguagePicker";
import { Button, Field, Modal, ProgressBar, Segmented, Toggle } from "./ui";

type SpeakerChoice = "auto" | "1" | "2" | "3" | "4" | "5";

export function NewTranscriptionDialog() {
  const { pendingFiles, setPendingFiles, info, submit, startDownload, download, saveSettings } = useApp();
  const { t, lang } = useI18n();
  const [languages, setLanguages] = useState<string[]>([]);
  const [speakers, setSpeakers] = useState<SpeakerChoice>("auto");
  const [quality, setQuality] = useState<Quality>("accurate");
  const [useGlossary, setUseGlossary] = useState(true);
  const [more, setMore] = useState(false);
  const [busy, setBusy] = useState(false);

  // Each new batch starts from the user's defaults.
  useEffect(() => {
    if (!pendingFiles || !info) return;
    setLanguages(info.settings.languages);
    setSpeakers(info.settings.speakers ? (String(info.settings.speakers) as SpeakerChoice) : "auto");
    setQuality(info.settings.quality);
    setBusy(false);
  }, [pendingFiles, info]);

  if (!pendingFiles || !info) return null;
  const close = () => !busy && setPendingFiles(null);
  const needsDownload = !info.installed[quality] || !info.installed.speakers;

  const start = async () => {
    setBusy(true);
    if (needsDownload && !(await startDownload(quality))) {
      setBusy(false);
      return;
    }
    const speakerCount = speakers === "auto" ? null : Number(speakers);
    await submit(pendingFiles, { languages, speakers: speakerCount, quality, useGlossary });
    // The next recording is often of the same kind: offer the same count.
    if (speakerCount !== info.settings.speakers) await saveSettings({ ...info.settings, speakers: speakerCount });
    setBusy(false);
    setPendingFiles(null);
  };

  return (
    <Modal open onClose={close}>
      <div className="p-7">
        <h2 className="font-serif text-[22px] font-medium tracking-tight">{t("new.title")}</h2>

        <div className="mt-4 flex items-center gap-3 rounded-xl bg-sunk px-3.5 py-3">
          <FileAudio size={18} className="flex-none text-accent" strokeWidth={1.8} />
          <div className="min-w-0 text-sm">
            <div className="truncate font-medium">{fileName(pendingFiles[0])}</div>
            {pendingFiles.length > 1 && (
              <div className="text-xs text-muted">+ {t("new.files", { n: pendingFiles.length - 1 })}</div>
            )}
          </div>
        </div>

        <div className="mt-6 space-y-5">
          <Field label={t("new.language")} hint={t("new.languageHint")}>
            <LanguagePicker value={languages} onChange={setLanguages} />
          </Field>
          <Field label={t("new.speakers")} hint={t("new.speakersHint")}>
            <Segmented<SpeakerChoice>
              value={speakers}
              onChange={setSpeakers}
              options={[
                { value: "auto", label: t("new.speakersAuto") },
                { value: "1", label: "1" },
                { value: "2", label: "2" },
                { value: "3", label: "3" },
                { value: "4", label: "4" },
                { value: "5", label: "5" },
              ]}
            />
          </Field>

          <button
            type="button"
            onClick={() => setMore(!more)}
            className="flex items-center gap-1 text-[13px] font-medium text-ink-soft hover:text-ink"
          >
            <ChevronRight size={15} className={`transition-transform ${more ? "rotate-90" : ""}`} />
            {t("new.more")}
          </button>
          {more && (
            <div className="fade-in space-y-5 border-l-2 border-line pl-4">
              <Field
                label={t("new.quality")}
                hint={
                  !info.installed[quality] ? t("new.qualityDownload", { size: gb(MODEL_SIZE[quality], lang, t("unit.gb")) }) : undefined
                }
              >
                <Segmented<Quality>
                  value={quality}
                  onChange={setQuality}
                  options={[
                    { value: "accurate", label: t("setup.accurate") },
                    { value: "fast", label: t("setup.fast") },
                  ]}
                />
              </Field>
              <Toggle checked={useGlossary} onChange={setUseGlossary} label={t("new.glossary")} hint={t("new.glossaryHint")} />
            </div>
          )}
        </div>

        {languages.length === 0 && speakers === "auto" && !busy && (
          <p className="mt-6 rounded-lg bg-accent-soft px-3.5 py-2.5 text-[13px] leading-relaxed text-accent-strong">{t("new.nudge")}</p>
        )}

        {busy && download?.active && (
          <div className="mt-6">
            <ProgressBar value={download.total ? download.received / download.total : 0} />
            <p className="mt-2 text-xs text-muted">
              {t("new.preparing", { pct: download.total ? Math.floor((download.received / download.total) * 100) : 0 })}
            </p>
          </div>
        )}
        {download?.error && !download.active && <p className="mt-4 text-[13px] text-danger">{t("setup.failed", { error: download.error })}</p>}

        <div className="mt-7 flex justify-end gap-2">
          <Button variant="ghost" onClick={close} disabled={busy}>
            {t("new.cancel")}
          </Button>
          <Button variant="primary" onClick={start} disabled={busy}>
            {t("new.start")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}
