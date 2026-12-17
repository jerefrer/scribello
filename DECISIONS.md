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

## 2026-11-05 — Detect language per passage, at two time scales
**Chosen:** The user lists the languages to expect (empty means any). Each chunk is judged on windows of up to 30 s: below 0.4 for the expected languages, the window is not decoded and becomes a marked, clickable passage. Inside a window, tiles of up to 15 s (cut at quiet moments) change the language only when they score at least 0.75. A short unrecognized window between speech, or a lone tile of another language between agreeing neighbours, gives way to its surroundings.
**Alternatives:** One forced language (0.1). Splitting by speaker first: diarization of a 3h11 file took over 30 minutes with no progress callback, so it stays parallel. Recursive halving of unclear 30 s windows: left passages translated where an interpreter takes over, because a window with 20 s of English then 10 s of French scored French 0.87. 10 s tiles alone: fixed that, but a line of chant scores English 0.96 and a real greeting 0.47 at that length, so speech was lost and hallucinations came back. Naming the unknown language: Whisper cannot identify Tibetan (it scored Chinese, Russian, Urdu), hence the generic message.
**Why:** Measured on a real interpreted teaching with Tibetan chanting: the detector needs about 30 s to tell speech from everything else, and about 10 s to tell two languages apart. The two-scale run was the only one of the three to both keep the greeting and fix the passages checked for translation. Low confidence is language-neutral, so the app stays useful beyond Buddhist teachings.
**Trade-offs:** About 3 minutes of chant still come out as phonetic syllables, because Whisper can score it confidently, and Whisper's stock phrases can still appear ("Satsang with Mooji", "Sous-titrage Société Radio-Canada"). Up to a minute of real speech can be left out (39 s and 19 s on the 3h11 test), marked and clickable. A few words can still be translated right at a language change. Thresholds come from one recording. Instrumental music is not caught (measured 2026-11-29): 40 s of a real instrumental track and 35 s of synthetic chords scored 0.6–0.8 for the expected languages, so they were decoded and gave one stock phrase each ("Sous-titrage ST' 501", "Shabbat shalom"); Whisper's no-speech probability stays at 0 in this setup and the phrase is decoded with 0.6–0.9 token confidence, so neither can filter it. Switching between English and French on a synthetic interpreted talk was exact.
**Revisit if:** Other recordings show different scores, or a dedicated language or music classifier becomes easy to ship.

---

## 2026-11-29 — Accent colour: lapis
**User decision:** The accent moves from terracotta (#b9562a) to lapis blue (#2e5aa6, hover #234786, tint #e1e8f5), in the app, the website, the README badge and the icon (gradient #4373c2 → #203f78).
**Alternatives:** Vermilion, deep teal, plum and saffron were mocked up on the same screen.
**Why:** Terracotta read as brown on the cream paper. Blue ink fits a tool that turns speech into writing; blue is opposite the yellow highlight, so the word being spoken stands out more; and glossary underlines no longer resemble the red error colour. Vermilion was too close to the error red, teal to the second speaker's green, saffron too light for white text and in competition with the highlight.
**Trade-offs:** The third speaker colour moved from slate blue to clay (#a85a3a) to stay distinct from the accent. Paper and ink stay warm, so the palette mixes a cool accent with warm neutrals on purpose.
**Revisit if:** The warm/cool mix looks inconsistent in the screenshots or users find the blue too corporate.

---

## 2026-11-29 — Leave music and chanting out with an audio classifier
**Chosen:** Before language detection, an AudioSet classifier (sherpa-onnx's Zipformer-small audio tagging model, 27 MB int8, bundled with the app) scores "Speech" on 5 s windows. A stretch of 10 s or more scoring below 0.1 is not decoded and becomes a marked, clickable passage. Stretches reach half a window further where that half also holds no speech, and leave half a second to Whisper before speech.
**Alternatives:** Whisper's no-speech probability: whisper.cpp computes it after the whole prompt, where it is always 0; computed after the start token as in OpenAI's Whisper, it stays 0 with large-v3-turbo and overlaps between music (0.11 for a jingle) and speech (0.13) with large-v3. Silero voice detection (in whisper.cpp): took Tibetan chanting for speech and scored the same 30 s of instrumental music 0.0 in one file and up to 0.7 in another. CED-mini tagging: as accurate, 10 MB, but GPL-3.0. A list of Whisper's stock phrases: endless and could delete a real "Thank you". Downloading the model with the speaker models: keeps the installer smaller but needs a path for existing installs that lack it.
**Why:** Measured on five assembled test files from real recordings (a teaching with intro, jingle and outro music; speech over a music bed; Tibetan chanting and a sung prayer between speech; a faint, distant question; a synthetic interpreted talk with music): music, jingles and chanting scored 0.03 or less, speech 0.72 or more, the faint question 0.29. All music and chanting were marked, no speech was lost, and the stock phrases ("Ida, Ida, Ida", "Thank you.", "Sous-titrage ST' 501", "Shabbat shalom") disappeared. Classifying costs about 2 s per 5 minutes of audio on the CPU. On a real 2 h 35 recording of a working session (conversations, no music), 12 stretches (5 min) were marked; the previous version wrote only stock phrases there ("Okay.", "Thank you.", "I'm sorry."), so no speech was lost. The whole recording took 34 min with the fast model.
**Trade-offs:** The installer grows by 27 MB. Music under continuous speech is kept, and Whisper can still write a stray "Thank you." there. Stretches shorter than 10 s (a short stinger) are still decoded. Thresholds come from assembled files, not a long real recording with music.
**Revisit if:** Real recordings show speech marked as untranscribed, or short stingers produce text often enough to matter.

---

## 2026-12-16 — Mirror the speaker models in our own release
**Chosen:** The two speaker models (pyannote segmentation-3.0, MIT; 3D-Speaker ERes2Net base, Apache 2.0, both as exported by sherpa-onnx) are served from a `models-speaker-v1` pre-release in this repository, byte-for-byte the files installs already had, with both licences and a `SOURCE.md`. Their pinned sizes stay. A network test (`cargo test -- --ignored`) checks before each release that every model URL serves its pinned size.
**Alternatives:** Pinning the new upstream size (breaks again at the next re-upload, and every existing install would download 40 MB again). Trusting the length the server announces (survives re-uploads, but an incompatible model swapped in upstream would install silently).
**Why:** On 2026-11-19 sherpa-onnx replaced `3dspeaker_speech_eres2net_base_sv_zh-cn_3dspeaker_16k.onnx` with a re-export: same weights, only the producer string changed ("pytorch 2.4.1" to "2.14.1"), one byte longer. Every new install of v0.2.4 then failed with "the download is incomplete (39593762 of 39593761 bytes)", and retrying could not help, until a tester reported it on 2026-12-16. A release we own never changes under the app. The Whisper models stay on Hugging Face: ggerganov's repository has kept them stable, and large-v3 (3.1 GB) exceeds GitHub's 2 GB asset limit.
**Trade-offs:** Updating either speaker model now means publishing a new `models-speaker-v*` release. pyannote's Hugging Face page asks users to share contact details; the mirror, like sherpa-onnx's, does not, and `SOURCE.md` points there.
**Revisit if:** A newer speaker model is worth adopting, or the Whisper files on Hugging Face change.

---

## 2026-12-17 — Carry the glossary prompt into every 30 s window
**Chosen:** `carry_initial_prompt` defaults to true in the vendored whisper.cpp (whisper-rs 0.16 has no setter), so each of a chunk's two 30 s windows starts from the full glossary. Revises "Glossary carried by chunking" (2026-11-04).
**Alternatives:** Chunks of at most 30 s (one window each, but cuts would often fall outside silences); listing the glossary in reverse so that its first terms survive the trim; vendoring whisper-rs to add a setter.
**Why:** A tester reported "Mahāyāna" misheard in a Jigmé Khyentsé Rinpoché teaching. Without the carry, whisper.cpp conditions a chunk's second window on the last 224 tokens of "glossary + first window's text", which drops the glossary's first terms, the most important ones (Mahāyāna is 4th). On that recording (1 h 45, English with French and Tibetan): "Mayana teachings" became Mahāyāna with both models, and with the fast model "from the Maya in a form of view" became "from the Mahāyāna point of view". Speed unchanged (874 s vs 892 s accurate, 551 s vs 539 s fast), one or two fewer loop retries. On 3 h of Padmakara recordings with reference transcripts (12 Jigmé Khyentsé Rinpoché tracks from four retreats, 2023–2026, and 51 min of Pema Wangyal Rinpoché), glossary terms recognised rose from 61.7 % to 67.0 % with the accurate model (Rinpoché alone: 64.9 % to 71.1 %) at an unchanged word error rate (22.9 % vs 22.6 %); with the fast model they moved from 60.0 % to 58.3 %, two terms out of 115, within noise.
**Trade-offs:** Rolling context from the previous window shrinks to about 43 tokens. Where Whisper invents text over chanting, it may now borrow glossary words ("Śāstra, Sattva, Sattva…" instead of "Satsang with Mooji"). Only 115 term occurrences in the references, and no French reference. `build.rs` of whisper-rs-sys watches only `wrapper.h`: after editing the vendored C++, run `cargo clean -p whisper-rs-sys` (CI builds from scratch).
**Revisit if:** whisper-rs exposes the flag (then set it in `asr.rs` and drop the patch), or more recordings show glossary words leaking into hallucinated passages.

---

## 2026-12-18 — Looser matching for non-dictionary words, and declared variants
**Chosen:** Three changes to glossary normalisation. (1) A non-dictionary word whose key equals a term's key once every h is removed is replaced ("Mayana" → Mahāyāna), from 6 letters on. (2) The fuzzy floor for keys under 9 letters drops from 0.88 to 0.85, so one edit passes from 7 letters on ("Mahayan" → Mahāyāna); 6-letter keys still need an exact match. (3) A glossary line may declare variants after an equals sign ("Mahāyāna path = Mayan part, Mayani part"); they replace the heard words as written, dictionary words included, never across punctuation, and only the term goes into the prompt. Usage counts are now keyed by the term alone, so adding variants keeps an entry's priority.
**Alternatives:** Letting fuzzy matching reach dictionary words ("Mayan" → Mahāyāna would also rewrite the civilisation); an LLM correction pass (a 3 GB download and minutes per hour of audio); asking the transcribers to fix such words by hand.
**Why:** A tester's recording of Jigmé Khyentsé Rinpoché showed "Mayana", "Mahayan" and "Mayan part" for Mahāyāna (path). Measured by re-normalising the evaluation transcripts without decoding again (`examples/renormalize.rs`): on 3 h of Padmakara recordings with reference transcripts, the new rules change nothing (67.0 % of terms recognised with the accurate model, 6 false insertions, as before); over all transcripts made that day (about 5 h with the tester's file), they made 4 new replacements, all right ("Yogacharo" → Yogācāra twice, "Mahayan" and "Mayana" → Mahāyāna), and no wrong one. Dropping the h would collide with only five dictionary words (keen/ken → Khen, indu → Hindus, kam → Kham), which the dictionary rule already protects. "Mayan part" is two dictionary words that no automatic rule can safely rewrite; the person who hears the speaker can.
**Trade-offs:** The 0.85 floor rests on a few hours of English; a non-dictionary name one letter away from a 7- or 8-letter term would now be rewritten (shown in the editor as a replacement, so it can be undone). Declared variants are exact: a mishearing spelled differently needs its own variant.
**Revisit if:** Users report wrong replacements on short names, or French and Portuguese recordings show a different picture.

---
