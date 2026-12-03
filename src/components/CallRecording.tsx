// The call being recorded, as the main window shows it: the sidebar row, its
// entry's page, a failure sheet, and the question asked before quitting.

import { useEffect, useState } from "react";
import { exit } from "@tauri-apps/plugin-process";
import { Square } from "lucide-react";
import { events, type Meta } from "../lib/api";
import { clock } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { uiLog } from "../lib/log";
import { useApp } from "../state";
import { CallError } from "./RecordCallDialog";
import { Button, Modal } from "./ui";

/** Seconds since the call `id` started, as its ticks say. */
export function useCallElapsed(id: string) {
  const [elapsed, setElapsed] = useState(0);
  useEffect(() => {
    const sub = events.onCallTick((tickId, seconds) => tickId === id && setElapsed(seconds));
    return () => {
      sub.then((un) => un());
    };
  }, [id]);
  return elapsed;
}

function StopButton({ size = "sm" }: { size?: "sm" | "md" }) {
  const { t } = useI18n();
  const { stopCall } = useApp();
  const [stopping, setStopping] = useState(false);
  return (
    <Button
      size={size}
      variant="danger"
      disabled={stopping}
      title={t("captions.stopHint")}
      aria-label={t("captions.stopHint")}
      onClick={async () => {
        setStopping(true);
        await stopCall();
        setStopping(false);
      }}
    >
      <Square size={10} fill="currentColor" />
      {t("call.stop")}
    </Button>
  );
}

/** Sidebar row: "Recording…", the elapsed time, and Stop. */
export function RecordingRow({ meta }: { meta: Meta }) {
  const { t } = useI18n();
  const { setView } = useApp();
  const elapsed = useCallElapsed(meta.id);
  return (
    <div className="fade-in mx-3 mt-3 flex items-center gap-2.5 rounded-xl border border-danger/25 bg-danger-soft/60 py-2 pl-3 pr-2">
      <button onClick={() => setView({ kind: "transcript", id: meta.id })} className="flex min-w-0 flex-1 items-center gap-2 text-left">
        <span className="pulse-soft h-2 w-2 flex-none rounded-full bg-rec" />
        <span className="truncate text-[13px] font-medium text-ink">{t("call.recording")}</span>
        <span className="text-[12.5px] tabular-nums text-ink-soft">{clock(elapsed)}</span>
      </button>
      <StopButton />
    </div>
  );
}

/** The page of the entry being recorded: no editor, no delete, only Stop. */
export function RecordingView({ meta }: { meta: Meta }) {
  const { t } = useI18n();
  const elapsed = useCallElapsed(meta.id);
  return (
    <div className="flex h-full flex-col">
      <div className="flex h-[52px] flex-none items-center border-b border-line px-6" data-tauri-drag-region="deep">
        <div className="min-w-0 flex-1 truncate px-1.5 text-[14.5px] font-medium">{meta.title}</div>
      </div>
      <div className="flex flex-1 items-center justify-center px-10 pb-16">
        <div className="fade-in max-w-[420px] text-center">
          <div className="flex items-center justify-center gap-2.5">
            <span className="pulse-soft h-2.5 w-2.5 rounded-full bg-rec" />
            <span className="font-serif text-[22px] font-medium tracking-tight">{t("call.recordingTitle")}</span>
          </div>
          <div className="mt-3 text-[28px] font-light tabular-nums text-ink">{clock(elapsed)}</div>
          <p className="mt-3 text-[14px] leading-relaxed text-ink-soft">{t("call.recordingBody")}</p>
          <div className="mt-6">
            <StopButton size="md" />
          </div>
        </div>
      </div>
    </div>
  );
}

/** A recording that stopped on an error (a refused permission, a lost device). */
export function CallFailureSheet() {
  const { t } = useI18n();
  const { callFailure, setCallFailure } = useApp();
  if (!callFailure) return null;
  const close = () => setCallFailure(null);
  return (
    <Modal open onClose={close} width={440}>
      <div className="p-6">
        <CallError title={t("call.failed")} message={callFailure.message} />
        <div className="mt-6 flex justify-end">
          <Button variant="primary" onClick={close}>
            {t("call.close")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

/**
 * Closing the main window or choosing Quit while a call is recorded asks
 * first; confirmed, the call is stopped (call.wav finished) before exiting.
 */
export function QuitGuard() {
  const { t } = useI18n();
  const { recording, stopCall } = useApp();
  const [asking, setAsking] = useState(false);
  const [quitting, setQuitting] = useState(false);

  useEffect(() => {
    // Sent instead of closing the window or quitting, only while a call is recorded (lib.rs).
    const sub = events.onQuitRequested(() => setAsking(true));
    return () => {
      sub.then((un) => un());
    };
  }, []);

  if (!asking) return null;
  const quit = async () => {
    setQuitting(true);
    // A failed stop keeps the app open, with the failure sheet: quitting
    // anyway could cut the recording.
    if (recording && !(await stopCall())) {
      setQuitting(false);
      setAsking(false);
      return;
    }
    try {
      await exit(0);
    } catch (e) {
      uiLog.error(`could not quit: ${String(e)}`);
      setQuitting(false);
    }
  };
  return (
    <Modal open onClose={() => !quitting && setAsking(false)} width={420}>
      <div className="p-6">
        <p className="text-[15px] font-medium leading-relaxed text-ink">{t("quit.title")}</p>
        <p className="mt-2 text-[13.5px] leading-relaxed text-ink-soft">{t("quit.body")}</p>
        <div className="mt-6 flex justify-end gap-2">
          <Button variant="ghost" disabled={quitting} onClick={() => setAsking(false)}>
            {t("quit.no")}
          </Button>
          <Button variant="danger" disabled={quitting} onClick={quit}>
            {t("quit.yes")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}
