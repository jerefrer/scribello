# Verba

Free, open-source desktop app that turns a recording into an editable
transcript, entirely on your computer. For anyone: lectures, interviews,
meetings, talks.

- Drop an audio or video file, press **Transcribe**.
- Whisper large-v3 (or the faster turbo model) running locally, on the GPU
  where available.
- Speakers told apart automatically; rename them once, everywhere.
- A glossary of your names and jargon, in your own spelling (diacritics
  welcome), that guides recognition and corrects spelling afterwards. Every
  correction is marked and revertible. It starts empty; a Buddhist vocabulary
  list ships as an example.
- Click any word to play from there; the spoken word is highlighted.
- Global shortcuts drive playback while you type in Word.
- Export to Word (.docx), text, or subtitles (.srt).

Design: [docs/design.md](docs/design.md). Decisions: [DECISIONS.md](DECISIONS.md).
The glossary approach is backed by [benchmark/README.md](benchmark/README.md).

## Status

macOS (Apple Silicon) first. Windows and Linux build from the same code but
are untested.

## Develop

Requirements: Rust (stable, 1.90+), Node 20+, CMake, Xcode command-line tools.

```bash
npm install
npm run tauri dev        # the app
npm run dev              # the interface alone in a browser, with mock data
npm test                 # interface tests
cd src-tauri && cargo test --lib   # engine tests
```

Run the engine without the interface:

```bash
cd src-tauri
cargo run --release --example transcribe -- path/to/audio.mp3 [fast] [speakers]
```

Models are downloaded on first use into the app data folder
(`~/Library/Application Support/me.frerejeremy.verba/models` on macOS).

## Build

```bash
npm run tauri build      # .app and .dmg in src-tauri/target/release/bundle
```

## Licences

Code: MIT. Bundled word lists (spelling-correction guard): CC BY-SA 4.0, see
`src-tauri/resources/wordlists/SOURCE.md`. Models are downloaded from their
publishers: Whisper (MIT), pyannote segmentation 3.0 (MIT), 3D-Speaker ERes2Net
(Apache 2.0).
