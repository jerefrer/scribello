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
