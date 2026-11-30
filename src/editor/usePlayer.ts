// Audio playback for the open transcript, through the Tauri asset protocol.

import { convertFileSrc } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";
import { uiLog } from "../lib/log";

export interface Player {
  /** A video element, which plays audio-only files too; shown only when the user asks. */
  audio: HTMLVideoElement;
  /** The file has pictures, not just sound. */
  hasVideo: boolean;
  playing: boolean;
  duration: number;
  rate: number;
  /** Re-rendered at most a few times a second; read `audio.currentTime` for precision. */
  time: number;
  toggle: () => void;
  seek: (t: number) => void;
  skip: (delta: number) => void;
  setRate: (r: number) => void;
}

export function usePlayer(path: string | null): Player {
  const audioRef = useRef<HTMLVideoElement>(null as unknown as HTMLVideoElement);
  if (!audioRef.current) {
    audioRef.current = document.createElement("video");
    audioRef.current.playsInline = true;
  }
  const audio = audioRef.current;
  const [playing, setPlaying] = useState(false);
  const [duration, setDuration] = useState(0);
  const [hasVideo, setHasVideo] = useState(false);
  const [time, setTime] = useState(0);
  const [rate, setRateState] = useState(1);

  useEffect(() => {
    audio.preload = "auto";
    setHasVideo(false);
    // media:// serves the file in pieces; asset:// read a long video whole and the player gave up.
    audio.src = path ? convertFileSrc(path, "media") : "";
    const onPlay = () => setPlaying(true);
    const onPause = () => setPlaying(false);
    const onMeta = () => {
      setDuration(audio.duration || 0);
      setHasVideo(audio.videoWidth > 0);
    };
    const onTime = () => setTime(audio.currentTime);
    // Media errors are otherwise silent: the play button just does nothing.
    const onError = () => {
      if (!audio.getAttribute("src")) return; // the source was cleared on purpose
      uiLog.error(`audio error ${audio.error?.code ?? "?"} (${audio.error?.message || "no message"}) for ${path}`);
    };
    audio.addEventListener("error", onError);
    audio.addEventListener("play", onPlay);
    audio.addEventListener("pause", onPause);
    audio.addEventListener("ended", onPause);
    audio.addEventListener("loadedmetadata", onMeta);
    audio.addEventListener("timeupdate", onTime);
    return () => {
      audio.pause();
      audio.removeEventListener("play", onPlay);
      audio.removeEventListener("pause", onPause);
      audio.removeEventListener("ended", onPause);
      audio.removeEventListener("loadedmetadata", onMeta);
      audio.removeEventListener("timeupdate", onTime);
      audio.removeEventListener("error", onError);
      audio.removeAttribute("src");
      audio.load();
    };
  }, [audio, path]);

  const toggle = useCallback(() => {
    if (audio.paused) audio.play().catch((e: unknown) => uiLog.error(`audio play refused: ${String(e)}`));
    else audio.pause();
  }, [audio]);

  const seek = useCallback(
    (t: number) => {
      audio.currentTime = Math.max(0, Math.min(t, audio.duration || t));
      setTime(audio.currentTime);
    },
    [audio],
  );

  const skip = useCallback((delta: number) => seek(audio.currentTime + delta), [audio, seek]);

  const setRate = useCallback(
    (r: number) => {
      audio.playbackRate = r;
      setRateState(r);
    },
    [audio],
  );

  return { audio, hasVideo, playing, duration, rate, time, toggle, seek, skip, setRate };
}
