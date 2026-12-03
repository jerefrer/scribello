// What the "record a call" sheet offers: microphones and translation targets.

import { useCallback, useEffect, useState } from "react";
import { api, type MicInfo, type TranslationTarget } from "../lib/api";
import { uiLog } from "../lib/log";

/** Loaded each time the sheet opens: a headset may have been plugged in since. */
export function useCallDevices(open: boolean) {
  const [microphones, setMicrophones] = useState<MicInfo[]>([]);
  const [targets, setTargets] = useState<TranslationTarget[]>([]);

  const reloadTargets = useCallback(() => {
    api.translationTargets().then(setTargets, (e: unknown) => uiLog.error(`translation targets: ${String(e)}`));
  }, []);

  useEffect(() => {
    if (!open) return;
    api.callMicrophones().then(setMicrophones, (e: unknown) => uiLog.error(`microphones: ${String(e)}`));
    reloadTargets();
  }, [open, reloadTargets]);

  return { microphones, targets, reloadTargets };
}
