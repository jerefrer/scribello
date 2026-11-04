import type { Editor } from "@tiptap/react";
import { useEffect, useRef, useState } from "react";
import { ChevronDown, ChevronUp, X } from "lucide-react";
import { useI18n } from "../lib/i18n";
import { replaceAll, searchKey, setSearch } from "./extensions";
import { Button, IconButton } from "../components/ui";

export function FindBar({ editor, initialQuery = "", onClose }: { editor: Editor; initialQuery?: string; onClose: () => void }) {
  const { t } = useI18n();
  const [query, setQuery] = useState(initialQuery);
  const [replacement, setReplacement] = useState("");
  const [, force] = useState(0);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    input.current?.focus();
    if (initialQuery) {
      setSearch(editor.view, initialQuery, 0);
      reveal(0);
    }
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
    reveal(next);
  };

  function reveal(index: number) {
    const m = searchKey.getState(editor.state)?.matches[index];
    if (m) {
      const el = editor.view.domAtPos(m.from).node as HTMLElement;
      (el.nodeType === 3 ? el.parentElement : el)?.scrollIntoView({ block: "center", behavior: "smooth" });
    }
  }

  return (
    <div className="fade-in flex-none border-b border-line bg-panel py-2">
      {/* Same column as the transcript text, so the bar does not spread across wide windows. */}
      <div className="mx-auto flex max-w-[720px] items-center gap-1.5 px-10">
        {/* The match counter sits inside the field, as in browsers, and takes only the room it needs. */}
        <div className="flex h-8 min-w-0 flex-[3] items-center rounded-md border border-line bg-paper pr-2.5 focus-within:border-accent">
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
            className="h-full min-w-0 flex-1 bg-transparent pl-2.5 text-sm outline-none"
          />
          <span className="flex-none pl-2 text-xs tabular-nums whitespace-nowrap text-muted">
            {query ? (count ? `${current + 1} / ${count}` : t("editor.noMatch")) : ""}
          </span>
        </div>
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
          className="ml-2 h-8 min-w-0 flex-[2] rounded-md border border-line bg-paper px-2.5 text-sm outline-none focus:border-accent"
        />
        <Button
          size="sm"
          className="h-8 flex-none whitespace-nowrap"
          disabled={!count}
          onClick={() => replaceAll(editor.view, query, replacement)}
        >
          {t("editor.replaceAll")}
        </Button>
        <IconButton label="Esc" className="ml-1 flex-none" onClick={onClose}>
          <X size={16} />
        </IconButton>
      </div>
    </div>
  );
}
