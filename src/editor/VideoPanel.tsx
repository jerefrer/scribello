// The picture of a video recording, in a small panel above the player bar.
//
// It shows the player's own media element rather than a second one, so the
// picture always matches the sound. The element stays attached while the
// panel is closed (only hidden): taking a playing element out of the page
// would pause it, and a hidden one draws nothing.

import { X } from "lucide-react";
import { useEffect, useRef } from "react";
import { useI18n } from "../lib/i18n";
import type { Player } from "./usePlayer";

export function VideoPanel({ player, open, onClose }: { player: Player; open: boolean; onClose: () => void }) {
  const { t } = useI18n();
  const slot = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const el = player.audio;
    el.className = "block h-auto w-full";
    slot.current?.appendChild(el);
  }, [player.audio]);

  return (
    <div
      className={`group absolute right-6 bottom-[84px] z-10 w-[360px] max-w-[45%] overflow-hidden rounded-xl bg-black shadow-lg ${open ? "" : "hidden"}`}
      aria-hidden={!open}
    >
      <div ref={slot} />
      <button
        onClick={onClose}
        title={t("player.hideVideo")}
        aria-label={t("player.hideVideo")}
        className="absolute top-2 right-2 flex h-7 w-7 items-center justify-center rounded-full bg-black/55 text-white opacity-0 transition-opacity group-hover:opacity-100 focus:opacity-100"
      >
        <X size={15} />
      </button>
    </div>
  );
}
