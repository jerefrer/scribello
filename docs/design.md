# Scribello — design

Scribello is a free, open-source desktop app that turns a recording of a talk into
an editable transcript. It runs entirely on the user's computer (macOS first,
then Windows and Linux) and is aimed at people who are not technical: friends
transcribing Buddhist teachings, where Sanskrit and Tibetan terms are frequent
and where off-the-shelf tools misspell them.

The app was first called "Verba" (a working name); it is now Scribello.

## Goals

- Drop or pick an audio file, press one button, get a transcript. Nothing to
  install besides the app; models download on first use with clear progress.
- Best local quality: Whisper large-v3 by default, with a faster mode.
- Speakers told apart automatically, and easy to rename.
- A glossary in the house spelling (IAST or the community's own) that both
  guides recognition and corrects the spelling afterwards.
- An editor where clicking a word plays the audio from that word, and the word
  being spoken is highlighted during playback.
- Global shortcuts (play/pause, back/forward 3 s) that work while typing in
  another app such as Word.
- Export to Word (.docx), plain text and subtitles (.srt).

## Non-goals (v1)

- Cloud transcription, accounts, sync, collaboration.
- Live (microphone) transcription.
- LLM correction passes (v2 candidate, see the benchmark).
- Translation.

## Anti-goals

- An interface that looks like a developer tool: no model names, sampling
  parameters or jargon on the main path. Advanced options stay behind one
  "More options" disclosure.
- Silent text changes: every glossary correction stays visible and undoable.
- Losing work: edits autosave; a crash or quit never loses a transcript.

## Evidence the design rests on

`benchmark/README.md` (2026-11-03): carrying an ASCII glossary prompt into every
window plus spelling normalisation against the full glossary gave 73% term
recognition and 99% exact spelling on large-v3, against 66% / 32% without.
Per-passage prompts were not worth it. A carried glossary reduces repetition
loops but does not eliminate them.

## Architecture

```
React UI (Vite, TypeScript)          Rust core (Tauri 2)
 ├─ Library / drop zone               ├─ audio: decode any format (symphonia),
 ├─ New transcription sheet           │   mono 16 kHz (rubato)
 ├─ Progress with live text    ◄──────┤─ diarize: sherpa-onnx (pyannote seg +
 ├─ Editor (TipTap) + player   events │   speaker embeddings, clustering)
 ├─ Glossary, Settings                ├─ chunk: cut at silences near every 60 s
 └─ Export (.docx/.txt/.srt)          ├─ transcribe: whisper.cpp via whisper-rs
                                      │   (Metal / Vulkan / CUDA), DTW word times,
                                      │   glossary prompt on every chunk,
                                      │   repetition guard + retry
                                      ├─ normalize: glossary spelling, recorded
                                      ├─ assemble: words → speaker paragraphs
                                      ├─ models: download with resume + progress
                                      └─ store: JSON per transcript in app data
```

### Transcription pipeline

1. Decode the file to mono f32, resample to 16 kHz.
2. Diarize the whole recording on the CPU, in parallel with the next steps
   (skipped when the user says one speaker).
3. Cut into ~60 s chunks at the quietest point within ±20 s of each mark.
   A loop can never outlive its chunk.
4. Find the stretches without speech: an AudioSet classifier (Zipformer,
   bundled, Apache 2.0) scores "Speech" on 5 s windows; 10 s or more below
   0.1 (music, a jingle, chanting) are not decoded and become "untranscribed
   passage" paragraphs. A stretch reaches half a window further where that
   half holds no speech either, and leaves Whisper half a second before speech.
5. Detect each speech part's language among the ones the user chose (any when none).
   The detector needs about 30 s to tell speech from singing, music or a
   language it does not know: a window it is not confident about is not
   decoded and becomes an "untranscribed passage" paragraph that plays the
   audio when clicked. It needs about 10 s to tell languages apart, since a
   longer window hides an interpreter taking over: a tile it is sure of
   overrules the language of its window.
6. Transcribe each chunk in its language with the glossary prompt, carried
   into each of the chunk's 30 s windows by whisper.cpp's carry flag (the
   benchmark's "carried" arm). Word times come from DTW token timestamps,
   merged into words.
7. Repetition guard: if a chunk's text repeats the same phrase three or more
   times in a row, or a word repeats a run of letters inside itself, transcribe
   it again without prompt and with temperature; keep the less repetitive result.
8. Normalise spelling against the full glossary (port of
   `benchmark/normalize.py`), recording each replacement with the heard form.
9. Give each word the speaker whose diarization turn overlaps it most; start a
   paragraph at each speaker change, and at sentence ends after long pauses or
   long paragraphs.

### Glossary

One user glossary, unlimited, stored in the house spelling. A default list (the
189 terms from the benchmark) is preloaded and editable. The recognition prompt
is the ASCII form of as many terms as fit in 180 tokens, in priority order:
terms the user's past transcripts actually contained first, then list order.
Normalisation uses every term. Dictionary words are protected using
frequency word lists for each supported language. A non-dictionary word also
matches a term when they differ by one edit (keys of 7 letters or more) or only
by an h ("Mayana" for Mahāyāna). An entry may declare, after an equals sign, the
forms a speaker is misheard as ("Mahāyāna path = Mayan part"): those replace the
heard words even when they are dictionary words, and are never prompted. Usage
counts are kept per term, so adding variants keeps an entry's priority.

### Editor

TipTap/ProseMirror document: paragraphs carry `speaker` and `start`; each word
carries a mark with `start`, `end` and, for glossary corrections, the heard
form. Clicking a word seeks the player; playback highlights the current word
(binary search over word times). Speaker labels are widgets: click to rename
everywhere. Autosave on every change (debounced).

### Storage

App data directory: `transcripts/<id>.json` (metadata, document, audio path),
`glossary.json`, `settings.json`, `models/`. The audio is referenced, not
copied; if it moves, the editor asks the user to locate it.

## Platforms

macOS (Apple Silicon, Metal) is the v1 target. Windows (Vulkan, CUDA later)
and Linux (Vulkan) build from the same code; their CI and signing come later
(SignPath for Windows).

## Left to the builder

Visual design within: warm, calm, modern, light; a serif for transcript text,
a humanist sans for the interface; one accent colour.
