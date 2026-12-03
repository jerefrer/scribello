import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect, useRef, useState } from "react";
import { FileAudio } from "lucide-react";
import { api, AUDIO_EXTENSIONS } from "./lib/api";
import { I18nProvider, systemLanguage, useI18n, type UiLanguage } from "./lib/i18n";
import { useApp } from "./state";
import { Sidebar } from "./components/Sidebar";
import { Home } from "./components/Home";
import { NewTranscriptionDialog } from "./components/NewTranscriptionDialog";
import { TranscriptView } from "./components/TranscriptView";
import { GlossaryPage } from "./components/GlossaryPage";
import { SettingsPage } from "./components/SettingsPage";
import { RecordCallSheet } from "./components/RecordCallDialog";
import { CallFailureSheet, QuitGuard } from "./components/CallRecording";

export default function App() {
  const { info } = useApp();
  const lang = (info?.settings.uiLanguage as UiLanguage | null) ?? systemLanguage(info?.locale);
  return (
    <I18nProvider lang={lang}>
      <Shell />
    </I18nProvider>
  );
}

function isAudio(path: string) {
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  return AUDIO_EXTENSIONS.includes(ext);
}

function Shell() {
  const { info, view, setPendingFiles } = useApp();
  const { t } = useI18n();
  const [dragging, setDragging] = useState(false);
  const ready = !!info?.installed.accurate || !!info?.installed.fast;

  // Files the app was opened with.
  const opened = useRef(false);
  useEffect(() => {
    if (!ready || opened.current) return;
    opened.current = true;
    api.initialFiles().then((files) => {
      const audio = files.filter(isAudio);
      if (audio.length) setPendingFiles(audio);
    });
  }, [ready, setPendingFiles]);

  // Files can be dropped anywhere in the window.
  useEffect(() => {
    const un = getCurrentWebview().onDragDropEvent((e) => {
      const p = e.payload;
      if (p.type === "enter" || p.type === "over") setDragging(true);
      else if (p.type === "leave") setDragging(false);
      else if (p.type === "drop") {
        setDragging(false);
        const files = p.paths.filter(isAudio);
        if (files.length && ready) setPendingFiles(files);
      }
    });
    return () => {
      un.then((f) => f());
    };
  }, [ready, setPendingFiles]);

  return (
    <div className="flex h-full">
      <Sidebar />
      <main className="relative flex min-w-0 flex-1 flex-col bg-paper">
        {view.kind === "home" && <Home />}
        {view.kind === "transcript" && <TranscriptView key={`${view.id}:${view.find ?? ""}`} id={view.id} find={view.find} />}
        {view.kind === "glossary" && <GlossaryPage />}
        {view.kind === "settings" && <SettingsPage />}
      </main>
      <NewTranscriptionDialog />
      <RecordCallSheet />
      <CallFailureSheet />
      <QuitGuard />
      {dragging && ready && (
        <div className="pointer-events-none fixed inset-3 z-40 flex items-center justify-center rounded-[22px] border-2 border-dashed border-accent bg-[rgb(251_248_243/0.88)]">
          <div className="fade-in flex flex-col items-center gap-3 text-accent">
            <FileAudio size={44} strokeWidth={1.5} />
            <span className="text-lg font-medium">{t("home.dropHere")}</span>
          </div>
        </div>
      )}
    </div>
  );
}
