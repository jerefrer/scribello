// The live captions window: an always-on-top bar (or panel) over the call.
// Visual direction: quiet broadcast subtitles, white on a dark veil; the
// controls only appear under the pointer. With captions off, the same window
// is a small recording indicator: a red dot, the time and Stop.

import { useCallback, useEffect, useLayoutEffect, useReducer, useRef, useState, type ReactNode } from "react";
import { PanelRight, RectangleHorizontal, Square } from "lucide-react";
import { api, events, type AppInfo, type CallSettings } from "../lib/api";
import { clock } from "../lib/format";
import { I18nProvider, systemLanguage, useI18n, type UiLanguage } from "../lib/i18n";
import { uiLog } from "../lib/log";
import { placeForShape, saveCallSettings, watchWindowRect } from "./captionsHost";
import {
  barLines,
  captionsReducer,
  initialCaptions,
  MAX_TEXT_SIZE,
  MIN_TEXT_SIZE,
  nextTextSize,
  type Line,
} from "./captionsState";

/** The translation line, relative to the caption's size. */
const TRANSLATION_SCALE = 0.75;
/** How close to the bottom (px) still counts as "following" the panel. */
const FOLLOW_SLACK = 24;

/** What the window shows: the captions, or only the recording indicator. */
export type CaptionsMode = "captions" | "indicator";

/** The mode the Rust side opened the window in (`?mode=indicator`). */
export function captionsMode(search: string): CaptionsMode {
  return new URLSearchParams(search).get("mode") === "indicator" ? "indicator" : "captions";
}

export function CaptionsApp({ mode = "captions" }: { mode?: CaptionsMode }) {
  const feed = useCaptionsFeed();
  const [info, setInfo] = useState<AppInfo | null>(null);
  useEffect(() => {
    api.appInfo().then(setInfo, (e: unknown) => uiLog.error(`captions: no settings: ${String(e)}`));
  }, []);
  if (!info) return null;
  // Same choice as the main window (App.tsx).
  const lang = (info.settings.uiLanguage as UiLanguage | null) ?? systemLanguage(info.locale);
  return (
    <I18nProvider lang={lang}>
      {mode === "indicator" ? (
        <Indicator elapsed={feed.elapsed} />
      ) : (
        <Captions lines={feed.lines} elapsed={feed.elapsed} target={feed.target} initial={info.settings.calls} />
      )}
    </I18nProvider>
  );
}

/** Captions, translations and elapsed time, from the moment the window opens. */
function useCaptionsFeed() {
  const [state, dispatch] = useReducer(captionsReducer, initialCaptions);
  const [elapsed, setElapsed] = useState(0);
  const [target, setTarget] = useState<string | null>(null);
  useEffect(() => {
    let callId: string | null = null;
    const subs = [
      events.onCaption((caption) => dispatch({ type: "caption", caption })),
      events.onCaptionTranslation((translation) => {
        setTarget(translation.target);
        dispatch({ type: "translation", translation });
      }),
      events.onCallTick((id, seconds) => {
        // A new call in a window left open: start from a clean slate.
        if (callId !== null && callId !== id) dispatch({ type: "reset" });
        callId = id;
        setElapsed(seconds);
      }),
    ];
    return () => subs.forEach((s) => s.then((un) => un()));
  }, []);
  return { lines: state.lines, elapsed, target };
}

function Captions({
  lines,
  elapsed,
  target,
  initial,
}: {
  lines: Line[];
  elapsed: number;
  /** Language the captions are translated into, as the events say; null until the first translation. */
  target: string | null;
  initial: CallSettings;
}) {
  const { t } = useI18n();
  const [calls, setCalls] = useState(initial);
  // From the events, not the settings: the call may run untranslated (model
  // not downloaded, or a language other than English), and then no toggle.
  const code = target?.toUpperCase() ?? null;

  const change = useCallback((patch: Partial<CallSettings>) => {
    setCalls((c) => ({ ...c, ...patch }));
    saveCallSettings(patch);
  }, []);

  useEffect(() => {
    const un = watchWindowRect((window) => change({ window }));
    return () => {
      un.then((f) => f());
    };
  }, [change]);

  const switchShape = () => {
    const shape = calls.shape === "bar" ? "panel" : "bar";
    change({ shape });
    placeForShape(shape).catch((e: unknown) => uiLog.error(`captions: could not move the window: ${String(e)}`));
  };

  const shown = calls.shape === "bar" ? barLines(lines) : lines;
  return (
    <div className="group flex h-full flex-col overflow-hidden rounded-card bg-caption text-caption-ink">
      <div className="flex h-8 shrink-0 items-center gap-1 px-3 pt-1" data-tauri-drag-region>
        <RecordingTime elapsed={elapsed} />
        <div className="ml-auto flex items-center gap-0.5 opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100">
          {code && (
            <Control
              label={t(calls.showTranslation ? "captions.hideTranslation" : "captions.showTranslation", { code })}
              pressed={calls.showTranslation}
              onClick={() => change({ showTranslation: !calls.showTranslation })}
            >
              {code}
            </Control>
          )}
          <Control
            label={t("captions.smaller")}
            disabled={calls.textSize <= MIN_TEXT_SIZE}
            onClick={() => change({ textSize: nextTextSize(calls.textSize, -1) })}
          >
            A−
          </Control>
          <Control
            label={t("captions.larger")}
            disabled={calls.textSize >= MAX_TEXT_SIZE}
            onClick={() => change({ textSize: nextTextSize(calls.textSize, 1) })}
          >
            A+
          </Control>
          <Control label={t(calls.shape === "bar" ? "captions.asPanel" : "captions.asBar")} onClick={switchShape}>
            {calls.shape === "bar" ? <PanelRight size={15} /> : <RectangleHorizontal size={15} />}
          </Control>
          <StopButton />
        </div>
      </div>
      {calls.shape === "bar" ? (
        <div className="flex min-h-0 flex-1 flex-col justify-end overflow-hidden px-5 pb-3" data-tauri-drag-region="deep">
          {shown.length === 0 && <Waiting />}
          {shown.map((line, i) => (
            <CaptionLine
              key={line.utterance}
              line={line}
              size={calls.textSize}
              dim={shown.length > 1 && i === 0}
              showTranslation={calls.showTranslation}
            />
          ))}
        </div>
      ) : (
        <PanelLines lines={shown} size={calls.textSize} showTranslation={calls.showTranslation} />
      )}
    </div>
  );
}

/**
 * The recording indicator, shown when the call has no captions: a recording
 * must never go without a clear, constant sign. Its place is not saved: the
 * captions' saved place has their size.
 */
function Indicator({ elapsed }: { elapsed: number }) {
  const { t } = useI18n();
  return (
    <div
      role="group"
      aria-label={t("captions.indicator")}
      title={t("captions.indicator")}
      className="flex h-full items-center gap-2 rounded-full bg-caption px-4 text-caption-ink"
      data-tauri-drag-region
    >
      {/* Clicks on the time fall through to the drag region. */}
      <span className="pointer-events-none">
        <RecordingTime elapsed={elapsed} />
      </span>
      <span className="ml-auto">
        <StopButton />
      </span>
    </div>
  );
}

/** The pulsing red dot and the elapsed time. */
function RecordingTime({ elapsed }: { elapsed: number }) {
  const { t } = useI18n();
  return (
    <span role="timer" className="flex items-center gap-1.5 text-xs tabular-nums text-caption-soft" aria-label={t("captions.recording", { time: clock(elapsed) })}>
      <span className="pulse-soft h-2 w-2 rounded-full bg-rec" />
      <span aria-hidden>{clock(elapsed)}</span>
    </span>
  );
}

function StopButton() {
  const { t } = useI18n();
  const [stopping, setStopping] = useState(false);
  const stop = () => {
    setStopping(true);
    api.stopCall().catch((e: unknown) => {
      uiLog.error(`captions: stop failed: ${String(e)}`);
      setStopping(false);
    });
  };
  return (
    <button
      type="button"
      aria-label={t("captions.stopHint")}
      title={t("captions.stopHint")}
      disabled={stopping}
      onClick={stop}
      className="ml-1 inline-flex h-6 items-center gap-1.5 rounded-md bg-rec px-2 text-xs font-medium text-caption-ink hover:brightness-110 disabled:opacity-50"
    >
      <Square size={10} fill="currentColor" />
      {t("captions.stop")}
    </button>
  );
}

/** Every line, following the newest unless the user scrolled up to read. */
function PanelLines({ lines, size, showTranslation }: { lines: Line[]; size: number; showTranslation: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  const follow = useRef(true);
  useLayoutEffect(() => {
    const el = ref.current;
    if (el && follow.current) el.scrollTop = el.scrollHeight;
  }, [lines, size, showTranslation]);
  return (
    <div
      ref={ref}
      onScroll={(e) => {
        const el = e.currentTarget;
        follow.current = el.scrollHeight - el.scrollTop - el.clientHeight <= FOLLOW_SLACK;
      }}
      className="scroll min-h-0 flex-1 space-y-2 overflow-y-auto px-4 pb-3"
    >
      {lines.length === 0 && <Waiting />}
      {lines.map((line) => (
        <CaptionLine key={line.utterance} line={line} size={size} dim={false} showTranslation={showTranslation} />
      ))}
    </div>
  );
}

function CaptionLine({ line, size, dim, showTranslation }: { line: Line; size: number; dim: boolean; showTranslation: boolean }) {
  return (
    <div className="pt-1">
      {/* The size is the user's own choice (A−/A+), not a fixed style. */}
      <p style={{ fontSize: size }} className={`leading-snug ${dim ? "text-caption-soft" : ""} ${line.final ? "" : "opacity-70"}`}>
        {line.text}
      </p>
      {showTranslation && line.translation && (
        <p style={{ fontSize: size * TRANSLATION_SCALE }} className="leading-snug text-caption-soft">
          {line.translation}
        </p>
      )}
    </div>
  );
}

function Waiting() {
  const { t } = useI18n();
  return <p className="pb-2 text-sm text-caption-soft">{t("captions.waiting")}</p>;
}

function Control({
  label,
  pressed,
  disabled,
  onClick,
  children,
}: {
  label: string;
  pressed?: boolean;
  disabled?: boolean;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      aria-pressed={pressed}
      disabled={disabled}
      onClick={onClick}
      className={`inline-flex h-6 min-w-6 items-center justify-center rounded-md px-1.5 text-xs font-medium hover:bg-caption-control disabled:opacity-35 ${
        pressed === false ? "text-caption-soft line-through" : ""
      }`}
    >
      {children}
    </button>
  );
}
