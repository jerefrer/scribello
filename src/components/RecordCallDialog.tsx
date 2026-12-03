// The "record a call" sheet: captions, translation and microphone, then Start.

import { useEffect, useState } from "react";
import { AlertCircle, Download as DownloadIcon } from "lucide-react";
import { api, type CallOptions, type CallSettings, type Support, type TranslationTarget } from "../lib/api";
import { useI18n, type Key, type T } from "../lib/i18n";
import { useApp, type TranslationDownload } from "../state";
import { LanguagePicker } from "./LanguagePicker";
import { Button, Field, Modal, ProgressBar, Segmented, Select, Toggle } from "./ui";
import { useCallDevices } from "./useCallDevices";

export function mb(bytes: number, lang: string, unit: string) {
  return `${Math.round(bytes / 1e6).toLocaleString(lang)} ${unit}`;
}

/** The interface's own name for a target language. */
function targetName(t: T, target: TranslationTarget) {
  // Every target code has a "lang.*" string (the list is fixed in models.rs).
  return t(`lang.${target.code}` as Key);
}

/** The sheet as the app shows it, wired to the app state. */
export function RecordCallSheet() {
  const { recordSheetOpen, setRecordSheetOpen, callSupport, transcripts, info, translationDownload, startTranslationDownload, saveCallSettings, startCall } =
    useApp();
  if (!info) return null;
  return (
    <RecordCallDialog
      open={recordSheetOpen}
      onClose={() => setRecordSheetOpen(false)}
      support={callSupport}
      jobRunning={transcripts.some((m) => m.status === "running")}
      captionsModelMissing={!info.installed.fast}
      calls={info.settings.calls}
      defaultLanguages={info.settings.languages}
      translationDownload={translationDownload}
      onDownloadTranslation={startTranslationDownload}
      onStart={async (options, languages) => {
        // The next call is often of the same kind: remember the choices, translation included.
        const { chosenTarget, ...callOptions } = options;
        const { recordMic, micId, captions } = callOptions;
        await saveCallSettings({ recordMic, micId, captions, translateTo: chosenTarget });
        await startCall(callOptions, languages);
        setRecordSheetOpen(false);
      }}
    />
  );
}

/** What the sheet starts a call with, plus the target chosen even if it cannot be used yet. */
export interface CallChoice extends CallOptions {
  chosenTarget: string | null;
}

export function RecordCallDialog({
  open,
  onClose,
  support,
  jobRunning,
  captionsModelMissing = false,
  calls,
  defaultLanguages,
  translationDownload,
  onDownloadTranslation,
  onStart,
}: {
  open: boolean;
  onClose: () => void;
  /** Null while not known yet. */
  support: Support | null;
  jobRunning: boolean;
  /** The captions run on the fast model: without it the call goes on uncaptioned. */
  captionsModelMissing?: boolean;
  calls: CallSettings;
  defaultLanguages: string[];
  translationDownload: TranslationDownload | null;
  onDownloadTranslation: (code: string) => Promise<boolean>;
  /** Throws the backend's message when the call cannot start. */
  onStart: (choice: CallChoice, languages: string[]) => Promise<void>;
}) {
  const { t, lang } = useI18n();
  const { microphones, targets, reloadTargets } = useCallDevices(open);
  const [captions, setCaptions] = useState(calls.captions);
  const [languages, setLanguages] = useState(defaultLanguages);
  const [translateTo, setTranslateTo] = useState(calls.translateTo);
  const [recordMic, setRecordMic] = useState(calls.recordMic);
  const [micId, setMicId] = useState(calls.micId);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Each opening starts from the last choices.
  useEffect(() => {
    if (!open) return;
    setCaptions(calls.captions);
    setLanguages(defaultLanguages);
    setTranslateTo(calls.translateTo);
    setRecordMic(calls.recordMic);
    setMicId(calls.micId);
    setBusy(false);
    setError(null);
    // Only on opening: later changes to the settings come from this sheet itself.
  }, [open]);

  if (!open) return null;
  const ready = support?.kind === "ready";
  const target = targets.find((x) => x.code === translateTo) ?? null;
  const downloading = !!translationDownload?.active;
  const downloadingThis = downloading && translationDownload?.code === translateTo;
  const usableTarget = captions && target?.installed ? target.code : null;
  // A mic that was unplugged since: back to the default one.
  const micChoice = micId && microphones.some((m) => m.id === micId) ? micId : "";

  const close = () => !busy && onClose();

  const start = async () => {
    setBusy(true);
    setError(null);
    try {
      await onStart(
        {
          recordMic,
          micId: recordMic && micChoice ? micChoice : null,
          captions,
          // One language helps the captions; with several, each sentence is detected.
          language: languages.length === 1 ? languages[0] : null,
          translateTo: usableTarget,
          chosenTarget: translateTo,
        },
        languages,
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const download = async (code: string) => {
    if (await onDownloadTranslation(code)) reloadTargets();
  };

  return (
    <Modal open onClose={close} width={500}>
      <div className="p-7">
        <h2 className="font-serif text-[22px] font-medium tracking-tight">{t("call.title")}</h2>
        <p className="mt-2 text-[13.5px] leading-relaxed text-ink-soft">{t("call.intro")}</p>

        <div className="mt-6 space-y-5">
          <Toggle checked={captions} onChange={setCaptions} label={t("call.captions")} hint={t("call.captionsHint")} />
          {captions && captionsModelMissing && (
            <p className="-mt-2 rounded-lg bg-sunk px-3.5 py-2.5 text-[13px] leading-relaxed text-ink-soft">{t("call.captionsMissing")}</p>
          )}

          <Field label={t("call.language")} hint={t("call.languageHint")}>
            <LanguagePicker value={languages} onChange={setLanguages} />
          </Field>

          {captions && (
            <Field label={t("call.translate")} hint={t("call.translateHint")}>
              <Select<string>
                value={translateTo ?? ""}
                onChange={(code) => setTranslateTo(code || null)}
                options={[
                  { value: "", label: t("call.translateOff") },
                  ...targets.map((x) => ({
                    value: x.code,
                    label: x.installed
                      ? targetName(t, x)
                      : t("call.translateToDownload", { language: targetName(t, x), size: mb(x.size, lang, t("unit.mb")) }),
                  })),
                ]}
              />
              {target && !target.installed && (
                <div className="mt-2.5 rounded-lg bg-sunk px-3.5 py-3 text-[13px] leading-relaxed text-ink-soft">
                  {downloadingThis && translationDownload ? (
                    <>
                      <ProgressBar value={translationDownload.total ? translationDownload.received / translationDownload.total : 0} />
                      <div className="mt-2 flex items-center justify-between">
                        <span className="tabular-nums">
                          {t("call.translateDownloading", {
                            pct: translationDownload.total ? Math.floor((translationDownload.received / translationDownload.total) * 100) : 0,
                          })}
                        </span>
                        <Button size="sm" variant="ghost" onClick={() => api.cancelDownload()}>
                          {t("setup.cancel")}
                        </Button>
                      </div>
                    </>
                  ) : (
                    <>
                      <p>{t("call.translateMissing", { size: mb(target.size, lang, t("unit.mb")) })}</p>
                      {translationDownload?.error && translationDownload.code === target.code && (
                        <p className="mt-1.5 text-danger">{t("setup.failed", { error: translationDownload.error })}</p>
                      )}
                      <Button size="sm" className="mt-2" disabled={downloading} onClick={() => download(target.code)}>
                        <DownloadIcon size={14} />
                        {t("call.translateDownload")}
                      </Button>
                    </>
                  )}
                </div>
              )}
            </Field>
          )}

          <Field label={t("call.mic")}>
            <Segmented<"yes" | "no">
              value={recordMic ? "yes" : "no"}
              onChange={(v) => setRecordMic(v === "yes")}
              options={[
                { value: "yes", label: t("call.yes") },
                { value: "no", label: t("call.no") },
              ]}
            />
            {recordMic && (
              <div className="mt-2.5 space-y-2">
                {microphones.length > 0 && (
                  <Select<string>
                    value={micChoice}
                    onChange={(id) => setMicId(id || null)}
                    options={[{ value: "", label: t("call.micDefault") }, ...microphones.map((m) => ({ value: m.id, label: m.name }))]}
                  />
                )}
                <p className="text-xs leading-relaxed text-muted">{t("call.headphones")}</p>
              </div>
            )}
          </Field>
        </div>

        {jobRunning && (
          <p className="mt-6 rounded-lg bg-accent-soft px-3.5 py-2.5 text-[13px] leading-relaxed text-accent-strong">{t("call.jobRunning")}</p>
        )}
        {support?.kind === "unsupported" && (
          <p className="mt-6 rounded-lg bg-danger-soft px-3.5 py-2.5 text-[13px] leading-relaxed text-danger">
            {t("call.unsupported", { reason: support.reason })}
          </p>
        )}
        {error && <CallError title={t("call.startFailed")} message={error} />}

        <div className="mt-7 flex justify-end gap-2">
          <Button variant="ghost" onClick={close} disabled={busy}>
            {t("call.cancel")}
          </Button>
          <Button variant="primary" onClick={start} disabled={!ready || busy || downloading}>
            {t("call.start")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

/** Why recording failed, with where macOS lets Scribello record. */
export function CallError({ title, message }: { title: string; message: string }) {
  const { t } = useI18n();
  return (
    <div role="alert" className="mt-6 rounded-lg bg-danger-soft px-3.5 py-3 text-[13px] leading-relaxed">
      <div className="flex items-center gap-1.5 font-medium text-danger">
        <AlertCircle size={15} />
        {title}
      </div>
      {message && <p className="mt-1 text-danger">{message}</p>}
      <p className="mt-2 text-ink-soft">{t("call.permission")}</p>
    </div>
  );
}
