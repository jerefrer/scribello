<p align="center">
  <img src="docs/icon.png" alt="Scribello" width="160" />
</p>

<h1 align="center">Scribello</h1>

<p align="center">
  <em>Your recordings, written out — privately, on your own computer.</em>
</p>

<p align="center">
  <a href="https://github.com/jerefrer/scribello/releases/latest"><img src="https://img.shields.io/github/v/release/jerefrer/scribello?style=flat-square&label=download&color=b9562a" alt="Latest release" /></a>
  <img src="https://img.shields.io/badge/macOS%20·%20Windows%20·%20Linux-5c524a?style=flat-square" alt="macOS, Windows, Linux" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-5c524a?style=flat-square" alt="MIT licence" /></a>
  <img src="https://img.shields.io/badge/100%25-offline-4f7a52?style=flat-square" alt="Works offline" />
</p>

<p align="center">
  <a href="https://github.com/jerefrer/scribello/releases/latest"><strong>Download Scribello →</strong></a>
  &nbsp;·&nbsp;
  <a href="https://jerefrer.github.io/scribello/">Website</a>
</p>

<p align="center">
  <img src="docs/screenshot-editor.png" alt="Scribello: a transcript with two named speakers, glossary corrections underlined, and the word being spoken highlighted" width="860" />
</p>

---

Drop an interview, a lecture, a meeting or a podcast into Scribello. A few
minutes later you have a clean transcript: who said what, every name spelled
the way you spell it, and every word linked to the moment it was spoken.

Nothing leaves your computer. No account, no subscription, no upload.

## What it does

- **Drag, drop, done.** Any audio or video file — MP3, M4A, WAV, MP4, MOV and more.
- **Top-quality recognition, locally.** Whisper large-v3 runs on your own machine, on the graphics chip when there is one. A faster model is one click away.
- **Speakers told apart.** Paragraphs are labelled by voice. Name a speaker once and it changes everywhere.
- **A glossary that knows your words.** Add the names, jargon and foreign terms of your field. Scribello listens for them and spells them exactly as you wrote them, diacritics included. Every correction is underlined and can be undone in one click.
- **Edit like a document, listen like a player.** Click any word to hear it; the word being spoken is highlighted as the audio plays.
- **Type in Word, drive the audio from anywhere.** Global shortcuts play, pause and skip back while you work in another app.
- **Export** to Word (.docx), plain text or subtitles (.srt), with or without timestamps and speaker names.
- **Find anything.** Search every transcript at once, accents and capitals ignored.
- **Stays up to date by itself.** New versions download quietly in the background.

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

- **Downloading its speech models**, from [Hugging Face](https://huggingface.co),
  when you click *Download* on first launch or in Settings.
- **Checking for a new version**, on GitHub, shortly after launch and every
  few hours. You can turn this off in *Settings → About*.

Neither request contains audio, text or anything about you beyond what any web
request carries (your IP address, the app's name and version).

## The glossary

Speech recognition stumbles on proper names and specialist vocabulary.
Scribello's glossary fixes this in two ways: the terms you use most are given
to the model as a hint before it listens, and every term is then used to
correct close misspellings in the result (`Dvorak` → `Dvořák`). Common words
are protected, so the glossary never turns an ordinary word into a name.

The glossary starts empty. Add terms one by one, or import a text file with one
term per line. A Buddhist vocabulary (Sanskrit and Tibetan terms) ships as a
ready-made example. The approach is measured in [`benchmark/`](benchmark/README.md).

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
[3D-Speaker](https://github.com/modelscope/3D-Speaker) models,
[Tauri](https://tauri.app), [TipTap](https://tiptap.dev) and
[FrequencyWords](https://github.com/hermitdave/FrequencyWords).

Code under the [MIT licence](LICENSE). The bundled word lists are CC BY-SA 4.0
(see [`SOURCE.md`](src-tauri/resources/wordlists/SOURCE.md)); models are
downloaded from their publishers under their own licences (MIT, Apache 2.0).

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
