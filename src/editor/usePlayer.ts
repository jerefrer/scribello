// Audio playback for the open transcript, through the Tauri asset protocol.

import { convertFileSrc } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";

export interface Player {
  audio: HTMLAudioElement;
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
  const audioRef = useRef<HTMLAudioElement>(null as unknown as HTMLAudioElement);
  if (!audioRef.current) audioRef.current = new Audio();
  const audio = audioRef.current;
  const [playing, setPlaying] = useState(false);
  const [duration, setDuration] = useState(0);
  const [time, setTime] = useState(0);
  const [rate, setRateState] = useState(1);

  useEffect(() => {
    audio.preload = "auto";
    audio.src = path ? convertFileSrc(path) : "";
    const onPlay = () => setPlaying(true);
    const onPause = () => setPlaying(false);
    const onMeta = () => setDuration(audio.duration || 0);
    const onTime = () => setTime(audio.currentTime);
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
      audio.removeAttribute("src");
      audio.load();
    };
  }, [audio, path]);

  const toggle = useCallback(() => {
    if (audio.paused) audio.play().catch(() => {});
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

  return { audio, playing, duration, rate, time, toggle, seek, skip, setRate };
}
