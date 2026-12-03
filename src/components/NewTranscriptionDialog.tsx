import { useEffect, useState } from "react";
import { ChevronRight, FileAudio, Phone } from "lucide-react";
import type { Quality } from "../lib/api";
import { fileName, humanDuration } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { useApp } from "../state";
import { gb, MODEL_SIZE } from "./Home";
import { LanguagePicker } from "./LanguagePicker";
import { Button, Field, Modal, ProgressBar, Segmented, Toggle } from "./ui";

type SpeakerChoice = "auto" | "1" | "2" | "3" | "4" | "5";

export function NewTranscriptionDialog() {
  const { pendingFiles, setPendingFiles, pendingCall: endedCall, setPendingCall, info, submit, transcribeEntry, startDownload, download, saveSettings } =
    useApp();
  const { t, lang } = useI18n();
  // Files already in the dialog go first: a call ending meanwhile waits its
  // turn instead of replacing them.
  const pendingCall = pendingFiles ? null : endedCall;
  const [languages, setLanguages] = useState<string[]>([]);
  const [speakers, setSpeakers] = useState<SpeakerChoice>("auto");
  const [quality, setQuality] = useState<Quality>("accurate");
  const [useGlossary, setUseGlossary] = useState(true);
  const [more, setMore] = useState(false);
  const [busy, setBusy] = useState(false);

  // Each new batch starts from the user's defaults; a call, from the languages it was recorded with.
  useEffect(() => {
    if (!(pendingFiles || pendingCall) || !info) return;
    if (pendingCall) {
      const chosen = pendingCall.languages.length ? pendingCall.languages : pendingCall.entry.options.languages;
      setLanguages(chosen);
    } else {
      setLanguages(info.settings.languages);
    }
    setSpeakers(info.settings.speakers ? (String(info.settings.speakers) as SpeakerChoice) : "auto");
    setQuality(info.settings.quality);
    setBusy(false);
  }, [pendingFiles, pendingCall, info]);

  if (!(pendingFiles || pendingCall) || !info) return null;
  // Dismissing a call keeps its recording and its draft, to transcribe later.
  const close = () => !busy && (pendingCall ? setPendingCall(null) : setPendingFiles(null));
  const needsDownload = !info.installed[quality] || !info.installed.speakers;

  const start = async () => {
    setBusy(true);
    if (needsDownload && !(await startDownload(quality))) {
      setBusy(false);
      return;
    }
    const speakerCount = speakers === "auto" ? null : Number(speakers);
    const options = { languages, speakers: speakerCount, quality, useGlossary };
    if (pendingCall) await transcribeEntry(pendingCall.entry.id, options);
    else if (pendingFiles) await submit(pendingFiles, options);
    // The next recording is often of the same kind: offer the same count.
    if (speakerCount !== info.settings.speakers) await saveSettings({ ...info.settings, speakers: speakerCount });
    setBusy(false);
    if (pendingCall) setPendingCall(null);
    else setPendingFiles(null);
  };

  return (
    <Modal open onClose={close}>
      <div className="p-7">
        <h2 className="font-serif text-[22px] font-medium tracking-tight">{t(pendingCall ? "new.callTitle" : "new.title")}</h2>
        {pendingCall?.hint && <p className="mt-2 text-[13.5px] leading-relaxed text-ink-soft">{t("new.callHint")}</p>}

        <div className="mt-4 flex items-center gap-3 rounded-xl bg-sunk px-3.5 py-3">
          {pendingCall ? (
            <>
              <Phone size={18} className="flex-none text-accent" strokeWidth={1.8} />
              <div className="min-w-0 text-sm">
                <div className="truncate font-medium">{pendingCall.entry.title}</div>
                {/* The duration the recording ended with, not the last tick. */}
                {pendingCall.entry.duration ? <div className="text-xs text-muted">{humanDuration(pendingCall.entry.duration)}</div> : null}
              </div>
            </>
          ) : (
            pendingFiles && (
              <>
                <FileAudio size={18} className="flex-none text-accent" strokeWidth={1.8} />
                <div className="min-w-0 text-sm">
                  <div className="truncate font-medium">{fileName(pendingFiles[0])}</div>
                  {pendingFiles.length > 1 && (
                    <div className="text-xs text-muted">+ {t("new.files", { n: pendingFiles.length - 1 })}</div>
                  )}
                </div>
              </>
            )
          )}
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
            {t(pendingCall ? "new.later" : "new.cancel")}
          </Button>
          <Button variant="primary" onClick={start} disabled={busy}>
            {t("new.start")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}
