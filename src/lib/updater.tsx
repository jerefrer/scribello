// Automatic updates: check quietly, download in the background, then offer a
// one-click restart. Nothing interrupts the user; a failed check is silent.

import { getVersion } from "@tauri-apps/api/app";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { useApp } from "../state";

export type UpdateStatus =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "upToDate" }
  | { kind: "downloading"; version: string; fraction: number }
  | { kind: "ready"; version: string }
  | { kind: "error" };

interface Updater {
  version: string | null;
  status: UpdateStatus;
  /** Checks now; `manual` reports "up to date" and errors instead of staying quiet. */
  checkNow: (manual?: boolean) => Promise<void>;
  restart: () => Promise<void>;
}

const Ctx = createContext<Updater | null>(null);

const FIRST_CHECK_MS = 5_000;
const CHECK_EVERY_MS = 6 * 60 * 60 * 1000;

export function UpdaterProvider({ children }: { children: ReactNode }) {
  const { info } = useApp();
  // Unknown until settings load; automatic checks wait for them.
  const auto = info ? info.settings.autoUpdate : null;
  const [version, setVersion] = useState<string | null>(null);
  const [status, setStatus] = useState<UpdateStatus>({ kind: "idle" });
  const pending = useRef<Update | null>(null);
  const busy = useRef(false);

  const checkNow = useCallback(async (manual = false) => {
    if (busy.current || pending.current) return;
    busy.current = true;
    if (manual) setStatus({ kind: "checking" });
    try {
      const update = await check();
      if (!update) {
        setStatus(manual ? { kind: "upToDate" } : { kind: "idle" });
        return;
      }
      let total = 0;
      let received = 0;
      setStatus({ kind: "downloading", version: update.version, fraction: 0 });
      await update.download((e) => {
        if (e.event === "Started") total = e.data.contentLength ?? 0;
        else if (e.event === "Progress") {
          received += e.data.chunkLength;
          if (total) setStatus({ kind: "downloading", version: update.version, fraction: received / total });
        }
      });
      pending.current = update;
      setStatus({ kind: "ready", version: update.version });
    } catch (err) {
      console.warn("update check failed", err);
      setStatus(manual ? { kind: "error" } : { kind: "idle" });
    } finally {
      busy.current = false;
    }
  }, []);

  const restart = useCallback(async () => {
    if (!pending.current) return;
    await pending.current.install();
    await relaunch();
  }, []);

  useEffect(() => {
    getVersion().then(setVersion).catch(() => {});
  }, []);

  useEffect(() => {
    if (!auto) return;
    const first = window.setTimeout(() => checkNow(), FIRST_CHECK_MS);
    const every = window.setInterval(() => checkNow(), CHECK_EVERY_MS);
    return () => {
      window.clearTimeout(first);
      window.clearInterval(every);
    };
  }, [auto, checkNow]);

  return <Ctx.Provider value={{ version, status, checkNow, restart }}>{children}</Ctx.Provider>;
}

export function useUpdater() {
  const u = useContext(Ctx);
  if (!u) throw new Error("useUpdater outside UpdaterProvider");
  return u;
}
