# Decisions

## 2026-11-04 — Build a new app instead of extending noScribe
**Chosen:** User decision: a new open-source app.
**Alternatives:** Contribute a glossary and word-level sync to noScribe.
**Why:** noScribe syncs audio per segment, its maintainer rejected word-level sync (PR #299), its prompts are hardcoded disfluency prompts, and its Python/PyInstaller packaging is heavy for non-technical Windows users.
**Trade-offs:** Everything (diarization, editor, packaging) must be built and maintained.
**Revisit if:** noScribe adopts word-level timing and user glossaries.

---

## 2026-11-04 — Tauri 2 + Rust core + React UI
**Chosen:** Tauri 2, whisper.cpp through whisper-rs, sherpa-onnx (official Rust crate, static prebuilt libs) for diarization, symphonia + rubato for audio, React + TipTap for the UI.
**Alternatives:** Electron + Python sidecar (faster-whisper, pyannote); native Swift app.
**Why:** One small native binary per platform with GPU backends (Metal, Vulkan, CUDA) and no Python runtime to ship. sherpa-onnx gives pyannote-quality diarization in ONNX without PyTorch. Swift would exclude Windows and Linux.
**Trade-offs:** Native builds per platform (C++ toolchains, Vulkan SDK on Windows). whisper-rs lags whisper.cpp releases slightly.
**Revisit if:** whisper-rs stops tracking whisper.cpp, or diarization quality proves poor.

---

## 2026-11-04 — Glossary carried by chunking, not whisper.cpp's carry flag
**Chosen:** Cut audio into ~60 s chunks at silences and pass the glossary as the initial prompt of each chunk.
**Alternatives:** One whisper.cpp run per file with `carry_initial_prompt`.
**Why:** whisper-rs does not expose the carry flag, and chunking also bounds repetition loops and gives natural progress and cancel points. Benchmark 2 measured exactly this configuration (arm A).
**Trade-offs:** Context is lost at chunk boundaries; a word cut at a boundary is unlikely because cuts happen in silences.
**Revisit if:** Boundary errors show up in real use.

---

## 2026-11-04 — Product name "Verba" (working name)
**Chosen:** "Verba" (Latin "words"; reads the same in French, English, Portuguese), identifier `me.frerejeremy.verba`.
**Alternatives:** None discussed; the user delegated naming.
**Why:** Short, neutral, not tied to one tradition or language.
**Trade-offs:** Renaming later touches the bundle identifier, which resets app data locations.
**Revisit if:** The user picks another name — before the first public release.

---

## 2026-11-04 — Merge strategy
**Chosen:** Feature branches merged with merge commits into `main` once phases stabilise; direct commits to `main` during the initial prototype.
**Alternatives:** Squash merges.
**Why:** Solo prototyping; history per phase is useful.
**Trade-offs:** Noisier history.
**Revisit if:** Contributors join.

---
## 2026-11-04 — Vendor whisper-rs-sys with a one-line whisper.cpp fix
**Chosen:** `src-tauri/vendor/whisper-rs-sys` (0.15.0) via `[patch.crates-io]`, with `median_filter` passing short segments through instead of `WHISPER_ASSERT` aborting.
**Alternatives:** Disable DTW word timestamps (coarser click-to-seek); wait for upstream.
**Why:** The assertion killed the whole process on a 12-minute real recording once repetition retries produced very short segments. DTW timing is what makes word-level click-to-seek precise.
**Trade-offs:** 13 MB of vendored source; must be re-applied when upgrading whisper-rs.
**Revisit if:** An upstream whisper-rs-sys release fixes `median_filter`.

---

## 2026-11-04 — Speaker detection tuning
**Chosen:** Clustering threshold 0.75; voices with under 8 s or 2 % of total talk are folded into the nearest real speaker; speakers are assigned per sentence, not per word; 4 CPU threads for diarization.
**Alternatives:** sherpa-onnx defaults (threshold 0.5, per-word assignment).
**Why:** On a 12-minute TIB+ENG Q&A, defaults gave 21–31 "speakers", most under 3 s, and sentences cut between voices. Tuned: 6 speakers, readable paragraphs. More threads slowed the whole job (190 s → 271 s) by competing with Whisper.
**Trade-offs:** Two similar voices may merge; a genuine one-word interjection may be attributed to the surrounding speaker. Users can set the exact count, and reassign paragraphs in the editor.
**Revisit if:** Testers report merged speakers often; then expose a sensitivity setting or try another embedding model.

---

## 2026-11-04 — Repetition-loop rule
**Chosen:** Loop = a phrase of 8+ words repeated twice in a row, or a shorter phrase 3+ times over 12+ words. On detection the chunk is re-decoded without prompt at temperature 0.4; the less repetitive result is kept and leftover repeats are collapsed.
**Alternatives:** Compression-ratio threshold only (whisper.cpp built-in).
**Why:** A real recording produced a 25-word sentence repeated ~10 times that the built-in fallback did not catch.
**Trade-offs:** A speaker genuinely repeating a long sentence verbatim would be shortened.
**Revisit if:** Users report missing repeated text.

---

## 2026-11-04 — Empty glossary by default, Buddhist list as an example
**User decision:** The app is for anyone, so the glossary starts empty. The Buddhist vocabulary (Sanskrit/Tibetan) ships as an example the user can add in one click from the empty glossary page.
**Alternatives:** Pre-filled Buddhist glossary (the original target audience); several domain lists.
**Why:** A pre-filled domain list biases recognition for unrelated recordings (the prompt carries glossary terms) and makes the app look niche.
**Trade-offs:** Buddhist users must click once to load the list. Existing installs keep their saved glossary.
**Revisit if:** Other communities want ready-made lists; then offer a picker of examples.

---

## 2026-11-04 — Name: Scribello
**User decision:** The app is named Scribello (scribe + the Italian diminutive -ello).
**Alternatives:** Verba (working name), Detto (taken by a commercial dictation app, detto.io), Parolio (parolio.app taken by a voice app, parolio.com taken), names containing "Whisper" (OpenAI has a pending WHISPER trademark for speech recognition software).
**Why:** Unique in web searches, so findable by name alone; says "writing" in every language; scribello.app/.io/.dev and the GitHub name were free.
**Trade-offs:** scribello.com is parked for sale; official trademark registries (EUIPO, INPI, WIPO) not yet checked. The bundle identifier changes to me.frerejeremy.scribello, so the app data folder moves; existing data is migrated from me.frerejeremy.verba on first launch (a plain directory rename, which keeps the models symlink).
**Revisit if:** A registry search finds a conflicting mark.

---

## 2026-11-29 — Accent colour: lapis
**User decision:** The accent moves from terracotta (#b9562a) to lapis blue (#2e5aa6, hover #234786, tint #e1e8f5), in the app, the website, the README badge and the icon (gradient #4373c2 → #203f78).
**Alternatives:** Vermilion, deep teal, plum and saffron were mocked up on the same screen.
**Why:** Terracotta read as brown on the cream paper. Blue ink fits a tool that turns speech into writing; blue is opposite the yellow highlight, so the word being spoken stands out more; and glossary underlines no longer resemble the red error colour. Vermilion was too close to the error red, teal to the second speaker's green, saffron too light for white text and in competition with the highlight.
**Trade-offs:** The third speaker colour moved from slate blue to clay (#a85a3a) to stay distinct from the accent. Paper and ink stay warm, so the palette mixes a cool accent with warm neutrals on purpose.
**Revisit if:** The warm/cool mix looks inconsistent in the screenshots or users find the blue too corporate.

---
