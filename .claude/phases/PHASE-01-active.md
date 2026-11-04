# Phase 01 — Transcription engine
Status: ACTIVE

## Goal
A Rust engine that turns an audio file into speaker-labelled paragraphs of timed words, with glossary prompting and spelling correction.

## Tasks
- [ ] Audio decode + resample to 16 kHz mono
- [ ] Silence-based chunking
- [ ] whisper-rs transcription with DTW word times, progress, cancel
- [ ] Glossary prompt builder (ASCII, token budget) and normaliser (port of benchmark)
- [ ] Repetition guard with retry
- [ ] sherpa-onnx diarization and speaker assignment, paragraphing
- [ ] CLI example that transcribes a real file end to end

## Acceptance Criteria
- A 10-minute teaching transcribes on Metal with word times, speakers and glossary spellings.
- Unit tests for normaliser, prompt builder, chunker, repetition guard, paragraphing.

## Decisions Made This Phase
