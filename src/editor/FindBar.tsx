import type { Editor } from "@tiptap/react";
import { useEffect, useRef, useState } from "react";
import { ChevronDown, ChevronUp, X } from "lucide-react";
import { useI18n } from "../lib/i18n";
import { replaceAll, searchKey, setSearch } from "./extensions";
import { Button, IconButton } from "../components/ui";

export function FindBar({ editor, onClose }: { editor: Editor; onClose: () => void }) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [replacement, setReplacement] = useState("");
  const [, force] = useState(0);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    input.current?.focus();
    const rerender = () => force((n) => n + 1);
    editor.on("transaction", rerender);
    return () => {
      editor.off("transaction", rerender);
      setSearch(editor.view, "");
    };
  }, [editor]);

  const state = searchKey.getState(editor.state);
  const count = state?.matches.length ?? 0;
  const current = state?.current ?? 0;

  const go = (delta: number) => {
    if (!count) return;
    const next = (current + delta + count) % count;
    setSearch(editor.view, query, next);
    const m = searchKey.getState(editor.state)?.matches[next];
    if (m) {
      const el = editor.view.domAtPos(m.from).node as HTMLElement;
      (el.nodeType === 3 ? el.parentElement : el)?.scrollIntoView({ block: "center", behavior: "smooth" });
    }
  };

  return (
    <div className="fade-in flex flex-none items-center gap-2 border-b border-line bg-panel px-6 py-2">
      <input
        ref={input}
        value={query}
        placeholder={t("editor.find")}
        onChange={(e) => {
          setQuery(e.target.value);
          setSearch(editor.view, e.target.value, 0);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter") go(e.shiftKey ? -1 : 1);
          if (e.key === "Escape") onClose();
        }}
        className="h-8 w-56 rounded-md border border-line bg-paper px-2.5 text-sm outline-none focus:border-accent"
      />
      <span className="w-24 text-xs tabular-nums text-muted">
        {query ? (count ? `${current + 1} / ${count}` : t("editor.noMatch")) : ""}
      </span>
      <IconButton label="↑" onClick={() => go(-1)} disabled={!count}>
        <ChevronUp size={16} />
      </IconButton>
      <IconButton label="↓" onClick={() => go(1)} disabled={!count}>
        <ChevronDown size={16} />
      </IconButton>
      <input
        value={replacement}
        placeholder={t("editor.replace")}
        onChange={(e) => setReplacement(e.target.value)}
        onKeyDown={(e) => e.key === "Escape" && onClose()}
        className="ml-3 h-8 w-56 rounded-md border border-line bg-paper px-2.5 text-sm outline-none focus:border-accent"
      />
      <Button size="sm" disabled={!count} onClick={() => replaceAll(editor.view, query, replacement)}>
        {t("editor.replaceAll")}
      </Button>
      <div className="flex-1" />
      <IconButton label="Esc" onClick={onClose}>
        <X size={16} />
      </IconButton>
    </div>
  );
}
