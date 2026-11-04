# Phase 01 — Transcription engine
Status: DONE

## Goal
A Rust engine that turns an audio file into speaker-labelled paragraphs of timed words, with glossary prompting and spelling correction.

## Tasks
- [x] Audio decode + resample to 16 kHz mono
- [x] Silence-based chunking
- [x] whisper-rs transcription with DTW word times, progress, cancel
- [x] Glossary prompt builder (ASCII, token budget) and normaliser (port of benchmark)
- [x] Repetition guard with retry
- [x] sherpa-onnx diarization and speaker assignment, paragraphing
- [x] CLI example that transcribes a real file end to end

## Acceptance Criteria
- A 10-minute teaching transcribes on Metal with word times, speakers and glossary spellings. (12.5 min TIB+ENG Q&A: 190–270 s, 6 speakers.)
- Unit tests for normaliser, prompt builder, chunker, repetition guard, paragraphing.

## Decisions Made This Phase
- Language detected over five windows across the recording, not the first chunk.
- whisper-rs abort callback must be passed pre-boxed (upstream type bug).
- See DECISIONS.md: vendored whisper.cpp fix, speaker tuning, loop rule.
