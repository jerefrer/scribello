# Glossary benchmark

Does a glossary of Buddhist terms improve Whisper transcription, and how should
it be used? Run on 2026-11-03 against English teachings with an edited reference
transcript. These scripts are kept so the protocol can be re-run (French
material, a new engine, a regression check), not as application code.

## Data

- **Audio:** *KPS WF – Shantideva's Ninth Chapter Part 3 of 3 – Lisboa – Oct 2019*,
  English tracks, under `padmakara-backend-frontend/IGNORE/`.
- **Reference:** `PemaSherab-WFletcher-IXChapter-Part_3_of_3_(ProvEdition).pdf` in
  `IGNORE/transcripts-corpus/`. It is an *edited* transcript, not verbatim, so
  absolute WER is inflated for every arm alike; only differences between arms mean
  anything.
- **Glossary:** built from Parts 1 and 2 only, never from the test set.

## Dependencies

- `whisper.cpp` (`brew install whisper-cpp`) with `ggml-large-v3.bin` and
  `ggml-large-v3-turbo.bin` in `~/.cache/whisper-cpp/`.
- The read-along pipeline (`padmakara-pipeline/read-along`): `sections.py` and
  `evaluate.py` import `align.py` from it for PDF extraction and
  `locate_section`. Run Python through its env:
  `uv run --with jiwer --with rapidfuzz --with requests python …`.
- Metal is blocked inside the Claude Code sandbox: whisper.cpp aborts with
  `GGML_ASSERT(buffer) failed`. Run the transcription steps unsandboxed.

## Scripts

| File | Role |
|---|---|
| `sections.py` | Extract the three PDFs into `sections.json` |
| `build_glossary.py` | Rank candidate terms from Parts 1–2; write the prompt lists (IAST and ASCII, ≤180 tokens) and the full list. `MIN_COUNT` sets the frequency floor |
| `terms.py` | Transliteration-tolerant key (`Śāntideva` == `Shantideva`) and ASCII conversion |
| `run.sh` | Benchmark 1: whole tracks through `whisper-cli`, four prompt arms per model |
| `cut_chunks.py` | Benchmark 2: cut tracks into ~60 s chunks at silences |
| `bench2.py` | Benchmark 2: per-chunk prompts against `whisper-server` (arms A–D) |
| `normalize.py` | Rewrite near-miss terms into the glossary's exact spelling |
| `evaluate.py` | WER, term recognition, exact spelling, false insertions. Configured by env vars `OUT`, `GLOSSARY`, `TERMS=full`, `TAIL`, `REGION_FROM`, `MODELS`, `ARMS` |
| `corpus_eval.py` | Benchmark 3: the same metrics for the app's own transcripts against any set of reference PDFs (see its docstring) |

`glossaries/` holds the lists used in the runs, for reference. The scripts read
their inputs from the working directory, so regenerate them with
`build_glossary.py` rather than pointing at these copies.

Known gap: `evaluate.py` counts loops per segment and misses loops inside a
segment (chunked runs). Count repeated *lines* instead; benchmark 2's loop
figures below come from a line-level recount.

## Results

### Benchmark 1: 5 tracks, ~50 min, fixed prompt over whole tracks

| Model | Arm | Terms recognised | Exact spelling | Loop events |
|---|---|---|---|---|
| turbo | none | 54.5% | 34% | 0 |
| turbo | glossary as initial prompt | 59.1% | 34% | 0 |
| turbo | IAST glossary, carried every window | 64.3% | 42% | 0 |
| turbo | ASCII glossary, carried | 65.6% | 28% | 0 |
| large-v3 | none | 65.6% | 32% | 4 (one ate 7 min) |
| large-v3 | initial prompt | 32.5% | 50% | 6 |
| large-v3 | IAST glossary, carried | 64.9% | 89% | 0 |
| large-v3 | ASCII glossary, carried, + normalisation | **73.4%** | **99%** | 0 |

### Benchmark 2: 18 tracks, ~3 h, large-v3, 60 s chunks, normalisation on

| Arm | All 347 term occurrences | Long tail (58 outside the top 40) | Loop events |
|---|---|---|---|
| A: fixed, 40 most frequent | 62.5% | 62.1% | 0 |
| B: fixed, 40 "hard" (not in the English dictionary) | 62.2% | 62.1% | 2 |
| C: two-pass, terms chosen per passage | 63.4% | 67.2% | 2 |
| D: rolling, terms from the previous passage | 63.1% | 62.1% | 2 |

### Benchmark 3: 3 h 15 of Padmakara teachings, whole app pipeline (2026-12-17)

Twelve tracks of Jigmé Khyentsé Rinpoché from four retreats (2023–2026, about
12 min each) and 51 min of Pema Wangyal Rinpoché, each with Padmakara's edited
transcript as reference (`corpus_eval.py`). Transcribed with
`examples/transcribe.rs` (one speaker, any language, the Buddhist example
glossary). A 30 min talk by Wulstan Fletcher was dropped: its PDF is the book
edition, not a transcript, and no passage could be matched.

| Model | Arm | WER | Terms recognised | False insertions |
|---|---|---|---|---|
| large-v3 | 0.2.5 | 22.9% | 61.7% | 7 |
| large-v3 | prompt carried into every window (0.2.6) | 22.6% | **67.0%** | 6 |
| turbo | 0.2.5 | 23.6% | 60.0% | 5 |
| turbo | prompt carried (0.2.6) | 23.6% | 58.3% | 3 |

115 term occurrences in the references: differences of two or three terms are
noise. Normalisation changes can be measured without decoding again:
`examples/renormalize.rs` restores Whisper's words from the bracketed heard
forms and normalises them anew.

## Conclusions

1. Carry the glossary into every window (`--carry-initial-prompt`). As an
   initial prompt only, it does little, and on large-v3 it made things worse.
2. Prompt in ASCII: more terms fit in the ~224-token budget (40 vs 31), and
   recognition is better. Restore the house spelling afterwards.
3. Spelling normalisation against the full glossary does most of the work:
   ~97–99% exact spelling, no false rewrites in 678 replacements reviewed by
   hand. Exact key matches override the dictionary (samsara, nirvana and
   Mahayana are English dictionary words). Fuzzy matches apply only to
   non-dictionary words, and multi-word joins only to pieces of 4+ letters.
4. large-v3 follows the glossary's spelling far better than turbo (89% vs 42%
   before normalisation) and is about 2× slower on Apple Silicon.
5. Per-passage prompts are not worth it: 83% of term occurrences fall in the top
   40, so the long tail is too rare to move the total. C's tail gain is
   3 occurrences out of 58.
6. A carried glossary reduces loops but does not eliminate them. Chunk at
   silences (a loop cannot outlive its chunk), detect repeated lines, and
   re-transcribe that chunk without context.
7. Not covered: French audio, a cloud engine, or an LLM correction pass.
