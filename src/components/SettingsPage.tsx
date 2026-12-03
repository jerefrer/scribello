import { useCallback, useEffect, useState, type ReactNode } from "react";
import { Check } from "lucide-react";
import { api, type CaptionShape, type MicInfo, type Quality, type Settings, type TranslationTarget } from "../lib/api";
import { useI18n, type Key } from "../lib/i18n";
import { useApp } from "../state";
import { gb, MODEL_SIZE } from "./Home";
import { Button, Kbd, ProgressBar, Segmented, Select, Toggle } from "./ui";
import { prettyAccelerator } from "../lib/shortcuts";
import { LanguagePicker } from "./LanguagePicker";
import { useUpdater } from "../lib/updater";
import { uiLog } from "../lib/log";
import { mb } from "./RecordCallDialog";

/** Convert a keyboard event to a Tauri accelerator, or null if it is not a valid global shortcut. */
function toAccelerator(e: KeyboardEvent): string | null {
  if (!(e.ctrlKey || e.altKey || e.metaKey)) return null;
  const c = e.code;
  let key: string | null = null;
  if (/^Key[A-Z]$/.test(c)) key = c.slice(3);
  else if (/^Digit\d$/.test(c)) key = c.slice(5);
  else if (/^F([1-9]|1[0-2])$/.test(c)) key = c;
  else if (/^Arrow(Left|Right|Up|Down)$/.test(c)) key = c.slice(5);
  else if (["Space", "Enter", "Home", "End", "PageUp", "PageDown", "Comma", "Period"].includes(c)) key = c;
  if (!key) return null;
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Control");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Super");
  return [...mods, key].join("+");
}

function Section({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <section className="mt-8 first:mt-6">
      <h2 className="mb-2 px-1 text-[11.5px] font-semibold uppercase tracking-wide text-muted">{title}</h2>
      {hint && <p className="mb-2 px-1 text-xs leading-relaxed text-muted">{hint}</p>}
      <div className="overflow-hidden rounded-[14px] bg-panel shadow-[var(--shadow-card)]">{children}</div>
    </section>
  );
}

function Row({ label, hint, children }: { label: string; hint?: string; children?: ReactNode }) {
  return (
    <div className="flex min-h-[56px] items-center justify-between gap-6 border-b border-line px-5 py-3 last:border-b-0">
      <div className="min-w-0">
        <div className="text-sm text-ink">{label}</div>
        {hint && <div className="mt-0.5 text-xs leading-snug text-muted">{hint}</div>}
      </div>
      <div className="flex-none">{children}</div>
    </div>
  );
}

type ShortcutField = "shortcutPlayPause" | "shortcutBack" | "shortcutForward";

function ShortcutRow({
  label,
  value,
  recording,
  onStart,
  onStop,
  onChange,
}: {
  label: string;
  value: string;
  recording: boolean;
  onStart: () => void;
  onStop: () => void;
  onChange: (acc: string) => void;
}) {
  const { t } = useI18n();

  useEffect(() => {
    if (!recording) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") return onStop();
      const acc = toAccelerator(e);
      if (acc) {
        onChange(acc);
        onStop();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [recording, onStop, onChange]);

  return (
    <Row label={label}>
      <button
        type="button"
        onClick={recording ? onStop : onStart}
        onBlur={() => recording && onStop()}
        title={t("settings.changeShortcut")}
        className={`flex h-9 min-w-[120px] items-center justify-end gap-1 rounded-lg border px-2.5 transition-colors ${
          recording ? "border-accent bg-accent-soft/50" : "border-transparent hover:border-line hover:bg-sunk"
        }`}
      >
        {recording ? (
          <span className="pulse-soft text-[12.5px] text-accent">{t("settings.record")}</span>
        ) : (
          prettyAccelerator(value).map((k, i) => <Kbd key={i}>{k}</Kbd>)
        )}
      </button>
    </Row>
  );
}

export function SettingsPage() {
  const { t, lang } = useI18n();
  const { info, saveSettings, download, startDownload } = useApp();
  const [recording, setRecording] = useState<ShortcutField | null>(null);
  if (!info) return null;
  const s = info.settings;
  const set = (patch: Partial<Settings>) => saveSettings({ ...s, ...patch });

  const shortcuts: { field: ShortcutField; label: Key }[] = [
    { field: "shortcutPlayPause", label: "settings.playPause" },
    { field: "shortcutBack", label: "settings.back" },
    { field: "shortcutForward", label: "settings.forward" },
  ];

  const models: { q: Quality; title: Key; hint: Key }[] = [
    { q: "accurate", title: "setup.accurate", hint: "setup.accurateHint" },
    { q: "fast", title: "setup.fast", hint: "setup.fastHint" },
  ];

  return (
    <div className="flex h-full flex-col">
      <div className="drag h-[52px] flex-none" data-tauri-drag-region />
      <div className="scroll min-h-0 flex-1 overflow-y-auto pb-12">
        <div className="fade-in mx-auto max-w-[680px] px-10">
          <h1 className="font-serif text-[26px] font-medium tracking-tight text-ink">{t("settings.title")}</h1>

          <Section title={t("settings.transcription")}>
            <Row label={t("settings.defaultQuality")}>
              <div className="w-56">
                <Segmented
                  value={s.quality}
                  onChange={(v) => set({ quality: v })}
                  options={[
                    { value: "accurate", label: t("setup.accurate") },
                    { value: "fast", label: t("setup.fast") },
                  ]}
                />
              </div>
            </Row>
            <Row label={t("settings.defaultLanguage")}>
              <div className="w-56">
                <LanguagePicker value={s.languages} onChange={(v) => set({ languages: v })} />
              </div>
            </Row>
          </Section>

          <Section title={t("settings.playback")}>
            <Row label={t("settings.skip")}>
              <div className="w-56">
                <Segmented
                  value={s.skipSeconds}
                  onChange={(v) => set({ skipSeconds: v })}
                  options={[2, 3, 5, 10].map((n) => ({ value: n, label: t("settings.seconds", { n }) }))}
                />
              </div>
            </Row>
            <div className="border-b border-line px-5 py-4 last:border-b-0">
              <Toggle label={t("settings.clickToSeek")} checked={s.clickToSeek} onChange={(v) => set({ clickToSeek: v })} />
            </div>
          </Section>

          <Section title={t("settings.shortcuts")} hint={t("settings.shortcutsHint")}>
            {shortcuts.map(({ field, label }) => (
              <ShortcutRow
                key={field}
                label={t(label)}
                value={s[field]}
                recording={recording === field}
                onStart={() => setRecording(field)}
                onStop={() => setRecording((r) => (r === field ? null : r))}
                onChange={(acc) => set({ [field]: acc })}
              />
            ))}
          </Section>

          <Section title={t("settings.models")}>
            {models.map(({ q, title, hint }) => {
              const installed = info.installed[q];
              const busy = download?.active && download.quality === q;
              const size = gb(MODEL_SIZE[q], lang, t("unit.gb"));
              return (
                <Row key={q} label={t(title)} hint={`${t(hint)} · ${size}`}>
                  {installed ? (
                    <span className="flex items-center gap-1.5 text-[13px] text-ok">
                      <Check size={15} strokeWidth={2.5} />
                      {t("settings.installed")}
                    </span>
                  ) : busy ? (
                    <div className="flex w-44 items-center gap-3">
                      <ProgressBar value={download.total ? download.received / download.total : 0} className="flex-1" />
                      <span className="w-9 text-right text-xs tabular-nums text-ink-soft">
                        {Math.round((download.total ? download.received / download.total : 0) * 100)} %
                      </span>
                    </div>
                  ) : (
                    <div className="flex items-center gap-3">
                      <span className="text-[13px] text-muted">{t("settings.notInstalled")}</span>
                      <Button size="sm" disabled={!!download?.active} onClick={() => startDownload(q)}>
                        {t("settings.download")}
                      </Button>
                    </div>
                  )}
                </Row>
              );
            })}
            {download?.error && !download.active && (
              <p className="bg-danger-soft px-5 py-2.5 text-[13px] text-danger">{t("setup.failed", { error: download.error })}</p>
            )}
          </Section>

          <CallsSection />

          <Section title={t("settings.interface")}>
            <Row label={t("settings.interface")}>
              <div className="w-56">
                <Select
                  value={s.uiLanguage ?? "system"}
                  onChange={(v) => set({ uiLanguage: v === "system" ? null : v })}
                  options={[
                    { value: "system", label: t("settings.system") },
                    { value: "fr", label: "Français" },
                    { value: "en", label: "English" },
                  ]}
                />
              </div>
            </Row>
          </Section>

          <AboutSection autoUpdate={s.autoUpdate} onAutoUpdate={(v) => set({ autoUpdate: v })} />
        </div>
      </div>
    </div>
  );
}

function AboutSection({ autoUpdate, onAutoUpdate }: { autoUpdate: boolean; onAutoUpdate: (v: boolean) => void }) {
  const { t } = useI18n();
  const { version, status, checkNow, restart } = useUpdater();
  const message =
    status.kind === "checking"
      ? t("settings.checking")
      : status.kind === "upToDate"
        ? t("settings.upToDate")
        : status.kind === "downloading"
          ? t("settings.downloading", { version: status.version })
          : status.kind === "error"
            ? t("settings.updateError")
            : null;
  return (
    <Section title={t("settings.about")} hint={t("settings.updatesHint")}>
      <Row label="Scribello" hint={version ? t("settings.version", { version }) : undefined}>
        {status.kind === "ready" ? (
          <Button size="sm" variant="primary" onClick={restart}>
            {t("update.restart")}
          </Button>
        ) : (
          <div className="flex items-center gap-3">
            {message && <span className="text-[13px] text-muted">{message}</span>}
            <Button size="sm" disabled={status.kind === "checking" || status.kind === "downloading"} onClick={() => checkNow(true)}>
              {t("settings.checkUpdates")}
            </Button>
          </div>
        )}
      </Row>
      <div className="border-b border-line px-5 py-4 last:border-b-0">
        <Toggle label={t("settings.autoUpdate")} checked={autoUpdate} onChange={onAutoUpdate} />
      </div>
    </Section>
  );
}


function CallsSection() {
  const { t, lang } = useI18n();
  const { info, saveCallSettings } = useApp();
  const [microphones, setMicrophones] = useState<MicInfo[]>([]);
  const [targets, setTargets] = useState<TranslationTarget[]>([]);
  const reloadTargets = useCallback(() => {
    api.translationTargets().then(setTargets, (e: unknown) => uiLog.error(`translation targets: ${String(e)}`));
  }, []);
  useEffect(() => {
    api.callMicrophones().then(setMicrophones, (e: unknown) => uiLog.error(`microphones: ${String(e)}`));
    reloadTargets();
  }, [reloadTargets]);
  if (!info) return null;
  const calls = info.settings.calls;
  const installed = targets.filter((x) => x.installed);
  const micValue = microphones.some((m) => m.id === calls.micId) ? (calls.micId ?? "") : "";
  const targetName = (code: string) => t(`lang.${code}` as Key); // every target code has a "lang.*" string (models.rs)

  return (
    <Section title={t("settings.calls")}>
      <Row label={t("settings.callMic")}>
        <div className="w-56">
          <Select
            value={micValue}
            onChange={(v) => saveCallSettings({ micId: v || null })}
            options={[{ value: "", label: t("call.micDefault") }, ...microphones.map((m) => ({ value: m.id, label: m.name }))]}
          />
        </div>
      </Row>
      <div className="border-b border-line px-5 py-4 last:border-b-0">
        <Toggle label={t("settings.callCaptions")} checked={calls.captions} onChange={(v) => saveCallSettings({ captions: v })} />
      </div>
      <Row label={t("settings.callTranslate")}>
        <div className="w-56">
          <Select
            value={calls.translateTo ?? ""}
            onChange={(v) => saveCallSettings({ translateTo: v || null })}
            options={[{ value: "", label: t("call.translateOff") }, ...targets.map((x) => ({ value: x.code, label: targetName(x.code) }))]}
          />
        </div>
      </Row>
      <Row label={t("settings.callShape")}>
        <div className="w-56">
          <Segmented<CaptionShape>
            value={calls.shape}
            onChange={(v) => saveCallSettings({ shape: v })}
            options={[
              { value: "bar", label: t("settings.shapeBar") },
              { value: "panel", label: t("settings.shapePanel") },
            ]}
          />
        </div>
      </Row>
      {installed.length === 0 ? (
        <Row label={t("settings.translationModels")} hint={t("settings.noTranslationModels")} />
      ) : (
        installed.map((x) => (
          <Row key={x.code} label={targetName(x.code)} hint={`${t("settings.translationModels")} · ${mb(x.size, lang, t("unit.mb"))}`}>
            <Button
              size="sm"
              variant="ghost"
              aria-label={`${t("settings.deleteModel")} ${targetName(x.code)}`}
              onClick={async () => {
                try {
                  await api.deleteTranslation(x.code);
                } catch (e) {
                  uiLog.error(`could not delete the translation model ${x.code}: ${String(e)}`);
                }
                reloadTargets();
              }}
            >
              {t("settings.deleteModel")}
            </Button>
          </Row>
        ))
      )}
    </Section>
  );
}
