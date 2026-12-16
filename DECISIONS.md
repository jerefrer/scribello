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

## 2026-12-03 — Capture calls with cpal, a macOS 14.6 floor and a weak-linked CoreAudio
**Chosen:** Capture the call with cpal 0.18 (system output through an input stream built on the default output device: a Core Audio process tap on macOS, WASAPI loopback on Windows) and the microphone as a second cpal input stream. Call recording requires macOS 14.6 or later (checked at run time with `NSProcessInfo`); the app itself still supports macOS 12. CoreAudio is linked weakly (`-Wl,-weak_framework,CoreAudio` in `build.rs`).
**Alternatives:** Raw Core Audio calls through objc2 or coreaudio-rs; a ScreenCaptureKit audio stream; a virtual audio driver such as BlackHole.
**Why:** cpal gives one code path for macOS and Windows and already wraps the process tap and the aggregate device. Its loopback needs 14.6. cpal imports `AudioHardwareCreateProcessTap`, which only exists from macOS 14.2, so a strong import would stop the app from launching on macOS 12 to 14.1; a weak import is resolved lazily and is never called below 14.6. A virtual driver would need an installer and admin rights.
**Trade-offs:** Users on macOS 12 to 14.5 cannot record calls. cpal's loopback support is recent and may have rough edges.
**Revisit if:** cpal's loopback proves unreliable on real calls, or the 14.6 floor excludes too many users.

---

## 2026-12-03 — Translate captions with Opus-MT on candle, on the CPU
**Chosen:** Helsinki-NLP Opus-MT (Marian) models run by candle 0.11.1 (`candle-transformers`' Marian model), greedy decoding on the CPU, float16 weights loaded as float32, tokenizers converted once offline (`scripts/convert-translation-model.py`) and read by `tokenizers` 0.22.2 built with the pure-Rust regex engine. Pairs: en→fr, es, de, it, nl, ru on single-pair models; en→pt on `opus-mt-en-ROMANCE` with its `>>pt<<` token. Chinese is left out.
**Alternatives:** CTranslate2 through `ct2rs` (faster, but a C++ build on three CI platforms); candle's `metal` feature; building the tokenizers in the app from the `.spm` files (candle's newer `spm.rs`); oniguruma, `tokenizers`' default regex engine; the larger `opus-mt-tc-big-en-pt`.
**Why:** Measured on 30 original spoken-style sentences (`scripts/translation-check.md`): median 165–201 ms per sentence on an M-series CPU, under the 300 ms budget, and 26 to 29 of 30 meanings right for the seven pairs kept; Chinese scored 25/30 (it rendered "impermanence" as its opposite). Metal was 2.6 times faster on its own (69 ms) but needs about 5 s to load and would share the GPU with the live Whisper model. Float16 storage halves the download (about 150 MB a pair); on en-fr, 29 of 30 outputs were identical to the float32 weights' and the 30th was an equally correct rewording. Offline tokenizer conversion keeps a protobuf reader out of the app; the converted tokenizers give the same pieces as SentencePiece on every test sentence. The pure-Rust regex engine avoids compiling a C library on every platform and gave identical output. No single-pair English→Portuguese model exists; the multi-target one works with a sentence-initial token, which the converter adds as a special token.
**Trade-offs:** Translation competes with the rest of the app for CPU cores. Real teaching sentences are longer than the fixture: a local sample of the owner's recordings took a median of 274 ms (p90 406 ms) and got 17 of 25 right in French, mostly missing specialised domain vocabulary. Portuguese output mixes European and Brazilian forms. Dutch and Russian sit exactly on the 26/30 threshold and were judged by a language model, not native readers.
**Revisit if:** Translations lag behind captions on real calls (then try Metal, or `ct2rs`), a native reader rejects Dutch or Russian, or a glossary for translation terms becomes necessary.

---

## 2026-12-03 — Host converted translation models as GitHub release assets
**Chosen:** One uncompressed `.tar` per pair (`opus-mt-en-<code>.tar`, holding `model.safetensors`, `config.json`, `tokenizer-source.json`, `tokenizer-target.json` at its root) as assets of a `jerefrer/scribello` release tagged `models-translation-v1`. PENDING publication by the owner: the files are built but not uploaded.
**Alternatives:** Four separate assets per pair; a compressed `.tar.bz2` (like the speaker segmentation model); a Hugging Face repo of our own; converting in the app from the original Hugging Face files.
**Why:** The existing downloader fetches one URL with resume and a fixed size per model, and already depends on the `tar` crate: one file per pair keeps one size, one progress bar and one resumable `.part`, and the pair installs at once by unpacking into its directory. Compression saves only 8 % on float16 weights and would slow installation. A release under the app's own repository needs no new account or service, and the converted files are not on Hugging Face in this form.
**Trade-offs:** Unpacking needs a small "extract the whole archive into a directory" step next to the existing single-member extraction. Release assets count against nothing, but a new model version needs a new tag. The CC-BY 4.0 attribution (the upstream OPUS-MT licence; some model cards say Apache-2.0) must be shown in the app's credits.
**Revisit if:** GitHub release downloads prove unreliable for users, or the models are updated often.

---

## 2026-12-03 — Captions window: macOS private API and one raw AppKit call
**Chosen:** The captions window is a second Tauri webview window (`captions.html`), transparent, borderless, always on top, on all workspaces. Tauri's `macos-private-api` feature (`app.macOSPrivateApi`) is on so its webview can draw a see-through background. One `unsafe` function (`float_over_full_screen` in `src-tauri/src/lib.rs`) adds `NSWindowCollectionBehavior::FullScreenAuxiliary` (with `CanJoinAllSpaces`) and sets `NSStatusWindowLevel` on the window's `NSWindow`, through `objc2-app-kit`, which tao already uses.
**Alternatives:** An opaque dark window (no private API); tao's `visible_on_all_workspaces` alone; an `NSPanel` with a non-activating style; switching the app's activation policy while a call runs (what Electron does for `visibleOnFullScreen`); a Tauri plugin for panels.
**Why:** Neither Tauri nor tao 0.37 exposes `FullScreenAuxiliary`: tao's `set_visible_on_all_workspaces` only adds `CanJoinAllSpaces`, and without `FullScreenAuxiliary` AppKit keeps the window out of another app's full-screen space, where a full-screen Zoom lives. The status level keeps the captions above Zoom's own floating controls. The private API is only a problem for Mac App Store review, which Scribello does not go through. Owner's dispatch ruling for this task: try Tauri/tao first, then allow the minimum `unsafe`, isolated and flagged for review.
**Trade-offs:** One `unsafe` block to review. If AppKit still keeps a regular app's window out of full-screen spaces on some macOS version, the next step is an `NSPanel` or an activation-policy switch, both more intrusive. The default positions exist twice (Rust for opening, TypeScript for switching shape) and must be kept in step.
**Revisit if:** The manual check shows the bar missing over a full-screen app, or Tauri/tao gains a full-screen auxiliary option.

---

## 2026-12-03 — Translate captions from English only
**User decision:** Live translation goes from English into French, Spanish, German, Italian, Portuguese, Dutch and Russian. No other source language in this project.
**Alternatives:** Pairs from every language to every other; a many-to-many model; English plus a few popular sources such as Spanish → French.
**Why:** The feature exists for a friend who follows English teachings and meetings in another language. One source keeps the download to one small model per target and the quality check to seven pairs. The translation code takes any language pair, so adding one later means listing a model and passing the quality check, with no new code.
**Trade-offs:** A call in any other language gets captions but no translation line.
**Revisit if:** Testers ask for another source language.

---

## 2026-12-03 — Live captions saved as a read-only draft, never as the transcript
**Chosen:** The final captions of a call are saved as a draft next to the recording and shown read-only (one paragraph per final, one speaker, words spread evenly over each final) until the full transcription runs. The draft is never written to `doc.json`.
**Alternatives:** Save the captions as the editable transcript; keep no draft and show only the audio until the full transcription.
**Why:** The editor prefers `doc.json` over a result, so an editable draft would win over the full transcript and hide its better recognition, speaker separation and word times. Captions come from the turbo model on utterances cut live, with no word times, so they must not be edited as if they were a transcript. Keeping them still gives text to read if the user does not transcribe.
**Trade-offs:** The draft cannot be corrected. Word highlighting on it is approximate.
**Revisit if:** Users want to fix a draft without running the full transcription.

---

## 2026-12-03 — Live captions hear the call stream only
**Chosen:** The live captions recognize the system-audio stream (the other side of the call) and never the microphone. The recording still holds the mix of both when the microphone is on.
**Alternatives:** Caption the mix; caption both streams separately and label them.
**Why:** The user does not need his own words captioned, and with speakers instead of headphones the microphone picks up the call again: captioning it would show every remote sentence twice. Without echo cancellation in this project, leaving the microphone out of the captions is what keeps echo out of them.
**Trade-offs:** The user's own speech has no live caption (the full transcription after the call has it). Echo remains in the recording itself, which is why the start sheet advises headphones.
**Revisit if:** Echo cancellation is added, or users want their own words captioned.

---

## 2026-12-03 — Hold the queue before putting the running job back
**Chosen:** Starting a call first holds the transcription queue, then requeues the running job, then unloads the engine; the queue is released when the call ends.
**Alternatives:** Cancel the running job and let the queue continue; refuse to start a call while a job runs; run the live captions beside the job.
**Why:** The live captions need the CPU and the turbo model, which must not load next to the accurate one. Requeueing alone leaves a window in which the worker starts the next queued job as soon as the running one returns, so the hold has to come first. The interrupted job is not lost: it restarts after the call.
**Trade-offs:** A long transcription restarts from the beginning once the call is over.
**Revisit if:** Jobs can resume from where they stopped, or a call proves fine beside a running job.

---

## 2026-12-03 — Force a caption final at 18 seconds
**Chosen:** The segmenter closes an utterance at 18 s even without a pause; the voice-activity detector's own limit (60 s) stays above it so the segmenter always decides.
**Alternatives:** Wait for a pause; use the detector's own cut.
**Why:** A speaker who talks without a pause would otherwise show an ever-growing partial and be recognized late, in one long window. A cut at 18 s keeps each recognition short and the captions and their translation current.
**Trade-offs:** A forced cut can land inside a sentence, which splits it across two captions and gives the translator two fragments.
**Revisit if:** Real calls show frequent mid-sentence cuts.

---

## 2026-12-03 — A recording indicator when a call has no captions
**Chosen:** A call recorded with captions off (or whose captions could not start) opens the same `captions` window in a compact indicator mode (`captions.html?mode=indicator`): a red dot, the elapsed time and Stop, 260×48 at the top right of the main screen, always on top and over full-screen apps, draggable, closed at stop. Its place is not saved.
**Alternatives:** Rely on the main window's recording row only; a separate window type for the indicator.
**Why:** The spec's anti-goal forbids recording without a clear, constant sign, and the main window is usually hidden behind the call. Reusing the captions window keeps one label, one set of permissions and one close path.
**Trade-offs:** A small floating pill over the call even when the user wanted no captions.
**Revisit if:** Users find the indicator intrusive, or the OS shows its own constant recording sign.

---

## 2026-12-03 — The call tap records Scribello's own sound too
**Chosen:** The call stream is cpal's capture of the whole system output (a Core Audio process tap of all processes on macOS, WASAPI loopback on Windows). Scribello's own process is not excluded.
**Alternatives:** Exclude Scribello's process from the macOS tap; mute Scribello's playback during a call.
**Why:** cpal's loopback API records all processes and exposes no per-process exclusion; building our own tap would mean new unsafe Core Audio code for a case that hardly happens during a call.
**Trade-offs:** Audio played inside Scribello during a call (the player of another entry) is recorded into the call and heard by the live captions.
**Revisit if:** cpal offers process exclusion, or users play recordings during calls.

---

## 2026-12-03 — Captions panel keeps the last 200 lines
**Chosen:** The live captions window keeps at most 200 lines; the panel shape scrolls through those.
**Alternatives:** Keep the whole session, as the spec says.
**Why:** A call of several hours would otherwise grow the window's DOM without bound, and the whole session is kept anyway in the draft saved next to the recording.
**Trade-offs:** In a long call, scrolling the panel back stops at the 200th line before the current one; the earlier text is only in the entry's draft.
**Revisit if:** Users want to scroll the whole call live.

---

## 2026-12-03 — Open risk: the recording can be shorter than the call
**Chosen:** `call.wav` holds the samples the streams delivered; no silence is added to keep it in step with the wall clock.
**Alternatives:** Pad each stream with silence up to the elapsed time (wall-clock padding).
**Why:** Not implemented yet, pending evidence from real devices: with an output device change mid-call, or WASAPI delivering nothing while no sound plays, a stream may stop delivering samples, and the recording would then come out shorter than the call and drift from the timer. Padding blind could also put the two streams out of step.
**Trade-offs:** Known open risk: `call.wav` may be shorter than the call in those cases. Step 11 of `docs/windows-call-test.md` and the device-unplug step check it.
**Revisit if:** A tester reports a recording shorter than its timer.

---

## 2026-12-16 — Model releases are pre-releases, never "Latest"
**Chosen:** `models-translation-v1` is marked as a pre-release, and v0.2.4 is Latest again. Every future model release (`models-*`) is created with `--prerelease --latest=false`.
**Alternatives:** Only resetting Latest by hand after each model release; hosting the models in a separate repository.
**Why:** Publishing `models-translation-v1` as an ordinary release made it the repository's Latest, so every `releases/latest/download/…` URL resolved to it: the site's and README's download buttons (`Scribello-macOS.dmg` and the rest) returned 404, and the in-app updater's `latest.json` did too, from 2026-12-03 until a user reported the 404 on 2026-12-16. GitHub never picks a pre-release as Latest, and pre-release asset URLs under `releases/download/<tag>/` still work for the app's model downloader.
**Trade-offs:** The models release shows a "Pre-release" badge on GitHub, which is cosmetic.
**Revisit if:** Models move off this repository's releases.

---

## 2026-12-16 — Mirror the speaker models in our own release
**Chosen:** The two speaker models (pyannote segmentation-3.0, MIT; 3D-Speaker ERes2Net base, Apache 2.0, both as exported by sherpa-onnx) are served from a `models-speaker-v1` pre-release in this repository, byte-for-byte the files installs already had, with both licences and a `SOURCE.md`. Their pinned sizes stay. A network test (`cargo test -- --ignored`) checks before each release that every model URL serves its pinned size.
**Alternatives:** Pinning the new upstream size (breaks again at the next re-upload, and every existing install would download 40 MB again). Trusting the length the server announces (survives re-uploads, but an incompatible model swapped in upstream would install silently).
**Why:** On 2026-11-19 sherpa-onnx replaced `3dspeaker_speech_eres2net_base_sv_zh-cn_3dspeaker_16k.onnx` with a re-export: same weights, only the producer string changed ("pytorch 2.4.1" to "2.14.1"), one byte longer. Every new install of v0.2.4 then failed with "the download is incomplete (39593762 of 39593761 bytes)", and retrying could not help, until a tester reported it on 2026-12-16. A release we own never changes under the app. The Whisper models stay on Hugging Face: ggerganov's repository has kept them stable, and large-v3 (3.1 GB) exceeds GitHub's 2 GB asset limit.
**Trade-offs:** Updating either speaker model now means publishing a new `models-speaker-v*` release. pyannote's Hugging Face page asks users to share contact details; the mirror, like sherpa-onnx's, does not, and `SOURCE.md` points there.
**Revisit if:** A newer speaker model is worth adopting, or the Whisper files on Hugging Face change.

---
