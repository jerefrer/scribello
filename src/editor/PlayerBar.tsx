import { Pause, Play, RotateCcw, RotateCw, Video } from "lucide-react";
import type { Settings } from "../lib/api";
import { clock } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { acceleratorLabel } from "../lib/shortcuts";
import type { Player } from "./usePlayer";

const RATES = [0.75, 1, 1.25, 1.5, 1.75, 2];

/** "Label (⌃⌥Space)" when a global shortcut is set. */
function withShortcut(label: string, accelerator: string | undefined) {
  return accelerator ? `${label} (${acceleratorLabel(accelerator)})` : label;
}

export function PlayerBar({
  player,
  settings,
  fallbackDuration,
  videoShown,
  onToggleVideo,
}: {
  player: Player;
  settings?: Settings;
  fallbackDuration: number;
  videoShown: boolean;
  onToggleVideo: () => void;
}) {
  const { t, lang } = useI18n();
  const skip = settings?.skipSeconds ?? 3;
  const duration = player.duration || fallbackDuration;
  const pct = duration ? (player.time / duration) * 100 : 0;
  const nextRate = () => player.setRate(RATES[(RATES.indexOf(player.rate) + 1) % RATES.length]);

  return (
    <div className="flex-none border-t border-line bg-panel/90 px-6 py-3 backdrop-blur">
      <div className="mx-auto flex max-w-[860px] items-center gap-4">
        <div className="flex items-center gap-1">
          <button
            onClick={() => player.skip(-skip)}
            title={withShortcut(t("player.back", { n: skip }), settings?.shortcutBack)}
            className="relative flex h-9 w-9 items-center justify-center rounded-full text-ink-soft hover:bg-sunk hover:text-ink"
          >
            <RotateCcw size={19} strokeWidth={1.8} />
            <span className="absolute translate-y-px text-[8.5px] font-semibold leading-none">{skip}</span>
          </button>
          <button
            onClick={player.toggle}
            title={withShortcut(player.playing ? t("player.pause") : t("player.play"), settings?.shortcutPlayPause)}
            className="flex h-11 w-11 items-center justify-center rounded-full bg-accent text-white shadow-sm transition-transform hover:bg-accent-strong active:scale-95"
          >
            {player.playing ? <Pause size={19} fill="currentColor" /> : <Play size={19} fill="currentColor" className="ml-0.5" />}
          </button>
          <button
            onClick={() => player.skip(skip)}
            title={withShortcut(t("player.forward", { n: skip }), settings?.shortcutForward)}
            className="relative flex h-9 w-9 items-center justify-center rounded-full text-ink-soft hover:bg-sunk hover:text-ink"
          >
            <RotateCw size={19} strokeWidth={1.8} />
            <span className="absolute translate-y-px text-[8.5px] font-semibold leading-none">{skip}</span>
          </button>
        </div>

        <span className="w-14 text-right text-xs tabular-nums text-ink-soft">{clock(player.time)}</span>
        <input
          type="range"
          className="scrubber flex-1"
          min={0}
          max={duration || 1}
          step={0.1}
          value={player.time}
          style={{ ["--pct" as string]: `${pct}%` }}
          onChange={(e) => player.seek(Number(e.target.value))}
        />
        <span className="w-14 text-xs tabular-nums text-muted">{clock(duration)}</span>

        {player.hasVideo && (
          <button
            onClick={onToggleVideo}
            title={videoShown ? t("player.hideVideo") : t("player.showVideo")}
            aria-label={videoShown ? t("player.hideVideo") : t("player.showVideo")}
            aria-pressed={videoShown}
            className={`flex h-7 w-8 items-center justify-center rounded-md border ${videoShown ? "border-accent bg-accent-soft text-accent" : "border-line text-ink-soft hover:bg-sunk"}`}
          >
            <Video size={15} strokeWidth={1.9} />
          </button>
        )}
        <button
          onClick={nextRate}
          title={t("player.speed")}
          className="h-7 min-w-12 rounded-md border border-line px-2 text-xs font-medium tabular-nums text-ink-soft hover:bg-sunk"
        >
          {player.rate.toLocaleString(lang)}×
        </button>
      </div>
    </div>
  );
}
