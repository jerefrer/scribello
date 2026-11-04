import { useEffect, useMemo, useRef, useState } from "react";
import { Plus, Search, X } from "lucide-react";
import { api, type Glossary } from "../lib/api";
import { useI18n } from "../lib/i18n";
import { Button, IconButton, Modal } from "./ui";

/** Case- and diacritic-insensitive form used for searching only. */
function fold(s: string) {
  return s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

export function GlossaryPage() {
  const { t } = useI18n();
  const [glossary, setGlossary] = useState<Glossary | null>(null);
  const [draft, setDraft] = useState("");
  const [query, setQuery] = useState("");
  const [editing, setEditing] = useState<string | null>(null);
  const [editValue, setEditValue] = useState("");
  const [confirmReset, setConfirmReset] = useState(false);
  const fileRef = useRef<HTMLInputElement>(null);
  const editDone = useRef(false);

  useEffect(() => {
    api.getGlossary().then(setGlossary).catch(() => setGlossary({ terms: [], usage: {} }));
  }, []);

  const terms = glossary?.terms ?? [];
  const usage = glossary?.usage ?? {};

  /** Show the change at once, then adopt the glossary the backend returns. */
  async function persist(next: string[]) {
    setGlossary((g) => ({ terms: next, usage: g?.usage ?? {} }));
    try {
      setGlossary(await api.setGlossary(next));
    } catch {
      /* keep the optimistic state; the next change retries persistence */
    }
  }

  function add() {
    const term = draft.trim();
    if (!term) return;
    setDraft("");
    if (terms.includes(term)) return;
    persist([term, ...terms]);
  }

  function remove(term: string) {
    persist(terms.filter((x) => x !== term));
  }

  function startEdit(term: string) {
    editDone.current = false;
    setEditing(term);
    setEditValue(term);
  }

  function commitEdit() {
    if (editDone.current || editing === null) return;
    editDone.current = true;
    const original = editing;
    const value = editValue.trim();
    setEditing(null);
    if (value === original) return;
    if (!value) return remove(original);
    if (terms.includes(value)) return;
    persist(terms.map((x) => (x === original ? value : x)));
  }

  function cancelEdit() {
    editDone.current = true;
    setEditing(null);
  }

  async function importFile(file: File) {
    const text = await file.text();
    const known = new Set(terms);
    const added: string[] = [];
    for (const raw of text.split(/[\r\n,;\t]+/)) {
      const term = raw.trim();
      if (term && !known.has(term)) {
        known.add(term);
        added.push(term);
      }
    }
    if (added.length) persist([...terms, ...added]);
  }

  async function reset() {
    setConfirmReset(false);
    persist(await api.defaultGlossary());
  }

  const q = fold(query.trim());
  const shown = useMemo(() => (q ? terms.filter((x) => fold(x).includes(q)) : terms), [terms, q]);

  return (
    <div className="flex h-full flex-col">
      <div className="drag h-[52px] flex-none" data-tauri-drag-region />
      <div className="scroll min-h-0 flex-1 overflow-y-auto pb-12">
        <div className="fade-in mx-auto max-w-[680px] px-10">
          <h1 className="font-serif text-[26px] font-medium tracking-tight text-ink">{t("glossary.title")}</h1>
          <p className="mt-2 text-[14.5px] leading-relaxed text-ink-soft">{t("glossary.intro")}</p>
          <p className="mt-1.5 text-xs leading-relaxed text-muted">{t("glossary.priority")}</p>

          <div className="mt-6 flex gap-2">
            <input
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && !e.nativeEvent.isComposing && add()}
              placeholder={t("glossary.placeholder")}
              className="h-10 min-w-0 flex-1 rounded-lg border border-line bg-panel px-3 font-serif text-[15px] text-ink outline-none placeholder:font-sans placeholder:text-[13.5px] placeholder:text-muted focus:border-accent"
            />
            <Button variant="primary" size="lg" className="h-10" onClick={add} disabled={!draft.trim()}>
              <Plus size={16} />
              {t("glossary.add")}
            </Button>
          </div>

          <div className="mt-6 flex items-center gap-3">
            <div className="relative flex-1">
              <Search size={14} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted" />
              <input
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder={t("glossary.search")}
                className="h-9 w-full rounded-lg border border-line bg-panel pl-9 pr-3 text-sm text-ink outline-none placeholder:text-muted focus:border-accent"
              />
            </div>
            <span className="flex-none text-[13px] tabular-nums text-muted">{t("glossary.count", { n: terms.length })}</span>
          </div>

          <div className="mt-3 overflow-hidden rounded-[14px] bg-panel shadow-[var(--shadow-card)]">
            {shown.length === 0 ? (
              <p className="px-5 py-8 text-center text-[13.5px] text-muted">
                {glossary && (terms.length === 0 ? t("glossary.empty") : t("glossary.noMatch"))}
              </p>
            ) : (
              shown.map((term) => (
                <div
                  key={term}
                  className="group flex h-10 items-center gap-3 border-b border-line px-4 last:border-b-0 hover:bg-paper"
                >
                  {editing === term ? (
                    <input
                      autoFocus
                      value={editValue}
                      onChange={(e) => setEditValue(e.target.value)}
                      onFocus={(e) => e.currentTarget.select()}
                      onBlur={commitEdit}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" && !e.nativeEvent.isComposing) commitEdit();
                        else if (e.key === "Escape") {
                          e.stopPropagation();
                          cancelEdit();
                        }
                      }}
                      className="h-8 min-w-0 flex-1 rounded-md border border-accent bg-panel px-2 font-serif text-[15.5px] text-ink outline-none"
                    />
                  ) : (
                    <span
                      onDoubleClick={() => startEdit(term)}
                      title={t("glossary.editHint")}
                      className="min-w-0 flex-1 truncate font-serif text-[15.5px] text-ink"
                    >
                      {term}
                    </span>
                  )}
                  {(usage[term] ?? 0) > 0 && editing !== term && (
                    <span className="flex-none text-xs tabular-nums text-muted">{t("glossary.used", { n: usage[term] })}</span>
                  )}
                  <IconButton
                    label={t("glossary.remove")}
                    onClick={() => remove(term)}
                    className="h-7 w-7 flex-none opacity-0 focus-visible:opacity-100 group-hover:opacity-100"
                  >
                    <X size={15} />
                  </IconButton>
                </div>
              ))
            )}
          </div>

          <div className="mt-5 flex items-center gap-2">
            <Button variant="secondary" onClick={() => fileRef.current?.click()}>
              {t("glossary.import")}
            </Button>
            <Button variant="ghost" onClick={() => setConfirmReset(true)}>
              {t("glossary.reset")}
            </Button>
            <input
              ref={fileRef}
              type="file"
              accept=".txt,.csv"
              className="hidden"
              onChange={(e) => {
                const file = e.target.files?.[0];
                e.target.value = "";
                if (file) importFile(file);
              }}
            />
          </div>
        </div>
      </div>

      <Modal open={confirmReset} onClose={() => setConfirmReset(false)} width={420}>
        <div className="p-6">
          <p className="text-[15px] leading-relaxed text-ink">{t("glossary.resetConfirm")}</p>
          <div className="mt-6 flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setConfirmReset(false)}>
              {t("new.cancel")}
            </Button>
            <Button variant="primary" onClick={reset}>
              {t("glossary.restore")}
            </Button>
          </div>
        </div>
      </Modal>
    </div>
  );
}
