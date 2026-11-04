import { useEditor, EditorContent, type Editor } from "@tiptap/react";
import Text from "@tiptap/extension-text";
import { UndoRedo } from "@tiptap/extensions";
import type { JSONContent } from "@tiptap/core";
import { forwardRef, useEffect, useImperativeHandle, useMemo, useRef, useState } from "react";
import { Undo2 } from "lucide-react";
import { useI18n } from "../lib/i18n";
import {
  SearchHighlight,
  indexWords,
  refreshLabels,
  setActiveWord,
  SpeakerParagraph,
  TranscriptBehaviour,
  TranscriptDocument,
  activeWord,
  WordMark,
  type WordSpan,
} from "./extensions";
import type { Player } from "./usePlayer";
import { Button, Popover } from "../components/ui";

export const SPEAKER_COLORS = [
  "var(--color-sp1)",
  "var(--color-sp2)",
  "var(--color-sp3)",
  "var(--color-sp4)",
  "var(--color-sp5)",
  "var(--color-sp6)",
];

export interface EditorHandle {
  editor: Editor | null;
  flush: () => void;
}

interface Props {
  initial: JSONContent;
  player: Player;
  speakerNames: string[];
  onSpeakerNames: (names: string[]) => void;
  onSave: (doc: JSONContent) => void;
  clickToSeek: boolean;
}

/** Ignore playback-following for this long after the user scrolls. */
const FOLLOW_PAUSE_MS = 4000;

export const TranscriptEditor = forwardRef<EditorHandle, Props>(function TranscriptEditor(
  { initial, player, speakerNames, onSpeakerNames, onSave, clickToSeek },
  ref,
) {
  const { t } = useI18n();
  const namesRef = useRef(speakerNames);
  namesRef.current = speakerNames;
  const clickRef = useRef(clickToSeek);
  clickRef.current = clickToSeek;
  const playerRef = useRef(player);
  playerRef.current = player;
  const [speakerMenu, setSpeakerMenu] = useState<{ pos: number; speaker: number; rect: DOMRect } | null>(null);

  const saveTimer = useRef<number | null>(null);
  const dirty = useRef(false);
  const onSaveRef = useRef(onSave);
  onSaveRef.current = onSave;
  const editorRef = useRef<Editor | null>(null);
  const words = useRef<WordSpan[]>([]);
  /** Start of the word last clicked, kept highlighted through an imprecise seek. */
  const seekPin = useRef<number | null>(null);
  const wordsDirty = useRef(true);

  const extensions = useMemo(
    () => [
      TranscriptDocument,
      SpeakerParagraph,
      Text,
      WordMark,
      UndoRedo,
      SearchHighlight,
      TranscriptBehaviour.configure({
        speakerName: (i) => namesRef.current[i]?.trim() || t("editor.speaker", { n: i + 1 }),
        speakerColor: (i) => SPEAKER_COLORS[i % SPEAKER_COLORS.length],
        onSeek: (time) => {
          seekPin.current = time;
          playerRef.current.seek(time);
        },
        onSpeakerClick: (pos, speaker, rect) => setSpeakerMenu({ pos, speaker, rect }),
        clickToSeek: () => clickRef.current,
      }),
    ],
    // The editor is created once; callbacks read the latest values through refs.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [],
  );

  const editor = useEditor({
    extensions,
    content: initial,
    editorProps: { attributes: { class: "transcript", spellcheck: "false" } },
    onUpdate: ({ transaction }) => {
      if (!transaction.docChanged) return;
      wordsDirty.current = true;
      dirty.current = true;
      if (saveTimer.current) window.clearTimeout(saveTimer.current);
      saveTimer.current = window.setTimeout(flush, 800);
    },
  });

  editorRef.current = editor;

  // Reads refs only: it is called from closures created on earlier renders.
  function flush() {
    const ed = editorRef.current;
    if (!ed || !dirty.current) return;
    dirty.current = false;
    if (saveTimer.current) window.clearTimeout(saveTimer.current);
    onSaveRef.current(ed.getJSON());
  }

  useImperativeHandle(ref, () => ({ editor, flush }));

  // Save pending edits when leaving the transcript.
  useEffect(() => () => flush(), [editor]); // eslint-disable-line react-hooks/exhaustive-deps

  // Speaker names live outside the document; redraw labels when they change.
  useEffect(() => {
    if (editor) refreshLabels(editor.view);
  }, [editor, speakerNames]);

  // ---- Playing-word highlight and follow ----
  const lastUserScroll = useRef(0);
  const scrollParent = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (!editor) return;
    let raf = 0;
    const tick = () => {
      if (wordsDirty.current) {
        words.current = indexWords(editor.state.doc);
        wordsDirty.current = false;
      }
      const audio = playerRef.current.audio;
      const { word: w, pin } = activeWord(words.current, audio.currentTime, seekPin.current);
      seekPin.current = pin;
      setActiveWord(editor.view, w);
      if (w && !audio.paused && Date.now() - lastUserScroll.current > FOLLOW_PAUSE_MS) follow(editor, w.from);
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [editor]);

  function follow(ed: Editor, pos: number) {
    const sp = (scrollParent.current ??= ed.view.dom.closest(".scroll") as HTMLElement | null);
    if (!sp) return;
    const coords = ed.view.coordsAtPos(pos);
    const box = sp.getBoundingClientRect();
    const top = coords.top - box.top;
    // Keep the spoken line in the upper-middle band; scroll only when it leaves it.
    if (top < box.height * 0.15 || top > box.height * 0.65) {
      sp.scrollTo({ top: sp.scrollTop + top - box.height * 0.35, behavior: "smooth" });
    }
  }

  useEffect(() => {
    if (!editor) return;
    const sp = editor.view.dom.closest(".scroll") as HTMLElement | null;
    if (!sp) return;
    const mark = () => (lastUserScroll.current = Date.now());
    sp.addEventListener("wheel", mark, { passive: true });
    sp.addEventListener("touchmove", mark, { passive: true });
    return () => {
      sp.removeEventListener("wheel", mark);
      sp.removeEventListener("touchmove", mark);
    };
  }, [editor]);

  // ---- Glossary correction bubble ----
  const [fixAt, setFixAt] = useState<{ from: number; to: number; heard: string; rect: DOMRect } | null>(null);
  useEffect(() => {
    if (!editor) return;
    const update = () => {
      const { state, view } = editor;
      const sel = state.selection;
      if (!sel.empty) return setFixAt(null);
      const $pos = state.doc.resolve(sel.from);
      const node = $pos.nodeAfter ?? $pos.nodeBefore;
      const mark = node?.marks.find((m) => m.type.name === "w" && m.attrs.h);
      if (!node || !mark) return setFixAt(null);
      const from = $pos.nodeAfter === node ? sel.from : sel.from - node.nodeSize;
      const to = from + node.nodeSize;
      const a = view.coordsAtPos(from);
      const b = view.coordsAtPos(to);
      setFixAt({ from, to, heard: mark.attrs.h, rect: new DOMRect(a.left, a.top, b.right - a.left, a.bottom - a.top) });
    };
    editor.on("selectionUpdate", update);
    return () => {
      editor.off("selectionUpdate", update);
    };
  }, [editor]);

  const revert = () => {
    if (!editor || !fixAt) return;
    const { state } = editor;
    const node = state.doc.nodeAt(fixAt.from);
    const mark = node?.marks.find((m) => m.type.name === "w");
    if (!node || !mark) return;
    // Keep punctuation Whisper attached around the corrected core.
    const text = node.text ?? "";
    const core = text.match(/^(\W*)(.*?)(\W*)$/u);
    const replacement = core ? core[1] + fixAt.heard + core[3] : fixAt.heard;
    const newMark = state.schema.marks.w.create({ ...mark.attrs, h: null });
    editor.view.dispatch(state.tr.replaceWith(fixAt.from, fixAt.to, state.schema.text(replacement, [newMark])));
    setFixAt(null);
  };

  // ---- Speaker menu ----
  const speakerCount = useMemo(() => {
    let max = speakerNames.length;
    editor?.state.doc.forEach((n) => (max = Math.max(max, Number(n.attrs.speaker) + 1)));
    return Math.max(max, 1);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editor, speakerNames, speakerMenu]);

  return (
    <>
      <EditorContent editor={editor} />
      {fixAt && (
        <div
          className="fade-in fixed z-30 flex items-center gap-2 rounded-lg border border-line bg-panel py-1 pl-3 pr-1 text-[12.5px] shadow-[var(--shadow-pop)]"
          style={{ left: fixAt.rect.left, top: fixAt.rect.bottom + 6 }}
        >
          <span className="text-ink-soft">
            {t("editor.fixed")} · <span className="text-muted">{t("editor.heard", { heard: fixAt.heard })}</span>
          </span>
          <Button size="sm" variant="ghost" onMouseDown={(e) => e.preventDefault()} onClick={revert}>
            <Undo2 size={13} />
            {t("editor.revert")}
          </Button>
        </div>
      )}
      {speakerMenu && editor && (
        <SpeakerMenu
          key={speakerMenu.pos}
          rect={speakerMenu.rect}
          speaker={speakerMenu.speaker}
          count={speakerCount}
          names={speakerNames}
          onClose={() => setSpeakerMenu(null)}
          onRename={(name) => {
            const next = speakerNames.slice();
            while (next.length <= speakerMenu.speaker) next.push("");
            next[speakerMenu.speaker] = name;
            onSpeakerNames(next);
          }}
          onAssign={(speaker) => {
            assignSpeaker(editor, speakerMenu.pos, speaker);
            setSpeakerMenu(null);
          }}
        />
      )}
    </>
  );
});

/** Give the paragraph at `pos` and the following ones of the same turn to `speaker`. */
function assignSpeaker(editor: Editor, pos: number, speaker: number) {
  const { state } = editor;
  const tr = state.tr;
  const first = state.doc.nodeAt(pos);
  if (!first) return;
  const old = first.attrs.speaker;
  let p = pos;
  while (p < state.doc.content.size) {
    const node = state.doc.nodeAt(p);
    if (!node || node.attrs.speaker !== old) break;
    tr.setNodeMarkup(p, undefined, { ...node.attrs, speaker });
    p += node.nodeSize;
  }
  editor.view.dispatch(tr);
}

function SpeakerMenu({
  rect,
  speaker,
  count,
  names,
  onClose,
  onRename,
  onAssign,
}: {
  rect: DOMRect;
  speaker: number;
  count: number;
  names: string[];
  onClose: () => void;
  onRename: (name: string) => void;
  onAssign: (speaker: number) => void;
}) {
  const { t } = useI18n();
  const label = (i: number) => names[i]?.trim() || t("editor.speaker", { n: i + 1 });
  const [value, setValue] = useState(names[speaker] ?? "");
  return (
    <Popover anchor={rect} onClose={onClose} width={270}>
      <label className="block text-xs font-medium text-ink-soft">{t("editor.renameSpeaker")}</label>
      <input
        autoFocus
        value={value}
        placeholder={t("editor.speaker", { n: speaker + 1 })}
        onChange={(e) => {
          setValue(e.target.value);
          onRename(e.target.value);
        }}
        onKeyDown={(e) => e.key === "Enter" && onClose()}
        className="mt-1.5 h-9 w-full rounded-lg border border-line bg-paper px-2.5 text-sm outline-none focus:border-accent"
      />
      <p className="mt-1.5 text-[11.5px] text-muted">{t("editor.renameHint")}</p>
      <div className="my-3 h-px bg-line" />
      <p className="mb-1 text-xs font-medium text-ink-soft">{t("editor.changeSpeaker")}</p>
      <div className="max-h-48 overflow-auto">
        {Array.from({ length: count + 1 }, (_, i) => i)
          .filter((i) => i !== speaker)
          .map((i) => (
            <button
              key={i}
              onClick={() => onAssign(i)}
              className="flex h-8 w-full items-center gap-2 rounded-md px-2 text-left text-[13px] hover:bg-sunk"
            >
              <span className="h-2 w-2 rounded-full" style={{ background: SPEAKER_COLORS[i % SPEAKER_COLORS.length] }} />
              {i === count ? t("editor.newSpeaker") : label(i)}
            </button>
          ))}
      </div>
    </Popover>
  );
}
