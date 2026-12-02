# Call recording with live captions — design

Date: 2026-12-02
Status: draft, awaiting approval

## Intent

A friend of Jérémy's is learning English and follows teachings and meetings on
Zoom. Seeing written down what he hears helps him a great deal. Zoom does not
always offer captions (the host must enable them), and participants are rarely
allowed to record locally.

Scribello will therefore:

1. **Record a call** from the computer itself: the sound of the other
   participants plus the user's own microphone.
2. Optionally show **live captions** on top of the call, in the language
   spoken (mostly English), with an optional **live translation** line below
   (French by default) that he can hide.
3. When the call ends, **offer the usual full transcription** of the
   recording, which is of better quality (large model, speakers, glossary,
   music skipping). This is the main product; the live captions are an aid
   while listening.

Success: during a one- or two-hour Zoom on a 16 GB Apple Silicon laptop
(MacBook Air M4 class), captions keep up with speech with a delay of one to
three seconds, the call itself stays smooth, and the full transcript is one
click away when he presses Stop.

## Goals

- Start a call recording by hand from Scribello, on macOS first, then Windows.
- Capture system audio (the call) and the microphone, mixed into one recording
  that is kept as an ordinary Scribello recording.
- Live captions in any language Whisper recognises, shown in an always-on-top
  window that also floats over a full-screen Zoom.
- Live translation of each finished sentence into a chosen target language,
  English → French by default.
- On Stop: keep the recording and open the existing "new transcription" sheet
  for it, prefilled, so the high-quality transcript is one confirmation away.
- Keep the live captions text as a draft available until the full transcript
  exists.

## Non-goals (for this project)

- Automatic start when Zoom opens or a meeting is detected. Recording starts
  only when the user asks.
- Live speaker labels, live glossary correction, live editing of captions.
- Translating the full (after-the-fact) transcript. Possible later.
- High-quality LLM translation. Possible later as an optional "quality" mode.
- Linux call capture. Linux keeps file transcription only.
- Captions for audio playing on the computer outside a call (works in
  practice, but not designed or tested for).

## Anti-goals

- Recording without a clear, constant sign that it is happening. A visible
  recording indicator with elapsed time is always on screen while recording.
- Captions that make the call stutter or the laptop unusable. If the machine
  cannot keep up, captions must fall behind or drop, never the recording or
  the call.
- Losing a recording. A crash or quit mid-call must leave a playable file of
  everything captured up to that point.
- A permission prompt that looks like screen spying. The macOS approach must
  ask for audio recording only.

## Constraints

- Scribello is a Tauri 2 app (Rust engine, React/TS interface), MIT licensed,
  free, shipped as one universal macOS installer plus Windows and Linux
  installers. Its minimum macOS is 12.0; call capture needs **macOS 14.6+**
  (Core Audio process taps). On older macOS the "Record a call" entry is shown
  disabled with a one-line reason; file transcription is unchanged.
- whisper.cpp through whisper-rs 0.16, Metal on macOS, Vulkan elsewhere.
  Models available today: large-v3 ("accurate") and large-v3-turbo ("fast").
- The existing transcription queue runs one job at a time on one background
  thread holding one loaded Whisper model (`Jobs.engine`).
- Translation models must have a licence compatible with free distribution in
  an MIT app (Opus-MT models are CC-BY 4.0: attribution in the app's credits,
  as already done for the sound tagging model).
- Interface strings go through the existing i18n file (French and English).
- Jérémy can test on macOS only. The Windows part must be written to be
  verifiable by someone else with a short manual test list.

## Approaches considered

1. **Chosen — Core Audio process taps + Whisper on short chunks.**
   - On macOS, capture via Core Audio taps (14.6+, the floor of cpal's loopback), which ask only for the
     "audio recording" permission. On Windows, use WASAPI loopback.
   - Microphone through the regular input APIs.
   - Live captions: detect pauses, then send each chunk to the
     large-v3-turbo model already used by Scribello. All Whisper languages;
     one to three seconds of delay.
   - Translation: one small Opus-MT model per language pair, applied to each
     finished sentence.
   - Most code is reused; this has the simplest permission story.
2. **ScreenCaptureKit audio capture.**
   - Works from macOS 13.
   - Asks for "Screen Recording" permission and shows the screen-recording
     indicator: alarming when only sound is wanted.
   - Rejected: no target machine needs macOS 13.
3. **A true streaming recogniser (sherpa-onnx streaming Zipformer).**
   - Near word-by-word and very light.
   - Good only for English and a few languages, and it is an extra model.
   - Rejected: Whisper is fast enough on the target machines and covers every
     language.

User decision: approach 1.

## Decisions made with Jérémy

- **Captions window:**
  - Default shape is a **subtitle bar at the bottom** of the screen: wide,
    showing the previous sentence and the current one.
  - A setting switches to a **floating panel** (narrow column with the last
    few sentences, scrollable). Both are the same always-on-top window.
  - The window can be moved and resized. Scribello remembers position, size
    and shape.
- **Caption content:**
  - The English (source) line is large. The sentence still being heard is
    shown dimmed and may change; it becomes final at the next pause.
  - The translation line is smaller and discreet, under each finished
    sentence. A one-click **FR** toggle (labelled with the target language
    code) hides or shows it, and the choice is remembered.
- **Window controls:** text size −/+, a red recording dot with elapsed time,
  and **Stop**.
- **Translation targets:** a list of pairs offered from the source language.
  - From English: French (default), Spanish, German, Italian, Portuguese,
    Dutch, Russian, and others only if a quality check passes.
  - Each pair is downloaded on demand, like the Whisper models.
  - Pairs with poor quality are not offered.
- **Platforms:** macOS first, then Windows in the same project. From then on
  every release ships both. A tester is available for Windows and runs the
  manual test list on each release.
- **Microphone:** the start sheet asks plainly "Record my microphone: yes /
  no". When yes, it invites the user to wear headphones, because with
  speakers the microphone picks up the call again and every remote sentence
  would be recorded twice. The last choice is remembered (default: yes).
- **Translation sources:** from English only in this project. The
  translation code is generic over language pairs, so adding a pair later
  (e.g. Spanish → French) means listing a model and passing its quality
  check, with no new code.

## The design

### Recording

- **Starting:** a "Record a call" button sits next to the existing way to add
  a file. It opens a small sheet with:
  - the call sound is always captured;
  - "Record my microphone: yes / no", with a choice of microphone and, when
    yes, a one-line invitation to wear headphones;
  - if a transcription is running, a note saying so, with an action to put
    it back in the queue (cancel and requeue) so the call gets the GPU;
  - "Show live captions" (on by default) with the source language (the usual
    language picker, default from settings);
  - "Translate into" (default French, or off).
  
  Then press Start.
- **Capture (macOS):**
  - A Core Audio process tap on all system output, excluding Scribello's own
    process, mixed with the chosen microphone.
  - Builder's call, noted in the plan: capturing a single application (Zoom)
    instead of all system output. All output is simpler and works with any
    call app; system sounds (notifications) are the cost.
- **Capture (Windows):** WASAPI loopback on the default output device plus
  the chosen microphone.
- **Mixing and storage:**
  - The two streams are resampled to 16 kHz mono. The recording file gets the
    mix (call + microphone when enabled), at matching levels; no echo
    cancellation in this project.
  - **Live captions listen to the call stream only**, never the microphone:
    the user does not need his own words captioned, and this keeps echo out
    of the captions even without headphones.
  - The mix is written continuously to a file in the recording's own folder
    in Scribello's data directory, in a format that stays playable if
    writing stops abruptly (e.g. WAV with the header updated periodically, or
    a chunked format). This satisfies the "never lose a recording"
    anti-goal.
  - 16 kHz mono is what the engine needs, so the file feeds the full
    transcription directly. Playback in the editor works with this format.
- **During recording:**
  - The recording shows in the sidebar as "Recording…" with its elapsed time.
  - App Nap is kept off, as for transcriptions.
  - Queued file transcriptions wait until the recording stops, so the GPU
    stays free for the call and the captions.
  - The queue's idle Whisper model (which `Engine` keeps loaded after a job)
    is unloaded at call start, so the accurate model never sits in memory
    next to the live one.
  - These are my calls (Claude's), not Jérémy's.
- **Ownership of the audio:** a call recording's audio lives in the entry's
  own folder, unlike imported files.
  - Deleting the entry warns that the audio is deleted too.
  - A "Save the audio as…" action exports a copy.
  - My call.
- **Stopping:**
  - Use Stop in the captions window, a Stop button in the main window, or
    quit the app (asks for confirmation, then stops cleanly).
  - The file is finalised and becomes an ordinary recording entry. The
    existing "new transcription" sheet opens for it, prefilled from the live
    session's language, with a one-line hint that this gives a better
    transcript than the live captions.
  - Dismissing the sheet keeps the recording and the draft; the full
    transcription can be started later from the entry.

### Live captions

- A separate worker, not the transcription queue, holds its own
  large-v3-turbo context. Memory on 16 GB machines is acceptable (about
  1.6 GB of model); the accurate model is not loaded at the same time.
- **Cutting the speech:**
  - A voice activity detector (Silero VAD; sherpa-onnx, already bundled,
    ships one) splits the captured audio at pauses.
  - While speech continues, the current utterance is re-recognised about once
    a second to update the dimmed partial line.
  - At a pause, or once an utterance reaches about 15–20 seconds, it is
    recognised one last time and becomes final.
- **Previous text** from the same utterance is not fed as a prompt, to avoid
  Whisper's repetition loops (`repeat.rs` already guards the batch path; the
  live path should reuse that guard).
- **Falling behind:** if the worker falls behind, partial updates are skipped
  first; final sentences are never skipped, they only arrive later. The
  recording is never affected.
- **Draft:** final sentences, with their timestamps relative to the
  recording, are saved as a draft transcript for the entry.
  - The editor shows it **read-only**, under a "Live draft" banner with the
    action to start the full transcription, until that transcription
    replaces it.
  - Read-only because the editor prefers a saved edited document over the
    engine result. An edited draft would hide the full transcript.
  - My call.

### Translation

- Opus-MT (MarianMT) models, one per language pair, converted for local
  inference.
  - Builder's call: a runtime that runs on macOS and Windows without
    conflicting with the onnxruntime that sherpa-onnx already links, e.g.
    CTranslate2 or the same onnxruntime.
  - Models are hosted where Scribello can download them reliably and listed
    in `models.rs` like the others.
- Each final sentence is translated once, in order, on its own worker.
  Partials are not translated.
- Pairs available are those whose source matches the caption language. If
  the user picked "any language" and Whisper detects another one, the
  translation line shows nothing for those sentences rather than a wrong pair.
- Credits for each model's licence are added where the sound model is
  credited.
- **Quality check per pair:**
  - The builder translates a small fixed set of real teaching/meeting
    sentences (about 30) with each candidate model and drops pairs whose
    output is often wrong in meaning.
  - English → French is submitted to Jérémy for approval.
  - My call.

### Signing and permissions

Released macOS builds are already Developer ID signed and notarized
(v0.2.0–v0.2.4), so the audio-recording permission survives updates. The
phase file's unchecked "notarization" item is stale. Development builds are
ad-hoc signed and may ask again; that is acceptable.

### Captions window

- A second Tauri window: borderless, always on top, visible on all spaces and
  over full-screen apps (on macOS: the window level and collection behaviour
  that allow this). Semi-transparent dark background so text reads over any
  video.
- **Bar shape (default):**
  - Wide, centred near the bottom of the screen, above where call controls
    usually sit.
  - Shows the previous final sentence (dimmed, with its translation) and the
    current one.
- **Panel shape:** a narrow column with the last several sentences and their
  translations, scrollable back over the whole session. The newest sentence
  is at the bottom and auto-scrolls unless the user has scrolled up.
- **Controls** appear on hover, except the recording dot and timer which stay
  visible: target-language toggle, A−/A+, Stop, and a small "shape" switch
  (bar/panel), mirroring the setting.
- Position, size, shape, text size and translation visibility persist in
  settings.

### Settings

A "Calls" section holds:
- default microphone;
- captions on/off by default;
- default translation target;
- captions shape (bar/panel);
- the downloaded translation models, with sizes and delete buttons.

### Windows

The same flow and windows; only capture differs (WASAPI loopback).

The CI already produces a Windows installer, but no one has run one on a real
PC yet. The first step of the Windows part is therefore to have the tester
install today's release and confirm that file transcription works, before
any call code is judged.

Every release ships Windows, with a short manual test list for the tester:
- capture of a Zoom call and the mic;
- captions over full-screen Zoom;
- stop and full transcription;
- a crash mid-call leaves a playable file.

## Left to the builder

- Exact Core Audio tap API usage and permission request flow, including what
  the user sees if permission is denied (a sheet explaining where to allow
  it in System Settings).
- Exact file format for the crash-safe recording and how it is finalised.
- VAD parameters, partial-update cadence, maximum utterance length; tune on
  real recordings.
- Translation runtime and model conversion/hosting.
- How the live worker and the queue share the GPU when the user starts a file
  transcription during a call (the design says the queue waits; the builder
  confirms that is enough).
- Testing strategy for capture code that needs real devices (unit tests for
  mixing, VAD cutting and draft assembly on recorded fixtures; manual tests
  for capture).
