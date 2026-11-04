// System-wide playback shortcuts, active while a transcript is open, so the
// audio can be driven while typing in another app (Word, Pages…).

import { register, unregister } from "@tauri-apps/plugin-global-shortcut";
import { useEffect, useRef } from "react";
import type { Settings } from "../lib/api";
import type { Player } from "./usePlayer";

export function useGlobalShortcuts(player: Player, settings: Settings | undefined) {
  const playerRef = useRef(player);
  playerRef.current = player;

  useEffect(() => {
    if (!settings) return;
    const skip = settings.skipSeconds;
    const bindings: [string, () => void][] = [
      [settings.shortcutPlayPause, () => playerRef.current.toggle()],
      [settings.shortcutBack, () => playerRef.current.skip(-skip)],
      [settings.shortcutForward, () => playerRef.current.skip(skip)],
    ];
    const registered: string[] = [];
    let disposed = false;
    (async () => {
      for (const [accelerator, action] of bindings) {
        if (!accelerator) continue;
        try {
          await register(accelerator, (e) => {
            if (e.state === "Pressed") action();
          });
          if (disposed) await unregister(accelerator);
          else registered.push(accelerator);
        } catch (err) {
          // Another app may own the combination; the in-app buttons still work.
          console.warn(`shortcut ${accelerator} unavailable`, err);
        }
      }
    })();
    return () => {
      disposed = true;
      registered.forEach((a) => unregister(a).catch(() => {}));
    };
  }, [settings?.shortcutPlayPause, settings?.shortcutBack, settings?.shortcutForward, settings?.skipSeconds]); // eslint-disable-line react-hooks/exhaustive-deps
}
