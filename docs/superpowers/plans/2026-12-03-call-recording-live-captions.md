# Call Recording with Live Captions Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let Scribello record a call (system audio and optionally the microphone), show live captions with an optional live translation over a full-screen call, and offer the full high-quality transcription when the call ends, on macOS then Windows.

**Architecture:** A new `call` module in the Rust app owns capture (cpal loopback and microphone), mixing, crash-safe recording, and the live captioner (Silero VAD + a dedicated large-v3-turbo Whisper context). A translation worker runs MarianMT (Opus-MT) models through candle. A second, always-on-top Tauri window renders the captions from events. The recording becomes an ordinary entry whose full transcription goes through the existing queue.

**Tech Stack:**
- Rust: Tauri 2.12, cpal 0.18 (loopback on macOS 14.6+ via Core Audio process taps, on Windows via WASAPI), whisper-rs 0.16, sherpa-onnx 2.0.1 (`VoiceActivityDetector`), rubato, candle (`candle-transformers` Marian), `tokenizers`.
- Frontend: React 19, Tailwind 4, Vite multi-page, vitest.

**Spec:** `docs/superpowers/specs/2026-12-02-call-recording-live-captions-design.md`

## Global Constraints

**Platform and linking**
- Call capture requires **macOS 14.6+**. The spec said 14.4, but cpal's loopback requires 14.6; this is a builder's correction and is logged in DECISIONS.md.
- The app's own minimum stays macOS 12.0. On older systems "Record a call" is shown disabled with a one-line reason.
- CoreAudio must be **weak-linked**: `cargo:rustc-link-arg=-Wl,-weak_framework,CoreAudio` in `build.rs`. Otherwise `_AudioHardwareCreateProcessTap` (macOS 14.2+) stops the app from launching on 12–14.1. This was verified with a probe on 2026-12-03: without the flag the symbol is a strong import; with it, the import is weak.
- Windows: capture through cpal's WASAPI loopback (an input stream on the default output device). Linux: call capture is unsupported, and the entry is hidden.

**Audio**
- All internal audio is 16 kHz mono f32 (`engine::audio::SAMPLE_RATE`).
- The recording file is 16 kHz mono 16-bit WAV.
- Live captions listen to the **call stream only**, never the microphone.

**Live models**
- Live recognition uses large-v3-turbo (`ModelId::WhisperLargeV3Turbo`) in its own context. The accurate model is never loaded at the same time.

**Translation**
- Translation runs from English only. Targets are offered only if they pass the quality check (Task 5).
- English → French is the default target. Licence attribution for each model is added to the credits.

**Copy and settings**
- Every user-facing string goes through `src/lib/i18n.tsx`, in English and French.
- Code, comments and docs are in English.
- New settings fields carry serde defaults, so existing `settings.json` files still load.

**Safety and errors**
- No `unwrap`/`expect` in production paths (`rules/rust`).
- New `unsafe` (for example a raw Objective-C call for the window level) **requires stopping to ask Jérémy first**.

**Releases**
- Every release ships macOS and Windows, and the Windows tester runs `docs/windows-call-test.md`.

## Review Focus

These are the failure modes most likely to hit a user that the task tests do not naturally cover. Each one has a pinned test in the task named.

1. **The app quits or crashes mid-call.** The WAV on disk must still play and contain everything captured up to the last flush (≤ 2 s lost). Pinned in Task 2: `wav_is_readable_after_drop_without_finish`.
2. **The audio-recording or microphone permission is denied, or the output device changes mid-call** (headphones plugged in or out).
   - Expected: the start fails with a clear message pointing to System Settings.
   - On a device change, the stream error is surfaced and the recording keeps what it has; nothing panics.
   - Pinned in Task 3: `start_reports_capture_error_without_creating_entry`, plus manual steps in Task 8.
3. **The captioner falls far behind** (slow machine, long monologue without pauses).
   - Partial updates are dropped first; finals are never dropped.
   - An utterance is forced final at 18 s.
   - Pinned in Task 4: `forces_final_at_max_utterance` and `drops_stale_partials_when_backlogged`.
4. **A transcription is running, or the accurate model is still loaded, when a call starts.**
   - The job is cancelled and requeued, the idle model is unloaded, and queued jobs wait until the call stops.
   - Pinned in Task 3: `call_start_requeues_running_job_and_unloads_engine`.
5. **"Any language" is chosen and Whisper detects a non-English sentence.**
   - The translation line stays empty for that sentence; it never runs the en→X model on another language.
   - Pinned in Task 5: `skips_sentences_not_in_source_language`.

---

## File Structure

**Rust, in `src-tauri/src/call/`, a new module declared in `lib.rs`:**
- `mod.rs`: public types (`CallOptions`, `Support`, `Caption`, events) and `support()`.
- `capture.rs`: opens the cpal streams (call loopback and microphone), resamples to 16 kHz mono, and delivers `Frame`s on a channel.
- `mixer.rs`: aligns and mixes the call and microphone frames for the file.
- `wav.rs`: a crash-safe 16-bit WAV writer.
- `segmenter.rs`: a pure state machine. It turns VAD speech and samples into partial and final utterance requests. No Whisper, no VAD model.
- `live.rs`: the captioner worker. It holds the VAD, runs `Recognizer` on requests and emits `Caption` events.
- `session.rs`: the start/stop lifecycle. It wires capture → mixer → WAV, and the call stream → live → translate, and saves the draft.

**Other Rust files:**
- `src-tauri/src/engine/translate.rs`: Marian translation with candle (`Translator`).
- `src-tauri/src/engine/models.rs` (modify): translation model specs and the live VAD resource path.
- `src-tauri/src/store.rs` (modify):
  - `Meta.source: Source` (`File`/`Call`, defaults to `File`);
  - `Settings.calls: CallSettings`;
  - `draft`/`save_draft`;
  - `delete` also removing call audio.
- `src-tauri/src/jobs.rs` (modify): `hold()`/`release()` for the queue, `requeue_current()`, `unload_engine()`.
- `src-tauri/src/lib.rs` (modify): commands, captions window creation, menu wiring.
- `src-tauri/build.rs` (modify): weak-link CoreAudio.
- `src-tauri/Info.plist` (create): `NSAudioCaptureUsageDescription`, `NSMicrophoneUsageDescription`.
- `src-tauri/Entitlements.plist` (create or modify): `com.apple.security.device.audio-input`.
- `src-tauri/resources/vad/silero_vad.onnx` (create, MIT) and `SOURCE.md`.

**Frontend:**
- `captions.html` and `src/captions/main.tsx`, `CaptionsApp.tsx`, `captionsState.ts` (+ test): the second window.
- `src/components/RecordCallDialog.tsx`: the start sheet.
- `src/lib/api.ts` (modify): call commands, events and types.
- `src/components/Sidebar.tsx`, `TranscriptView.tsx`, `SettingsPage.tsx`, `NewTranscriptionDialog.tsx`, `Home.tsx` (modify).
- `vite.config.ts` (modify): multi-page input.

**Docs:**
- `docs/windows-call-test.md`
- `DECISIONS.md`
- `README.md`
- `docs/index.html` (one features line)

---

### Task 1: Capture foundation (cpal, weak linking, permissions, support check)

**Files:**
- Modify: `src-tauri/Cargo.toml` (add `cpal = "0.18.2"` for all targets)
- Modify: `src-tauri/build.rs` (append the weak-link line for `target_os = "macos"` only, read from `CARGO_CFG_TARGET_OS`)
- Create: `src-tauri/Info.plist`, `src-tauri/Entitlements.plist`
- Modify: `src-tauri/tauri.conf.json` (`bundle.macOS.entitlements`)
- Create: `src-tauri/src/call/mod.rs`, `src-tauri/src/call/capture.rs`
- Test: in-file `#[cfg(test)]` modules

**Interfaces:**
- Produces:
  - `pub enum Support { Ready, Unsupported { reason: String } }` (serde, camelCase, tagged `kind`).
  - `pub fn support() -> Support`:
    - macOS: compares `NSProcessInfo.operatingSystemVersion` against 14.6. `objc2-foundation` already has `NSProcessInfo`; add the `NSProcessInfo` version feature if it is needed.
    - Windows: `Ready`.
    - Other: `Unsupported`.
  - `pub struct Frame { pub source: Stream, pub samples: Vec<f32> }`, with `pub enum Stream { Call, Mic }`. Samples are 16 kHz mono.
  - `pub struct Capture` (holds the streams; dropping it stops them).
  - `pub fn start_capture(mic: Option<&str>, tx: std::sync::mpsc::SyncSender<Frame>) -> anyhow::Result<Capture>`. `mic` is a cpal device id string; `None` means no microphone. The call stream is an input stream built on `default_output_device()`.
  - `pub fn microphones() -> anyhow::Result<Vec<MicInfo>>`, with `MicInfo { id: String, name: String, is_default: bool }`.
  - `pub(crate) struct Downmixer` (any channel count to mono) and `pub(crate) struct StreamResampler` (any rate to 16 kHz, streaming, built on rubato `FftFixedIn` like `engine/audio.rs`).

- [ ] **Step 1: Write the failing tests**
  - In `capture.rs`:
    - `downmix_averages_channels`: stereo `[1.0, 0.0, 0.5, 0.5]` gives `[0.5, 0.5]`.
    - `resampler_48k_to_16k_keeps_duration`: push 48 000 samples of a 440 Hz sine in uneven chunks (1000, 4096, rest) and flush. The output length is within ±1 % of 16 000.
    - `resampler_passes_16k_through`: 16 kHz input comes out identical.
  - In `mod.rs`: `support_is_ready_on_this_mac`, gated `#[cfg(target_os = "macos")]`. It asserts `Support::Ready` when the test host reports ≥ 14.6.
- [ ] **Step 2: Run them to verify they fail**
  - Run: `cd src-tauri && cargo test --lib call::`
  - Expected: compile errors (the module does not exist).
- [ ] **Step 3: Implement**
  - Add `Downmixer`, `StreamResampler`, `support()`, `microphones()` and `start_capture()`.
  - The cpal callbacks only downmix and send. Resampling happens on a small forwarding thread per stream, so the audio callback never blocks.
  - Use `try_send`, and count drops in an `AtomicU64` that is logged at stop.
  - Stream errors are logged (`log::warn!`) and forwarded as an `Err` frame marker. Add `pub enum Frame { Audio{..}, Error(String) }` if that is cleaner. Keep the type in the Interfaces block in sync.
- [ ] **Step 4: Info.plist, entitlements and weak link**
  - `NSAudioCaptureUsageDescription`: "Scribello records the sound of your call so it can show live captions and transcribe it."
  - `NSMicrophoneUsageDescription`: "Scribello records your microphone during a call when you choose to."
  - Entitlement: `com.apple.security.device.audio-input` = true.
- [ ] **Step 5: Run tests, and verify the weak link on the real binary**
  - Run: `cargo test --lib call::`. Expected: PASS.
  - Run: `MACOSX_DEPLOYMENT_TARGET=12.0 cargo build --release`, then `nm -m target/release/scribello | grep ProcessTap`. Expected: the line contains `weak external`.
- [ ] **Step 6: Manual smoke (macOS)**
  - Add a temporary `#[ignore]` test, `manual_capture_ten_seconds`, that captures 10 s with the mic and prints peak levels per stream.
  - Run it with music playing and while speaking: `cargo test --lib manual_capture -- --ignored --nocapture`.
  - Expected: both peaks > 0.01, and the macOS permission prompts show the strings above.
- [ ] **Step 7: Commit**
  - `feat(call): capture call audio and microphone at 16 kHz`
  - Add a DECISIONS.md entry: cpal, the 14.6 floor and the weak link.

### Task 2: Mixer and crash-safe WAV writer

**Files:**
- Create: `src-tauri/src/call/mixer.rs`, `src-tauri/src/call/wav.rs`

**Interfaces:**
- Consumes: `Frame`, `Stream` (Task 1).
- Produces:
  - `pub struct Mixer`, with:
    - `pub fn new(with_mic: bool) -> Self`;
    - `pub fn push(&mut self, frame: &Frame)`;
    - `pub fn take_ready(&mut self) -> Vec<f32>`.
  - It emits mixed samples only once both streams have delivered them, or when one stream lags the other by more than 0.5 s, in which case the missing side counts as silence. With `with_mic=false` it passes the call stream through.
  - Mix: `call + mic`, soft-limited with `tanh` above 0.9 to avoid wrap-around clipping.
  - `pub struct WavWriter`, with:
    - `pub fn create(path: &Path) -> anyhow::Result<Self>`;
    - `pub fn write(&mut self, samples: &[f32]) -> anyhow::Result<()>`;
    - `pub fn finish(self) -> anyhow::Result<f64>` (returns the duration in seconds).
  - The writer rewrites the RIFF and data sizes in the header every 2 s of audio, and calls `sync_data`.

- [ ] **Step 1: Write the failing tests**
  - `mixer_passes_call_through_without_mic`: pushing call `[0.1; 160]` gives back the same samples.
  - `mixer_sums_aligned_streams`: call `[0.2; 160]` and mic `[0.1; 160]` give `[0.3; 160]` (± 1e-6).
  - `mixer_fills_silence_when_mic_lags`: push 0.6 s of call and no mic. `take_ready()` returns at least 0.1 s (1600 samples) equal to the call.
  - `mixer_limits_peaks`: call `0.8` plus mic `0.8` gives an output whose absolute value is ≤ 1.0 everywhere.
  - `wav_roundtrip_duration`: write 3 s, finish; the result is 3.0. The file reads back with `symphonia` as 48 000 samples at 16 kHz.
  - `wav_is_readable_after_drop_without_finish` *(Review Focus 1)*: write 5 s, then `drop` without `finish`. Symphonia decodes at least 4 s (header flushed at 2 s and 4 s).
- [ ] **Step 2: Run them to verify they fail**
  - Run: `cargo test --lib call::mixer call::wav`. Expected: compile errors.
- [ ] **Step 3: Implement `Mixer` and `WavWriter`** in their files. Write the header by hand (44-byte PCM header); no new crate.
- [ ] **Step 4: Run the tests.** Expected: PASS.
- [ ] **Step 5: Commit**
  - `feat(call): mix streams into a crash-safe WAV recording`

### Task 3: Call session, store and queue integration (no captions yet)

**Files:**
- Create: `src-tauri/src/call/session.rs`
- Modify: `src-tauri/src/store.rs`, `src-tauri/src/jobs.rs`, `src-tauri/src/lib.rs`, `src/lib/api.ts`

**Interfaces:**
- Consumes: Tasks 1 and 2.
- Produces (Rust):
  - `store::Source { File, Call }`, serialised as `"file"`/`"call"`. `Meta.source` defaults to `File`.
  - A call entry's `audio_path` is `<entry dir>/call.wav`.
  - `Store::entry_dir(&self, id) -> PathBuf`, made public (it is the existing `dir`).
  - `Store::draft(&self, id) -> Result<Option<Transcript>>` and `Store::save_draft(&self, id, &Transcript) -> Result<()>`, stored in `draft.json`.
  - `CallSettings`, nested as `Settings.calls` with `#[serde(default)]`:
    - `record_mic: bool` (true);
    - `mic_id: Option<String>`;
    - `captions: bool` (true);
    - `translate_to: Option<String>` (`Some("fr")`);
    - `shape: CaptionShape { Bar, Panel }` (Bar);
    - `text_size: u8` (20);
    - `show_translation: bool` (true);
    - `window: Option<WindowRect { x, y, width, height }>`.
  - `CallOptions { record_mic: bool, mic_id: Option<String>, captions: bool, language: Option<String>, translate_to: Option<String> }`.
  - `Jobs::hold(&self)` and `Jobs::release(&self)`: while held, the worker thread waits before taking the next id (a `Condvar` on a `held` flag).
  - `Jobs::requeue_current(&self) -> Result<Option<String>>`: cancels the running job, sets it back to `Queued` and re-sends its id.
  - `Jobs::unload_engine(&self)`: drops the loaded model (`*engine.lock() = Engine::default()`, or a `clear()` method on `Engine` if `Default` is not cheap).
  - `pub struct CallSession`, held in Tauri state as `Mutex<Option<CallSession>>`:
    - `CallSession::start(app: &AppHandle, store: &Arc<Store>, jobs: &Jobs, opts: CallOptions) -> anyhow::Result<Meta>`
    - `CallSession::stop(self) -> anyhow::Result<Meta>`
  - Tauri commands:
    - `call_support() -> Support`
    - `call_microphones() -> Vec<MicInfo>`
    - `start_call(options: CallOptions) -> Meta`
    - `stop_call() -> Meta`
    - `save_call_audio(id: String, to: String)`
  - The entry runs with a new `Status::Recording` (serde `"recording"`). Status emits use the existing `job-status` event.
  - Each second, a `call-tick` event `{ id, elapsed: f64 }` is emitted.
  - Quitting while recording stops the session cleanly, from the existing `RunEvent::Exit` path, before `jobs.shutdown()`. The confirmation before quitting is UI work, in Task 7.
  - The session holds `activity::Activity::begin("Recording a call")` for its lifetime, so App Nap stays off, as for transcriptions.
  - `Store::delete` already removes the entry folder, which now includes `call.wav`. The warning is UI-only (Task 7).
- Produces (TS, in `api.ts`): mirrored types and wrappers `callSupport`, `callMicrophones`, `startCall`, `stopCall`, `saveCallAudio`, `onCallTick`. `Meta.source` and `Status` gain `"recording"`.

- [ ] **Step 1: Write the failing tests**
  - `store.rs`:
    - `meta_without_source_loads_as_file`: old JSON without `source` deserialises to `Source::File`.
    - `settings_without_calls_get_defaults`: `calls.translate_to == Some("fr")`, `shape == Bar`.
    - `draft_roundtrip`.
  - `jobs.rs`:
    - `held_queue_does_not_start_next_job`: test the hold gate in isolation by extracting it as `struct Gate { fn wait(&self); fn hold(&self); fn release(&self) }`, so it is testable without Tauri. `wait()` blocks while held and returns after `release()`, checked with a thread and a 200 ms timeout.
  - `session.rs`:
    - `start_reports_capture_error_without_creating_entry` *(Review Focus 2)*. Inject capture through a `CaptureFactory` trait, `fn start(&self, mic: Option<&str>, tx) -> Result<Box<dyn Any + Send>>`, whose test fake returns `Err`. Assert that `start` returns `Err` and `store.list()` is unchanged.
    - `call_start_requeues_running_job_and_unloads_engine` *(Review Focus 4)*. Use a fake `QueueControl` trait (`requeue_current`, `unload_engine`, `hold`, `release`) that records calls. Assert the order: `requeue_current`, then `unload_engine`, then `hold` on start, and `release` on stop.
- [ ] **Step 2: Run them to verify they fail**
  - Run: `cargo test --lib store:: jobs:: call::session`. Expected: compile errors.
- [ ] **Step 3: Implement** the store changes, `Gate` and the `Jobs` methods, then `CallSession`.
  - Capture thread: reads frames → `Mixer` → `WavWriter`.
  - `stop` joins the thread, finishes the WAV, sets `duration` and `status = Done`. "Done" here means recorded and not transcribed; the UI tells it apart via `source == Call` with no `result.json`. If that check proves awkward, add `Status::Recorded` instead and note it.
  - `Jobs` implements `QueueControl`, and the cpal factory implements `CaptureFactory`.
- [ ] **Step 4: Run the tests.** Expected: PASS.
- [ ] **Step 5: Manual check**
  - `npm run tauri dev`, then call `startCall` from the devtools console, wait 20 s, call `stopCall`.
  - Expected: `<data>/…/<id>/call.wav` plays 20 s with system sound and the mic.
- [ ] **Step 6: Commit** in two commits:
  - `feat(store): add call entries, drafts and call settings`
  - `feat(call): record a call into a new entry and hold the queue meanwhile`

### Task 4: Live captioner (VAD, segmenter, Whisper turbo)

**Files:**
- Create: `src-tauri/src/call/segmenter.rs`, `src-tauri/src/call/live.rs`
- Create: `src-tauri/resources/vad/silero_vad.onnx`, `src-tauri/resources/vad/SOURCE.md`
  - Source: the sherpa-onnx release asset `silero_vad.onnx` (MIT).
  - Add it to `tauri.conf.json` resources.
- Modify: `src-tauri/src/call/session.rs`, `src-tauri/src/engine/asr.rs` (a fast-decoding variant)

**Interfaces:**
- Consumes:
  - `Recognizer::load`, `Request`, `Recognizer::transcribe` (`engine/asr.rs`);
  - `repeat::collapse`;
  - `sherpa_onnx::{VoiceActivityDetector, VadModelConfig, SileroVadModelConfig}`;
  - the call-stream frames from Task 3's session.
- Produces:
  - `Segmenter` (pure). It is created with `Segmenter::new(cfg: SegmenterConfig)`, using these defaults:
    - `partial_every: 1.0 s`
    - `max_utterance: 18.0 s`
    - `min_utterance: 0.4 s`
  - `fn push(&mut self, samples: &[f32], speech: bool) -> Vec<Job>`, where `Job` is either:
    - `Partial { utterance: u64, start: f64, samples: Vec<f32> }`, or
    - `Final { utterance: u64, start: f64, samples: Vec<f32> }`.
  - `start` is in seconds from the beginning of the recording.
  - `Caption { utterance: u64, start: f64, end: f64, text: String, language: String, is_final: bool }`, emitted as the `caption` event.
  - `Request.fast: bool` added to `asr::Request`: greedy decoding (`best_of: 1`), no DTW-dependent word times needed. The existing callers pass `false`.
  - `pub struct Captioner`:
    - `Captioner::spawn(app: AppHandle, model: &Path, vad_model: &Path, language: Option<String>, on_final: Sender<Caption>) -> Result<(Captioner, SyncSender<Vec<f32>>)>`
    - `Captioner::stop(self) -> Vec<Caption>` (all finals, in order).
  - Live language: `language` if set; otherwise detected once on the first final utterance via `language_probs`, then kept, with a re-check every 10 finals.

- [ ] **Step 1: Write the failing segmenter tests** (pure, with synthetic `speech` flags, 0.1 s per push)
  - `emits_partial_every_second_while_speaking`: 2.5 s of speech gives exactly 2 `Partial` jobs, with growing sample counts.
  - `emits_final_on_pause`: 1.5 s speech, then 0.5 s silence, gives one `Final` of about 1.5 s, and the next utterance id differs.
  - `ignores_blips_shorter_than_min`: 0.2 s speech, then silence, gives no jobs.
  - `forces_final_at_max_utterance` *(Review Focus 3)*: 40 s of continuous speech gives `Final`s at 18 s and 36 s, then continues.
  - `start_times_are_relative_to_recording`: 3 s of silence, then speech; the first job's `start` is about 3.0.
- [ ] **Step 2: Run them to verify they fail**
  - Run: `cargo test --lib call::segmenter`. Expected: compile errors.
- [ ] **Step 3: Implement `Segmenter`.** Run the tests. Expected: PASS.
- [ ] **Step 4: Write the failing captioner scheduling test**
  - Put a `trait Recognize { fn recognize(&mut self, samples: &[f32], offset: f64, fast: bool) -> Result<(String, String)> }` (text, language) in `live.rs`, with a fake that sleeps 300 ms.
  - `drops_stale_partials_when_backlogged` *(Review Focus 3)*: feed 5 `Partial`s of one utterance and then its `Final` faster than the fake can process.
  - Expected:
    - the fake is called at most 2 times for partials of that utterance (only the newest pending partial survives);
    - the `Final` is always processed;
    - the finals come out in utterance order.
- [ ] **Step 5: Implement `Captioner`**
  - A worker thread with the VAD and the segmenter feeds a single-slot "latest partial" mailbox plus an unbounded finals queue to a recognition thread. The recognition thread owns the `Recognizer`, which implements `Recognize`.
  - `repeat::collapse` is applied to each final's words before joining the text.
  - Emit `caption` events.
  - Run: `cargo test --lib call::live`. Expected: PASS.
- [ ] **Step 6: Wire into `CallSession`**
  - When `opts.captions` is on, call frames are also sent to the captioner.
  - On stop, the finals are saved as the draft: `Transcript` with one paragraph per final and `speaker: 0`. Word times are spread evenly across `start..end`; the live path has no DTW.
- [ ] **Step 7: Manual check**
  - Play a 2-minute English talk through the speakers with captions on, and watch `caption` events in the devtools console.
  - Expected: partials about every second, finals within 3 s of each pause, and the draft present after stop.
- [ ] **Step 8: Commit** in two commits:
  - `feat(call): cut live speech into utterances at pauses`
  - `feat(call): caption the call live with the turbo model`

### Task 5: Translation (spike gate, Translator, quality check, live wiring)

**Files:**
- Create: `src-tauri/src/engine/translate.rs`
- Create: `src-tauri/tests/fixtures/translation-en.txt` (30 real English sentences from teachings and meetings; ask Jérémy for a transcript to draw them from, or take them from his existing Scribello transcripts)
- Create: `scripts/translation-check.md` (how the check was run, and its results per pair)
- Modify: `src-tauri/Cargo.toml` (`candle-core`, `candle-nn`, `candle-transformers` and `tokenizers`, pinned exact versions; candle's `metal` feature on macOS only if it measurably helps)
- Modify: `src-tauri/src/engine/models.rs`, `src-tauri/src/call/session.rs`

**Interfaces:**
- Produces:
  - `pub struct Translator`:
    - `Translator::load(dir: &Path) -> Result<Self>`, where the directory holds `model.safetensors`, `config.json`, `tokenizer-source.json` and `tokenizer-target.json`;
    - `fn translate(&mut self, text: &str) -> Result<String>` (greedy, max 256 tokens).
  - `ModelId::Translation(&'static str)`, or a separate `TRANSLATIONS: &[TranslationSpec { target: &str, url: &str, size: u64 }]`, whichever fits `models.rs` better. Downloads reuse the existing download and progress code.
  - The `caption-translation` event: `{ utterance: u64, text: String, target: String }`.
  - Command `translation_targets() -> Vec<{ code, name, installed: bool, size }>`, plus download and delete commands shaped like the existing model commands.

- [ ] **Step 1: Spike — the gate before writing production code**
  - Load `Helsinki-NLP/opus-mt-en-fr` with candle's Marian model.
  - Convert the tokenizers with candle's `convert_slow_tokenizer` approach (a Python one-off, run outside the app). Translate the 30 fixture sentences.
  - **Pass if:**
    - the median is under 300 ms per sentence on the M-series dev Mac (CPU is fine);
    - the meaning is right on at least 26 of 30, as judged by the implementer and then by Jérémy for French.
  - **If it fails on speed or build,** stop and report to the controller with numbers. The fallback is CTranslate2 (`ct2rs`), which needs Jérémy's OK because it adds a C++ build to CI on three platforms.
  - Decide where the converted files are hosted (a GitHub release asset under `jerefrer/scribello`, tag `models-translation-v1`, needs Jérémy's OK before publishing) and log it in DECISIONS.md.
- [ ] **Step 2: Write the failing tests**
  - `translate.rs`, `#[ignore]` (it needs the downloaded model): `translates_simple_sentence_to_french`. "Good morning, everyone." contains "Bonjour".
  - `session.rs`: `skips_sentences_not_in_source_language` *(Review Focus 5)*. A `Caption` with `language: "es"` sent to the translation worker (behind a `Translate` trait fake) produces no `caption-translation` event, and the fake is never called.
  - `session.rs`: `translates_finals_in_order`. Three finals give three translation events in the same order.
- [ ] **Step 3: Implement** `Translator`, the model specs, the download commands and the translation worker thread. Finals only; source language `en` only.
- [ ] **Step 4: Run the tests**
  - Run: `cargo test --lib engine::translate call::session`. Expected: PASS.
  - Run: `cargo test --lib translates_simple -- --ignored` with the model present. Expected: PASS.
- [ ] **Step 5: Quality check of the other targets**
  - Run the same 30 sentences for es, de, it, pt, nl, ru (and zh only if a Marian model exists).
  - Record each result in `scripts/translation-check.md`.
  - List only the pairs that reach ≥ 26/30 in `TRANSLATIONS`.
- [ ] **Step 6: Credits and commits**
  - Add a CC-BY 4.0 attribution for each shipped pair next to the sound-model credit.
  - Commit `feat(engine): translate captions with Opus-MT models`, then `feat(call): show a live translation under each caption`.

### Task 6: Captions window

**Files:**
- Create: `captions.html`, `src/captions/main.tsx`, `src/captions/CaptionsApp.tsx`
- Create: `src/captions/captionsState.ts`, `src/captions/captionsState.test.ts`
- Modify: `vite.config.ts` (`build.rollupOptions.input: { main: "index.html", captions: "captions.html" }`)
- Modify: `src-tauri/src/lib.rs` (`open_captions_window` and `close_captions_window`, called by the session)
- Modify: `src-tauri/capabilities/*.json` (allow the `captions` window the events and commands it uses)
- Modify: `src/lib/i18n.tsx`

**Interfaces:**
- Consumes:
  - the `caption`, `caption-translation` and `call-tick` events;
  - `stopCall`;
  - `CallSettings` through the existing settings get/save commands.
- Produces:
  - `captionsReducer(state: CaptionsState, action: CaptionsAction): CaptionsState`, where:
    - `CaptionsState = { lines: Line[] }`;
    - `Line = { utterance: number; text: string; final: boolean; translation?: string }`;
    - actions: `caption`, `translation`, `reset`.
  - Window spec:
    - label `captions`, `captions.html`;
    - no decorations, transparent, always on top, `visible_on_all_workspaces(true)`, skip taskbar, resizable;
    - default 900×140 centred 120 px above the bottom of the main monitor; the panel default is 340×420 at the top right.
  - Over another app's full-screen space on macOS, the window may also need the `fullScreenAuxiliary` collection behaviour. If tao's `visible_on_all_workspaces` does not set it, **stop and ask before adding `unsafe`** (Global Constraints).

- [ ] **Step 1: Write the failing reducer tests**
  - `partial_replaces_partial_of_same_utterance`.
  - `final_fixes_line_and_next_partial_starts_new_line`.
  - `translation_attaches_to_its_utterance_even_if_late`: translation for utterance 1 arrives after the utterance 2 partial; line 1 gets it.
  - `keeps_at_most_200_lines`.
- [ ] **Step 2: Run them to verify they fail**
  - Run: `npm test -- captionsState`. Expected: FAIL.
- [ ] **Step 3: Implement the reducer, then `CaptionsApp`**
  - **Bar shape:** the previous final line (dimmed) with its translation, then the current line.
  - **Panel shape:** all lines, auto-scrolling unless the user scrolled up.
  - Shared visuals:
    - the current partial is drawn at 70 % opacity;
    - the source text uses `textSize` px, the translation 0.75× it;
    - the background is `rgba(0,0,0,0.78)`, defined as theme tokens in the existing token style.
  - Hover controls: target-language toggle (labelled with the upper-cased code), A−/A+ (14–36 px, step 2), bar/panel switch, Stop. The red dot and elapsed time are always visible.
  - Changes save to `CallSettings`. Window moves and resizes are saved, debounced to 500 ms.
- [ ] **Step 4: Run tests and type check**
  - Run: `npm test && npx tsc --noEmit`. Expected: PASS.
- [ ] **Step 5: Manual check on macOS**
  - Start a call with Zoom (or a YouTube video) in native full screen.
  - Expected:
    - the bar shows over the full-screen space;
    - dragging and resizing persist across calls;
    - FR hides the translations;
    - switching to panel works;
    - Stop ends the call.
- [ ] **Step 6: Commit**
  - `feat(call): show live captions in a floating window`

### Task 7: Start sheet, entry, draft and settings UI

**Files:**
- Create: `src/components/RecordCallDialog.tsx`
- Modify:
  - `src/components/Home.tsx` and `src/components/Sidebar.tsx`: a "Record a call" button next to adding a file; a recording row with elapsed time and Stop.
  - `src/components/TranscriptView.tsx`: draft view, "Save the audio as…", delete warning.
  - `src/components/NewTranscriptionDialog.tsx`: accepts a call entry and a hint line.
  - `src/components/SettingsPage.tsx`: the "Calls" section.
  - `src/lib/i18n.tsx`.

**Interfaces:**
- Consumes:
  - `callSupport`, `callMicrophones`, `startCall`, `stopCall`, `saveCallAudio`, `onCallTick`;
  - the `translation_targets` commands;
  - `Meta.source`, `Status "recording"`;
  - the `draft` command, to add to Task 3's commands if it is not there yet: `get_draft(id) -> Transcript | null`.

**Behaviour:**
- **Start sheet:**
  - Captions on/off and the source language: reuse `LanguagePicker`. The default comes from `Settings.languages`; empty means any.
  - "Translate into": a target list with download sizes, or "Off".
  - "Record my microphone: Yes / No". When Yes: a mic picker and the line "Wear headphones: with speakers, your microphone records the call a second time."
  - When a job is running: "A transcription is in progress. It will be put back in the queue so your call gets the full power of the computer."
  - When `callSupport()` is `unsupported`: the button is disabled with its reason as a tooltip and a line under it.
- **On stop:**
  - Open `NewTranscriptionDialog` for the entry, with the language prefilled from the session.
  - Hint: "The full transcription is more accurate than the live captions and finds who is speaking."
- **Draft view:**
  - Read-only, the "Live draft" banner, and the action "Transcribe in full".
  - It never writes `doc.json`, which guards the editor's doc-over-result precedence (`TranscriptView.tsx`, around line 278).
- **Delete on a call entry:**
  - The confirmation adds "The recording itself will be deleted too."
  - "Save the audio as…" uses the dialog plugin's save dialog, then calls `saveCallAudio`.
- **Quitting while recording:**
  - Closing the main window or choosing Quit asks "A call is being recorded. Stop the recording and quit?"
  - Intercept it with the window `close-requested` handler, and with the quit menu item if the app has one.

- [ ] **Step 1: Write the failing tests** (Testing Library, behaviour only)
  - `RecordCallDialog`:
    - `shows_headphones_hint_only_when_mic_on`;
    - `disables_start_when_unsupported_with_reason`;
    - `warns_when_a_job_is_running`.
  - `TranscriptView` with a draft: `draft_is_read_only_and_offers_full_transcription`. No editable content is present, and clicking the action opens the new-transcription dialog.
- [ ] **Step 2: Run them to verify they fail**
  - Run: `npm test`. Expected: FAIL.
- [ ] **Step 3: Implement** the UI pieces and the i18n strings, in English and French.
- [ ] **Step 4: Run the tests and the type check**
  - Run: `npm test && npx tsc --noEmit`. Expected: PASS.
- [ ] **Step 5: Manual end-to-end on macOS**
  - Run a full call of at least 10 minutes with a Zoom test meeting or a YouTube talk, with captions and FR on.
  - Then stop → transcribe in full.
  - Expected:
    - the draft is replaced by the full transcript;
    - the audio plays in the editor;
    - delete warns;
    - "Save the audio as…" writes a playable WAV.
- [ ] **Step 6: Commit**
  - `feat(call): start, stop and review call recordings from the app`

### Task 8: Windows

**Files:**
- Create: `docs/windows-call-test.md`
- Modify: whatever `cfg(windows)` adjustments the build needs (expected: none beyond Task 1; cpal's loopback is the same call)

**Steps:**
- [ ] **Step 1: Ask the tester for a baseline** of current behaviour on a real PC.
  - Jérémy forwards the request: install today's `Scribello-Windows-setup.exe` and transcribe a 5-minute file.
  - Record the outcome in `docs/windows-call-test.md` under "Baseline".
  - **If file transcription itself fails, stop here and report.** That is a separate fix before any call testing.
- [ ] **Step 2: Write `docs/windows-call-test.md`.** Each step has an expected result.
  1. Install.
  2. "Record a call" is enabled.
  3. Join a Zoom test meeting; start with captions on, French on, and the mic on with headphones.
  4. Captions appear within 3 s over a maximised Zoom, and over a full-screen Zoom.
  5. Switch the captions to panel shape, move the window, and restart the call; the position is kept.
  6. Unplug the headphones mid-call; the app shows an error or keeps recording, and does not crash.
  7. Stop, then transcribe in full; the transcript plays.
  8. Kill Scribello in Task Manager mid-call; the WAV in the entry folder plays up to about the kill time.
  9. Delete the entry; the warning mentions the audio.
- [ ] **Step 3: CI check**
  - Push the branch and run the `build` workflow with `workflow_dispatch`.
  - Expected: the Windows job compiles with cpal and candle, and the tests pass.
- [ ] **Step 4: The tester runs the list on a draft release build**
  - Fix what fails.
  - Re-run only the failed steps, plus step 7.
- [ ] **Step 5: Commit**
  - `docs(call): add the Windows call test list`, plus any `fix(call): …` commits.

### Task 9: Documentation and release notes

**Files:** `README.md`, `docs/index.html` (one features line, light-only tokens unchanged), `DECISIONS.md`, `.claude/phases/PHASE-05-active.md`.

- [ ] **Step 1: README**
  - A "Record a call" section: what it does, the headphones advice, the macOS 14.6+ requirement, Windows support, and the live-translation targets list.
- [ ] **Step 2: DECISIONS.md entries**, each in the file's format:
  - cpal loopback and the 14.6 floor;
  - weak-linked CoreAudio;
  - candle vs CTranslate2 for Marian;
  - English-only translation sources (user decision);
  - read-only draft;
  - captions hearing the call stream only.
- [ ] **Step 3: Phase file**
  - Tick "Developer ID signing + notarization": releases v0.2.0–v0.2.4 are notarized.
  - Add a task line for call recording under the active phase.
- [ ] **Step 4: Verify**
  - Run: `npm test && (cd src-tauri && cargo test --lib)`. Expected: all pass.
- [ ] **Step 5: Commit**
  - `docs: describe call recording and live captions`
