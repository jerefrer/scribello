import { save } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { Captions, FileText, FileType2 } from "lucide-react";
import { api } from "../lib/api";
import type { ExportDoc } from "../lib/doc";
import { toDocx, toSrt, toText } from "../lib/export";
import { useI18n } from "../lib/i18n";
import { Modal, Toggle } from "../components/ui";

type Format = "docx" | "txt" | "srt";

export function ExportDialog({ open, onClose, build }: { open: boolean; onClose: () => void; build: () => ExportDoc }) {
  const { t } = useI18n();
  const [timestamps, setTimestamps] = useState(false);
  const [speakers, setSpeakers] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const run = async (format: Format) => {
    setError(null);
    const doc = build();
    const name = (doc.title || "transcription").replace(/[\\/:*?"<>|]/g, "-");
    const path = await save({ defaultPath: `${name}.${format}`, filters: [{ name: format.toUpperCase(), extensions: [format] }] });
    if (!path) return;
    try {
      const opts = { timestamps, speakers };
      const bytes =
        format === "docx"
          ? await toDocx(doc, opts)
          : new TextEncoder().encode(format === "txt" ? toText(doc, opts) : toSrt(doc));
      await api.writeFile(path, bytes);
      onClose();
    } catch (e) {
      setError(String(e));
    }
  };

  const choice = (format: Format, icon: React.ReactNode, label: string, ext: string) => (
    <button
      onClick={() => run(format)}
      className="flex flex-1 flex-col items-center gap-2 rounded-xl border border-line bg-panel px-3 py-5 transition-colors hover:border-accent hover:bg-accent-soft/40"
    >
      <span className="text-accent">{icon}</span>
      <span className="text-sm font-medium">{label}</span>
      <span className="text-[11px] text-muted">{ext}</span>
    </button>
  );

  return (
    <Modal open={open} onClose={onClose} width={480}>
      <div className="p-7">
        <h2 className="font-serif text-[22px] font-medium tracking-tight">{t("export.title")}</h2>
        <div className="mt-5 flex gap-3">
          {choice("docx", <FileType2 size={26} strokeWidth={1.5} />, t("export.word"), ".docx")}
          {choice("txt", <FileText size={26} strokeWidth={1.5} />, t("export.text"), ".txt")}
          {choice("srt", <Captions size={26} strokeWidth={1.5} />, t("export.srt"), ".srt")}
        </div>
        <div className="mt-6 space-y-3">
          <Toggle checked={speakers} onChange={setSpeakers} label={t("export.speakers")} />
          <Toggle checked={timestamps} onChange={setTimestamps} label={t("export.timestamps")} />
        </div>
        {error && <p className="mt-4 text-[13px] text-danger">{error}</p>}
      </div>
    </Modal>
  );
}
