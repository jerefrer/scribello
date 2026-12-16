<p align="center">
  <img src="docs/icon.png" alt="Scribello" width="160" />
</p>

<h1 align="center">Scribello</h1>

<p align="center">
  <strong>Drop a recording. Teach it your words.<br />Click any word to hear it and fix it.</strong>
</p>

<p align="center">
  <sub><strong>A glossary, not a find-and-replace</strong> — your names and terms guide the recognition itself<br />
  <strong>Click a word, hear it</strong> — the audio jumps there and you type the fix in place<br />
  <strong>Media keys and shortcuts</strong> — play and rewind from Word or any other app</sub>
</p>

<p align="center">
  <a href="https://github.com/jerefrer/scribello/releases/latest"><img src="https://img.shields.io/github/v/release/jerefrer/scribello?style=flat-square&label=download&color=2e5aa6" alt="Latest release" /></a>
  <img src="https://img.shields.io/badge/macOS%20·%20Windows%20·%20Linux-5c524a?style=flat-square" alt="macOS, Windows, Linux" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-5c524a?style=flat-square" alt="MIT licence" /></a>
  <img src="https://img.shields.io/badge/100%25-offline-4f7a52?style=flat-square" alt="Works offline" />
</p>

<p align="center">
  <a href="#install"><strong>Download Scribello →</strong></a>
  &nbsp;·&nbsp;
  <a href="https://jerefrer.github.io/scribello/">Website</a>
</p>

<p align="center">
  <img src="docs/screenshot-editor.png" alt="Scribello: a transcript with two named speakers, glossary corrections underlined, and the word being spoken highlighted" width="860" />
</p>

---

Give Scribello an interview, a lecture, a meeting or a podcast. A few minutes
later you have a clean transcript: who said what, every name spelled your way,
every word tied to its sound. Hear a mistake? Click it, type the fix, keep
listening.

There is nothing to learn: drop a file, watch it write, fix what needs fixing.
Nothing leaves your computer. No account, no subscription, no upload.

## Fix it right where you hear it

The transcript *is* the player. No juggling between an audio app and a text
file:

- **Click any word** — the audio jumps back to it and your cursor is already
  there. Type the correction as in any document and keep listening.
- **The word being spoken is highlighted**, so you never lose your place.
- **Your keyboard's media keys just work**, from any app, even while you type
  in Word: <kbd>⏯</kbd> plays and pauses, <kbd>⏮</kbd> and <kbd>⏭</kbd> skip
  back and forward 3 seconds.
- **No media keys? Global shortcuts do the same**, and you can change them in
  Settings:

  | macOS | Windows / Linux | Action |
  | --- | --- | --- |
  | <kbd>⌥</kbd> <kbd>⌘</kbd> <kbd>Space</kbd> | <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>Space</kbd> | Play / pause |
  | <kbd>⌃</kbd> <kbd>⌥</kbd> <kbd>←</kbd> / <kbd>→</kbd> | <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>←</kbd> / <kbd>→</kbd> | Back / forward 3 seconds |

## Your glossary, heard by the recognition itself

Speech recognition stumbles on proper names and specialist vocabulary. Give
Scribello yours and it listens for them. This is not a find-and-replace run
afterwards: your terms (the ones you use most, as many as the model accepts)
are handed to the speech model *before* it listens, so it expects them and
writes them down correctly in the first place. Whatever still comes out
slightly off is then brought to your exact spelling (`Dvorak` → `Dvořák`),
diacritics included. Every correction is underlined, and one click puts back
what it heard. Common words are protected, so the glossary never turns an
ordinary word into a name.

The glossary starts empty. Add terms one by one, or import a text file with one
term per line. A Buddhist vocabulary (Sanskrit and Tibetan terms) ships as a
ready-made example. The approach is measured in [`benchmark/`](benchmark/README.md).

## Two languages, one transcript

A teaching with an interpreter, a bilingual interview: most apps pick one
language for the whole file, and everything said in the other one comes out
translated or garbled. Scribello listens passage by passage and writes each one
in the language it was spoken in. Tell it which languages to expect, or let it
work them out. Music, jingles and chanting are marked instead of being filled
with invented sentences, and a click still plays them.

## Record a call

Scribello can record a video call or any meeting playing on your computer: the
sound of the other side, plus your own microphone if you want it. While the
call runs, live captions float over your meeting, with an optional line
translating what is said. When the call ends, the recording lands in your
list, ready to be transcribed in full like any other file.

- **Wear headphones.** With speakers, your microphone picks the call up a second
  time and every sentence is recorded twice. You can also record without your
  microphone.
- **The captions hear the call only**, never your microphone. A live draft is
  kept next to the recording, read-only, until you transcribe it in full.
- **Live translation** goes from English into French, Spanish, German, Italian,
  Portuguese, Dutch or Russian. English is the only source language.
  Translation models will be downloaded on demand, one language at a time, and
  then work offline, once the project publishes them. They are not published
  yet: until then, live translation is unavailable.
- **macOS 14.6 or later** is needed to record a call (the rest of the app still
  runs on macOS 12).
- **Windows** is supported through the system's loopback capture. It has not
  been tested on real hardware yet: it waits for a tester to follow
  [`docs/windows-call-test.md`](docs/windows-call-test.md).
- **Linux** does not support call recording.

## And everything around it

- **Top-quality recognition.** Whisper large-v3 runs on your own computer, using its graphics processor when it has one. A faster model is one click away.
- **Dozens of languages**, detected automatically, passage by passage.
- **Speakers told apart.** Name someone once and it follows them everywhere.
- **Export anywhere:** Word (.docx), plain text or subtitles (.srt), with or without timestamps and speaker names.
- **Find anything.** Search every transcript at once, accents and capitals ignored.
- **Always up to date.** New versions install quietly in the background.

<table>
  <tr>
    <td width="50%"><img src="docs/screenshot-progress.png" alt="A transcription in progress with its live preview" /></td>
    <td width="50%"><img src="docs/screenshot-glossary.png" alt="The glossary of names and terms" /></td>
  </tr>
  <tr>
    <td align="center"><sub>Follow the transcription as it happens</sub></td>
    <td align="center"><sub>Teach it the names and terms you use</sub></td>
  </tr>
</table>

## Install

| System | Download |
| --- | --- |
| **macOS** 12 or later, Apple Silicon and Intel | [Scribello-macOS.dmg](https://github.com/jerefrer/scribello/releases/latest/download/Scribello-macOS.dmg) — open it and drag Scribello into Applications |
| **Windows** 10 and 11 | [Scribello-Windows-setup.exe](https://github.com/jerefrer/scribello/releases/latest/download/Scribello-Windows-setup.exe) |
| **Linux** | [Scribello-Linux.AppImage](https://github.com/jerefrer/scribello/releases/latest/download/Scribello-Linux.AppImage) or [.deb](https://github.com/jerefrer/scribello/releases/latest/download/Scribello-Linux.deb) |

All versions are on the [releases page](https://github.com/jerefrer/scribello/releases).

On first launch Scribello downloads its speech model once (1.6 GB for the fast
model, 3.1 GB for the most accurate one). After that it works without an
internet connection.

> [!NOTE]
> Windows and Linux builds come from the same code but have been tested less
> than the Mac version. Reports are welcome in the
> [issues](https://github.com/jerefrer/scribello/issues).

<details>
<summary><strong>Windows says it “protected your PC”?</strong></summary>

<br />

Click **More info**, then **Run anyway**. Windows shows this for new apps
that have not yet built a reputation with Microsoft. Scribello is open source
and built in public by the [release workflow](.github/workflows/build.yml);
the Mac version is signed and notarized by Apple.

</details>

<details>
<summary><strong>Linux: the AppImage does not start?</strong></summary>

<br />

Make it executable once: right-click → Properties → Permissions → “Allow
executing file as program”, or `chmod +x Scribello-Linux.AppImage`.

</details>

## Privacy

Your recordings and transcripts never leave your computer: recognition,
speaker separation and editing all run locally. Scribello has no account, no
analytics and no telemetry. It goes online for two things only:

- **Downloading its speech models**, from [Hugging Face](https://huggingface.co)
  (Whisper) and this project's GitHub releases (the speaker models), when you
  click *Download* on first launch or in Settings.
- **Checking for a new version**, on GitHub, shortly after launch and every
  few hours. You can turn this off in *Settings → About*.

Neither request contains audio, text or anything about you beyond what any web
request carries (your IP address, the app's name and version).

## For developers

Scribello is a [Tauri 2](https://tauri.app) app: a React interface over a Rust
engine built on [whisper.cpp](https://github.com/ggml-org/whisper.cpp) and
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx).

<details>
<summary><strong>Build from source</strong></summary>

<br />

Requirements: Rust 1.90+, Node 20+, CMake, and the Xcode command-line tools on macOS
(the Vulkan SDK on Windows and Linux).

```bash
npm install
npm run tauri dev        # the app, with live reload
npm run dev              # the interface alone in a browser, with demo data
npm test                 # interface tests
cd src-tauri && cargo test --lib   # engine tests
npm run tauri build      # installers in src-tauri/target/release/bundle
```

Run the engine without the interface:

```bash
cd src-tauri
cargo run --release --example transcribe -- path/to/audio.mp3 [fast] [speakers]
```

Set `SCRIBELLO_LANGUAGES=en,fr` to list the languages to expect (default: any).

Models live in the app data folder
(`~/Library/Application Support/me.frerejeremy.scribello/models` on macOS).
Design notes are in [`docs/design.md`](docs/design.md) and the reasoning behind
technical choices in [`DECISIONS.md`](DECISIONS.md).

</details>

<details>
<summary><strong>Releasing</strong></summary>

<br />

Push a `v*` tag. The [build workflow](.github/workflows/build.yml) builds the
installers for the three systems and drafts a release with a signed
`latest.json`; publishing the draft delivers the update to every installed copy.

</details>

## Credits

Scribello stands on the shoulders of
[Whisper](https://github.com/openai/whisper) and
[whisper.cpp](https://github.com/ggml-org/whisper.cpp),
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) with the
[pyannote](https://github.com/pyannote/pyannote-audio) segmentation and
[3D-Speaker](https://github.com/modelscope/3D-Speaker) models and k2-fsa's
[Zipformer audio tagging](https://huggingface.co/k2-fsa/sherpa-onnx-zipformer-small-audio-tagging-2024-04-15) model,
[Silero VAD](https://github.com/snakers4/silero-vad) for the live captions,
[Helsinki-NLP's OPUS-MT](https://github.com/Helsinki-NLP/Opus-MT) translation models
(CC BY 4.0, converted to safetensors for Scribello),
[candle](https://github.com/huggingface/candle),
[Tauri](https://tauri.app), [TipTap](https://tiptap.dev) and
[FrequencyWords](https://github.com/hermitdave/FrequencyWords).

Code under the [MIT licence](LICENSE). The bundled word lists are CC BY-SA 4.0
(see [`SOURCE.md`](src-tauri/resources/wordlists/SOURCE.md)); the bundled sound
classifier is Apache 2.0 (see [`SOURCE.md`](src-tauri/resources/sound-tagging/SOURCE.md));
the bundled Silero VAD voice activity model is MIT (see
[`SOURCE.md`](src-tauri/resources/vad/SOURCE.md));
the speech models are downloaded under their own licences (MIT, Apache 2.0):
Whisper from its publisher, the speaker models from an unmodified mirror in the
[`models-speaker-v1`](https://github.com/jerefrer/scribello/releases/tag/models-speaker-v1)
release, with their licences and origin. The optional translation models (French, Spanish, German,
Italian, Portuguese, Dutch and Russian) are Helsinki-NLP's OPUS-MT models under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), converted to
safetensors for Scribello (see
[`scripts/convert-translation-model.py`](scripts/convert-translation-model.py)).

## Support

Scribello is free. If it earns its place in your work, you can
[support my work](https://frerejeremy.me). I hope that the tools I build will
help the Dharma flourish — translation, publication, the practical work that
surrounds them. I also back a few other causes and organizations I believe in.

<p>
  <a href="https://github.com/sponsors/jerefrer"><img src="https://img.shields.io/badge/Sponsor-on%20GitHub-ea4aaa?style=flat-square&logo=githubsponsors&logoColor=white" alt="Sponsor on GitHub" /></a>
  <a href="https://buymeacoffee.com/frerejeremy"><img src="https://img.shields.io/badge/Buy%20me%20a-coffee-ffdd00?style=flat-square&logo=buymeacoffee&logoColor=black" alt="Buy me a coffee" /></a>
</p>

<a href="https://frerejeremy.me"><img src="docs/avatar.png" alt="" width="20" height="20" align="middle" /></a>&nbsp;<a href="https://frerejeremy.me"><em>Jérémy Frère</em></a>
