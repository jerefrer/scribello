// Keyboard media keys (and headset / Control Center buttons) through the
// Media Session API. Play/pause already reaches the <audio> element by
// default; previous and next do nothing unless a page claims them, so they
// are mapped to skipping back and forward by the configured amount.

import { useEffect, useRef } from "react";
import type { Player } from "./usePlayer";

export type MediaKeysTarget = Pick<MediaSession, "setActionHandler">;

/**
 * Bind the skip actions on `session`; returns a function that unbinds them.
 * Both the track and the seek actions are claimed: macOS maps the ⏮/⏭ keys to
 * the former, headsets and Control Center often send the latter.
 */
export function bindMediaKeys(session: MediaKeysTarget, skip: (delta: number) => void, seconds: number): () => void {
  const actions: [MediaSessionAction, number][] = [
    ["previoustrack", -seconds],
    ["seekbackward", -seconds],
    ["nexttrack", seconds],
    ["seekforward", seconds],
  ];
  const bound: MediaSessionAction[] = [];
  for (const [action, delta] of actions) {
    try {
      session.setActionHandler(action, () => skip(delta));
      bound.push(action);
    } catch {
      // The engine may not support this action; the others still work.
    }
  }
  return () => {
    for (const action of bound) {
      try {
        session.setActionHandler(action, null);
      } catch {
        // Unbinding an action that was accepted moments ago cannot meaningfully fail.
      }
    }
  };
}

/** Claim the media keys while a transcript is open. */
export function useMediaKeys(player: Player, skipSeconds: number | undefined) {
  const playerRef = useRef(player);
  playerRef.current = player;

  useEffect(() => {
    const session = typeof navigator !== "undefined" ? navigator.mediaSession : undefined;
    if (!session || !skipSeconds) return;
    return bindMediaKeys(session, (delta) => playerRef.current.skip(delta), skipSeconds);
  }, [skipSeconds]);
}
