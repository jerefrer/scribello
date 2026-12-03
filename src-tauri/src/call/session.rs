//! A call being recorded: capture → mixer → `call.wav` in a new entry,
//! with the transcription queue held meanwhile.
//!
//! The mixing and the WAV writes run on the session's own thread, never in
//! an audio callback: the writer syncs the file to disk every 2 s.
//!
//! With captions on, the call stream (never the microphone) also goes to the
//! live captioner, and its final sentences become the entry's draft at stop.

use std::any::Any;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{
    channel, sync_channel, Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError, TrySendError,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use super::capture::{self, Frame, Stream};
use super::live::{Caption, Captioner};
use super::mixer::Mixer;
use super::wav::WavWriter;
use crate::engine::assemble::Paragraph;
use crate::engine::audio::SAMPLE_RATE;
use crate::engine::models::{self, ModelId};
use crate::engine::pipeline::Transcript;
use crate::engine::translate::Translator;
use crate::engine::types::Word;
use crate::jobs::{JobOptions, Jobs};
use crate::store::{CallSettings, Meta, Settings, Source, Status, Store};

/// Frames waiting for the session thread: about 10 s of audio at typical
/// buffer sizes, room for the queue to settle at start.
const FRAME_QUEUE: usize = 1024;
/// How often the session thread wakes without audio, to keep ticking.
const POLL: Duration = Duration::from_millis(200);
const WAV_HEADER_LEN: u64 = 44;
/// Call audio kept for the captioner until it starts: the queue settles
/// within seconds; past two minutes the call goes on without captions.
const MAX_CAPTION_BACKLOG: usize = 120 * SAMPLE_RATE as usize;
/// How long stopping a call waits for the translations still queued.
const TRANSLATION_DRAIN: Duration = Duration::from_secs(10);
/// How long stopping a call waits for the captioner's last sentences; past
/// it, the draft keeps those already recognised. Quitting runs the stop on
/// the main thread, which must not wait for good.
const CAPTIONS_DRAIN: Duration = Duration::from_secs(15);

/// What the "record a call" sheet sends.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallOptions {
    pub record_mic: bool,
    /// The cpal id of the microphone; `None` uses the default one.
    pub mic_id: Option<String>,
    pub captions: bool,
    /// Language spoken in the call; `None` detects it.
    pub language: Option<String>,
    pub translate_to: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Tick<'a> {
    id: &'a str,
    elapsed: f64,
}

/// Starts the audio streams. The returned handle stops them when dropped,
/// which also drops their senders and so ends the session thread.
pub trait CaptureFactory {
    fn start(&self, mic: Option<&str>, tx: SyncSender<Frame>) -> Result<Box<dyn Any + Send>>;
}

/// The transcription queue, as a call needs it.
pub trait QueueControl: Send + Sync {
    fn requeue_current(&self) -> Result<Option<String>>;
    fn unload_engine(&self);
    fn hold(&self);
    fn release(&self);
}

/// Where the session reports to the interface.
pub trait Notify: Send + Sync {
    fn status(&self, meta: &Meta);
    fn tick(&self, id: &str, elapsed: f64);
    fn translation(&self, translation: &CaptionTranslation);
    /// Shows the live captions window, placed as `calls` last left it.
    fn open_captions(&self, calls: &CallSettings);
    fn close_captions(&self);
}

/// A translated final, sent to the interface as the `caption-translation` event.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionTranslation {
    pub utterance: u64,
    pub text: String,
    pub target: String,
}

/// English text to the target language.
pub trait Translate: Send {
    fn translate(&mut self, text: &str) -> Result<String>;
}

impl Translate for Translator {
    fn translate(&mut self, text: &str) -> Result<String> {
        Translator::translate(self, text)
    }
}

/// Loads a translator; runs on the translation thread, since loading takes a while.
pub type LoadTranslator = Box<dyn FnOnce() -> Result<Box<dyn Translate>> + Send>;

pub trait TranslationFactory {
    fn loader(&self, target: &str) -> LoadTranslator;
}

/// The installed Opus-MT model for the target.
struct OpusTranslations {
    models: PathBuf,
}

impl TranslationFactory for OpusTranslations {
    fn loader(&self, target: &str) -> LoadTranslator {
        let (models, target) = (self.models.clone(), target.to_string());
        Box::new(move || {
            if !models::translation_installed(&models, &target) {
                bail!("the {target} translation model is not downloaded");
            }
            Ok(Box::new(Translator::load(&models::translation_dir(&models, &target))?) as Box<dyn Translate>)
        })
    }
}

/// Live captions of the call stream, once started.
pub trait Captions: Send {
    /// Waits, for a bounded time, for the audio already sent to be
    /// captioned; returns the finals recognised.
    fn stop(self: Box<Self>) -> Vec<Caption>;
}

/// Running captions, and the sender their audio goes to.
pub type StartedCaptions = (Box<dyn Captions>, SyncSender<Vec<f32>>);

/// Starts the live captions. Finals also go to `on_final` as they come.
pub trait CaptionsFactory {
    fn start(
        &self,
        language: Option<String>,
        on_final: Sender<Caption>,
    ) -> Result<StartedCaptions>;
}

struct CpalCapture;

impl CaptureFactory for CpalCapture {
    fn start(&self, mic: Option<&str>, tx: SyncSender<Frame>) -> Result<Box<dyn Any + Send>> {
        Ok(Box::new(capture::start_capture(mic, tx)?))
    }
}

impl QueueControl for Jobs {
    fn requeue_current(&self) -> Result<Option<String>> {
        Jobs::requeue_current(self)
    }
    fn unload_engine(&self) {
        Jobs::unload_engine(self)
    }
    fn hold(&self) {
        Jobs::hold(self)
    }
    fn release(&self) {
        Jobs::release(self)
    }
}

impl Captions for Captioner {
    fn stop(self: Box<Self>) -> Vec<Caption> {
        Captioner::stop(*self, CAPTIONS_DRAIN)
    }
}

/// Captions with the turbo model, already used by the "fast" quality.
struct TurboCaptions {
    app: AppHandle,
    models: PathBuf,
    vad: PathBuf,
}

impl CaptionsFactory for TurboCaptions {
    fn start(
        &self,
        language: Option<String>,
        on_final: Sender<Caption>,
    ) -> Result<StartedCaptions> {
        if !models::is_installed(&self.models, ModelId::WhisperLargeV3Turbo) {
            bail!("the fast speech model is not downloaded");
        }
        let model = models::path(&self.models, ModelId::WhisperLargeV3Turbo);
        let (captioner, audio) = Captioner::spawn(self.app.clone(), &model, &self.vad, language, on_final)?;
        Ok((Box::new(captioner), audio))
    }
}

impl Notify for AppHandle {
    fn status(&self, meta: &Meta) {
        self.emit("job-status", meta).ok();
    }
    fn tick(&self, id: &str, elapsed: f64) {
        self.emit("call-tick", Tick { id, elapsed }).ok();
    }
    fn translation(&self, translation: &CaptionTranslation) {
        self.emit("caption-translation", translation).ok();
    }
    fn open_captions(&self, calls: &CallSettings) {
        // The call goes on without the window; its captions are still saved.
        if let Err(e) = crate::open_captions_window(self, calls) {
            log::warn!("could not open the captions window: {e}");
        }
    }
    fn close_captions(&self) {
        crate::close_captions_window(self);
    }
}

pub struct CallSession {
    meta: Meta,
    store: Arc<Store>,
    queue: Arc<dyn QueueControl>,
    notify: Arc<dyn Notify>,
    /// `None` once stopped.
    capture: Option<Box<dyn Any + Send>>,
    thread: Option<JoinHandle<Result<f64>>>,
    /// `None` when captions are off, or once stopped.
    captions: Option<Box<dyn Captions>>,
    /// `None` when translation is off, could not start, or once stopped.
    translation: Option<TranslationWorker>,
    /// Whether the captions window was opened and is still to be closed.
    captions_window: bool,
}

impl CallSession {
    /// Starts recording into a new entry. Returns the session and the entry
    /// as it is while recording.
    pub fn start(app: &AppHandle, store: &Arc<Store>, jobs: &Jobs, mut opts: CallOptions) -> Result<(Self, Meta)> {
        if opts.record_mic && opts.mic_id.is_none() {
            opts.mic_id = capture::microphones()?.into_iter().find(|m| m.is_default).map(|m| m.id);
            if opts.mic_id.is_none() {
                log::warn!("no default microphone: recording the call sound only");
            }
        }
        let captions = TurboCaptions {
            app: app.clone(),
            models: store.models_dir(),
            vad: app.path().resource_dir()?.join("resources/vad/silero_vad.onnx"),
        };
        let translations = OpusTranslations { models: store.models_dir() };
        Self::start_with(
            Arc::new(app.clone()),
            store.clone(),
            Arc::new(jobs.clone()),
            &CpalCapture,
            &captions,
            &translations,
            opts,
        )
    }

    pub(crate) fn start_with(
        notify: Arc<dyn Notify>,
        store: Arc<Store>,
        queue: Arc<dyn QueueControl>,
        factory: &dyn CaptureFactory,
        captions: &dyn CaptionsFactory,
        translations: &dyn TranslationFactory,
        opts: CallOptions,
    ) -> Result<(Self, Meta)> {
        let mic = if opts.record_mic { opts.mic_id.clone() } else { None };
        let (tx, rx) = sync_channel::<Frame>(FRAME_QUEUE);
        // First, so a refused permission or a missing device changes nothing:
        // no entry, and the queue goes on.
        let capture = factory.start(mic.as_deref(), tx)?;

        // The recording thread reads frames before the queue is touched:
        // cancelling a job can take seconds, and frames left unread meanwhile
        // would be dropped per stream, putting call and mic out of step.
        let id = uuid::Uuid::new_v4().to_string();
        let dir = store.entry_dir(&id);
        let meta = new_meta(id.clone(), dir.join("call.wav"), &opts, &store.settings());
        // The captioner starts once the queue has settled; meanwhile the
        // recording thread keeps the call audio for it.
        let (attach, feed) = if opts.captions {
            let (tx, rx) = sync_channel(1);
            (Some(tx), CaptionFeed::new(Some(rx)))
        } else {
            (None, CaptionFeed::new(None))
        };
        let started = (|| -> Result<JoinHandle<Result<f64>>> {
            std::fs::create_dir_all(&dir).context("cannot create the recording's folder")?;
            let wav = WavWriter::create(&meta.audio_path)?;
            store.save_meta(&meta)?;
            let (mixer, notify) = (Mixer::new(mic.is_some()), notify.clone());
            std::thread::Builder::new()
                .name("call-recording".into())
                .spawn(move || record(rx, mixer, wav, feed, &id, notify.as_ref()))
                .context("cannot start the recording thread")
        })();
        let thread = match started {
            Ok(thread) => thread,
            Err(e) => {
                drop(capture);
                std::fs::remove_dir_all(&dir).ok();
                return Err(e);
            }
        };

        // Held before the cancel, or the worker would start the next queued
        // job as soon as the running one returns.
        queue.hold();
        if let Err(e) = queue.requeue_current() {
            log::warn!("could not put the running transcription back in the queue: {e:#}");
        }
        queue.unload_engine();

        // After the unload: the turbo model must not load next to the accurate one.
        let (mut live, mut translation) = (None, None);
        if let Some(attach) = attach {
            let (on_final, finals_rx) = channel();
            match captions.start(opts.language.clone(), on_final) {
                Ok((captioner, audio)) => {
                    // Fails only if the recording thread is gone; stop reports that.
                    attach.send(audio).ok();
                    live = Some(captioner);
                    // Opus-MT translates from English only: with another
                    // language chosen, there is nothing to translate.
                    let english = opts.language.as_deref().is_none_or(|l| l == "en");
                    if let Some(target) = opts.translate_to.clone().filter(|_| english) {
                        match TranslationWorker::spawn(finals_rx, translations, target, notify.clone()) {
                            Ok(worker) => translation = Some(worker),
                            Err(e) => log::warn!("call {}: no live translation: {e:#}", meta.id),
                        }
                    }
                }
                // The recording is what matters: it goes on without captions.
                Err(e) => log::warn!("call {}: recording without live captions: {e:#}", meta.id),
            }
        }

        log::info!("call {}: recording, microphone {}", meta.id, if mic.is_some() { "on" } else { "off" });
        // Last, so no failure can leave it open: from here the session owns it.
        // Only with captions running: without them the window would stay empty.
        let captions_window = live.is_some();
        if captions_window {
            notify.open_captions(&store.settings().calls);
        }
        notify.status(&meta);
        let session = Self {
            meta: meta.clone(),
            store,
            queue,
            notify,
            capture: Some(capture),
            thread: Some(thread),
            captions: live,
            translation,
            captions_window,
        };
        Ok((session, meta))
    }

    /// The entry being recorded.
    pub fn id(&self) -> &str {
        &self.meta.id
    }

    /// Stops the streams, finishes `call.wav` and lets the queue go on.
    pub fn stop(mut self) -> Result<Meta> {
        self.finish()
    }

    fn finish(&mut self) -> Result<Meta> {
        let Some(capture) = self.capture.take() else { return Ok(self.meta.clone()) };
        // First: Stop should take the window away at once, not after the drain.
        if std::mem::take(&mut self.captions_window) {
            self.notify.close_captions();
        }
        drop(capture);
        let outcome = match self.thread.take() {
            Some(thread) => thread.join().map_err(|_| anyhow!("the recording thread panicked")).and_then(|r| r),
            None => Err(anyhow!("the recording thread is missing")),
        };
        // Before the queue goes on, so the turbo model is freed first.
        if let Some(captions) = self.captions.take() {
            let finals = captions.stop();
            if !finals.is_empty() {
                if let Err(e) = self.store.save_draft(&self.meta.id, &draft(&finals)) {
                    log::warn!("call {}: could not save the live captions: {e:#}", self.meta.id);
                }
            }
        }
        // The captioner is gone, so every final is queued: the worker only
        // has the rest of the queue to translate.
        if let Some(worker) = self.translation.take() {
            worker.finish(TRANSLATION_DRAIN);
        }
        self.queue.release();
        let mut meta = self.meta.clone();
        match outcome {
            Ok(duration) => {
                log::info!("call {}: recorded {duration:.0} s", meta.id);
                // Recorded, not transcribed: there is no result.json yet.
                meta.status = Status::Done;
                meta.duration = Some(duration);
            }
            Err(e) => {
                log::error!("call {}: recording failed: {e:#}", meta.id);
                meta.status = Status::Failed;
                meta.error = Some(format!("{e:#}"));
                meta.duration = recorded_seconds(&meta.audio_path);
            }
        }
        self.store.save_meta(&meta)?;
        self.notify.status(&meta);
        self.meta = meta.clone();
        Ok(meta)
    }
}

/// A session dropped without `stop` (an error path) still ends the
/// recording and frees the queue.
impl Drop for CallSession {
    fn drop(&mut self) {
        if let Err(e) = self.finish() {
            log::error!("call {}: could not finish the recording: {e:#}", self.meta.id);
        }
    }
}

/// Translates the finals of the call as they come, off the recording and
/// captioning threads. Source language: English only.
struct TranslationWorker {
    thread: JoinHandle<()>,
    done: Receiver<()>,
    /// Set when stopping gives up waiting: the worker leaves after the
    /// sentence it is on.
    abandon: Arc<AtomicBool>,
}

impl TranslationWorker {
    /// The model loads on the worker's thread, so this returns at once. If it
    /// cannot load, the call goes on untranslated and the reason is logged.
    fn spawn(
        finals: Receiver<Caption>,
        factory: &dyn TranslationFactory,
        target: String,
        notify: Arc<dyn Notify>,
    ) -> Result<Self> {
        let (done_tx, done) = channel();
        let abandon = Arc::new(AtomicBool::new(false));
        let flag = abandon.clone();
        let load = factory.loader(&target);
        let thread = std::thread::Builder::new()
            .name("call-translation".into())
            .spawn(move || {
                match load() {
                    Ok(mut translator) => translate_finals(finals, translator.as_mut(), &target, notify.as_ref(), &flag),
                    Err(e) => log::warn!("recording without live translation: {e:#}"),
                }
                done_tx.send(()).ok();
            })
            .context("cannot start the translation thread")?;
        Ok(Self { thread, done, abandon })
    }

    /// Waits up to `limit` for the queued finals to be translated.
    fn finish(self, limit: Duration) {
        match self.done.recv_timeout(limit) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                if self.thread.join().is_err() {
                    log::error!("live translation: the thread panicked");
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                log::warn!("live translation is not done after {limit:?}: stopping without the rest");
                self.abandon.store(true, Ordering::Relaxed);
            }
        }
    }
}

/// Translates each English final with text, in order, until every sender is
/// gone or `abandon` is set. A failed sentence is logged and skipped.
fn translate_finals(
    finals: Receiver<Caption>,
    translator: &mut dyn Translate,
    target: &str,
    notify: &dyn Notify,
    abandon: &AtomicBool,
) {
    while !abandon.load(Ordering::Relaxed) {
        let caption = match finals.recv_timeout(POLL) {
            Ok(c) => c,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        let text = caption.text.trim();
        if !caption.is_final || caption.language != "en" || text.is_empty() {
            continue;
        }
        match translator.translate(text) {
            Ok(translated) if translated.trim().is_empty() => {}
            Ok(translated) => {
                notify.translation(&CaptionTranslation { utterance: caption.utterance, text: translated, target: target.into() })
            }
            Err(e) => log::warn!("live translation: utterance {} not translated: {e:#}", caption.utterance),
        }
    }
}

/// Runs on the session thread until every sender is gone.
fn record(
    rx: Receiver<Frame>,
    mut mixer: Mixer,
    mut wav: WavWriter,
    mut captions: CaptionFeed,
    id: &str,
    notify: &dyn Notify,
) -> Result<f64> {
    // Keeps App Nap off for the whole call, as for a transcription.
    let _activity = crate::activity::Activity::begin("Recording a call");
    let started = Instant::now();
    let mut next_tick = 1.0;
    let mut failed: Option<anyhow::Error> = None;
    loop {
        match rx.recv_timeout(POLL) {
            Ok(frame) => {
                if let Frame::Error(e) = &frame {
                    // The recording keeps what it has and goes on.
                    log::warn!("call {id}: {e}");
                }
                if let Frame::Audio { source: Stream::Call, samples } = &frame {
                    captions.push(samples);
                }
                mixer.push(&frame);
                let ready = mixer.take_ready();
                if failed.is_none() && !ready.is_empty() {
                    if let Err(e) = wav.write(&ready) {
                        log::error!("call {id}: writing the recording failed: {e:#}");
                        failed = Some(e);
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => captions.poll(),
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let elapsed = started.elapsed().as_secs_f64();
        if elapsed >= next_tick {
            notify.tick(id, elapsed);
            next_tick = elapsed.floor() + 1.0;
        }
    }
    // Hands over what waited, in case the captioner started after the last frame.
    captions.poll();
    drop(captions);
    if let Some(e) = failed {
        return Err(e);
    }
    wav.write(&mixer.drain())?;
    wav.finish()
}

/// Hands the call stream to the live captioner, from the recording thread.
/// Audio that comes before the captioner starts waits here, so caption
/// times stay relative to the start of the recording.
struct CaptionFeed {
    /// Where the captioner's audio sender arrives; `None` once it did, or
    /// when there will be no captions.
    attach: Option<Receiver<SyncSender<Vec<f32>>>>,
    tx: Option<SyncSender<Vec<f32>>>,
    backlog: Vec<f32>,
    /// Whether audio was already dropped (logged once).
    dropped: bool,
}

impl CaptionFeed {
    fn new(attach: Option<Receiver<SyncSender<Vec<f32>>>>) -> Self {
        Self { attach, tx: None, backlog: Vec::new(), dropped: false }
    }

    fn push(&mut self, samples: &[f32]) {
        self.poll();
        if self.tx.is_some() {
            self.send(samples.to_vec());
        } else if self.attach.is_some() {
            if self.backlog.len() + samples.len() > MAX_CAPTION_BACKLOG {
                log::warn!("live captions did not start in time: the call goes on without them");
                self.attach = None;
                self.backlog = Vec::new();
            } else {
                self.backlog.extend_from_slice(samples);
            }
        }
    }

    /// Takes the captioner's sender if it has arrived, and sends it the backlog.
    fn poll(&mut self) {
        let Some(attach) = &self.attach else { return };
        match attach.try_recv() {
            Ok(tx) => {
                self.attach = None;
                self.tx = Some(tx);
                let backlog = std::mem::take(&mut self.backlog);
                if !backlog.is_empty() {
                    self.send(backlog);
                }
            }
            Err(TryRecvError::Empty) => {}
            // The captioner could not start.
            Err(TryRecvError::Disconnected) => {
                self.attach = None;
                self.backlog = Vec::new();
            }
        }
    }

    /// Never blocks: the recording must not wait for the captions.
    fn send(&mut self, block: Vec<f32>) {
        let Some(tx) = &self.tx else { return };
        match tx.try_send(block) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                if !self.dropped {
                    log::warn!("live captions fall behind: some call audio was not captioned");
                    self.dropped = true;
                }
            }
            Err(TrySendError::Disconnected(_)) => self.tx = None,
        }
    }
}

/// The live captions as a read-only draft: one paragraph per final, all
/// from one speaker. The live path has no word times, so each final's words
/// are spread evenly over it.
fn draft(finals: &[Caption]) -> Transcript {
    let paragraphs = finals
        .iter()
        .map(|c| Paragraph { speaker: 0, start: c.start, words: spread_words(c), skipped_until: None })
        .collect();
    Transcript {
        language: main_language(finals),
        duration: finals.last().map_or(0.0, |c| c.end),
        speakers: 1,
        paragraphs,
    }
}

fn spread_words(c: &Caption) -> Vec<Word> {
    let texts: Vec<&str> = c.text.split_whitespace().collect();
    let step = (c.end - c.start) / texts.len().max(1) as f64;
    texts
        .into_iter()
        .enumerate()
        .map(|(i, text)| Word {
            text: text.to_string(),
            start: c.start + i as f64 * step,
            end: c.start + (i + 1) as f64 * step,
            prob: 1.0,
            heard: None,
        })
        .collect()
}

/// The language of most finals; the earliest one wins a tie.
fn main_language(finals: &[Caption]) -> String {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for c in finals {
        *counts.entry(c.language.as_str()).or_default() += 1;
    }
    let mut best: Option<(&str, usize)> = None;
    for c in finals {
        let n = counts.get(c.language.as_str()).copied().unwrap_or(0);
        if best.is_none_or(|(_, m)| n > m) {
            best = Some((c.language.as_str(), n));
        }
    }
    best.map(|(l, _)| l.to_string()).unwrap_or_default()
}

fn new_meta(id: String, audio_path: PathBuf, opts: &CallOptions, settings: &Settings) -> Meta {
    Meta {
        id,
        title: "Call".into(),
        audio_path,
        created_at: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0),
        status: Status::Recording,
        error: None,
        // What a full transcription of the recording starts from.
        options: JobOptions {
            languages: opts.language.iter().cloned().collect(),
            speakers: settings.speakers,
            quality: settings.quality,
            use_glossary: true,
        },
        duration: None,
        language: None,
        speaker_names: Vec::new(),
        source: Source::Call,
    }
}

/// Seconds of audio a crash-safe WAV holds, from its size on disk.
fn recorded_seconds(path: &std::path::Path) -> Option<f64> {
    let len = std::fs::metadata(path).ok()?.len();
    Some(len.saturating_sub(WAV_HEADER_LEN) as f64 / 2.0 / f64::from(SAMPLE_RATE))
}

/// Calls left "recording" when the app died: their audio is on disk up to
/// the last flush, so they become ordinary recorded entries.
pub fn recover_interrupted(store: &Store) {
    let Ok(list) = store.list() else { return };
    for mut meta in list.into_iter().filter(|m| m.status == Status::Recording) {
        meta.status = Status::Done;
        meta.duration = recorded_seconds(&meta.audio_path);
        log::warn!("call {}: recording was interrupted, kept {:?} s", meta.id, meta.duration);
        store.save_meta(&meta).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Mutex;

    use crate::call::capture::Stream;
    use crate::engine::audio::SAMPLE_RATE;

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_store() -> Arc<Store> {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("scribello-session-test-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Arc::new(Store::new(dir))
    }

    fn options() -> CallOptions {
        CallOptions { record_mic: false, mic_id: None, captions: false, language: Some("en".into()), translate_to: None }
    }

    struct Silent;
    impl Notify for Silent {
        fn status(&self, _meta: &Meta) {}
        fn tick(&self, _id: &str, _elapsed: f64) {}
        fn translation(&self, _translation: &CaptionTranslation) {}
        fn open_captions(&self, _calls: &CallSettings) {}
        fn close_captions(&self) {}
    }

    /// Records the calls the session makes on the queue, in order.
    #[derive(Default)]
    struct FakeQueue(Mutex<Vec<&'static str>>);
    impl QueueControl for FakeQueue {
        fn requeue_current(&self) -> Result<Option<String>> {
            self.0.lock().unwrap().push("requeue_current");
            Ok(Some("running-job".into()))
        }
        fn unload_engine(&self) {
            self.0.lock().unwrap().push("unload_engine");
        }
        fn hold(&self) {
            self.0.lock().unwrap().push("hold");
        }
        fn release(&self) {
            self.0.lock().unwrap().push("release");
        }
    }

    struct FailingCapture;
    impl CaptureFactory for FailingCapture {
        fn start(&self, _mic: Option<&str>, _tx: SyncSender<Frame>) -> Result<Box<dyn Any + Send>> {
            Err(anyhow!("audio recording permission denied"))
        }
    }

    /// Sends one second of call audio, then keeps the sender: dropping the
    /// returned handle ends the stream, as dropping a real capture does.
    struct OneSecondCapture;
    impl CaptureFactory for OneSecondCapture {
        fn start(&self, _mic: Option<&str>, tx: SyncSender<Frame>) -> Result<Box<dyn Any + Send>> {
            tx.send(Frame::Audio { source: Stream::Call, samples: vec![0.1; SAMPLE_RATE as usize] })?;
            Ok(Box::new(tx))
        }
    }

    /// A requeue that takes as long as cancelling a job mid-load can.
    #[derive(Default)]
    struct SlowQueue;
    impl QueueControl for SlowQueue {
        fn requeue_current(&self) -> Result<Option<String>> {
            std::thread::sleep(std::time::Duration::from_millis(400));
            Ok(None)
        }
        fn unload_engine(&self) {}
        fn hold(&self) {}
        fn release(&self) {}
    }

    const FLOOD_FRAMES: usize = 2 * FRAME_QUEUE;
    const FLOOD_LEN: usize = 160;

    /// Delivers frames from its own thread the way the audio callbacks do:
    /// `try_send`, a frame that finds the queue full is lost.
    struct FloodCapture;
    impl CaptureFactory for FloodCapture {
        fn start(&self, _mic: Option<&str>, tx: SyncSender<Frame>) -> Result<Box<dyn Any + Send>> {
            let sender = std::thread::spawn(move || {
                for _ in 0..FLOOD_FRAMES {
                    let frame = Frame::Audio { source: Stream::Call, samples: vec![0.1; FLOOD_LEN] };
                    tx.try_send(frame).ok();
                    std::thread::sleep(std::time::Duration::from_micros(100));
                }
            });
            Ok(Box::new(sender))
        }
    }

    #[test]
    fn should_keep_every_sample_while_the_queue_settles_at_start() {
        // Arrange
        let store = temp_store();

        // Act: the flood outlasts the slow requeue and the frame queue
        let (session, _) =
            CallSession::start_with(Arc::new(Silent), store, Arc::new(SlowQueue), &FloodCapture, &NoCaptions, &NoTranslation, options()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1_000));
        let meta = session.stop().unwrap();

        // Assert
        let samples = crate::engine::audio::load_mono_16k(&meta.audio_path, |_| {}, || false).unwrap();
        assert_eq!(samples.len(), FLOOD_FRAMES * FLOOD_LEN);
    }

    #[test]
    fn should_expose_the_id_of_the_entry_being_recorded() {
        // Arrange + Act
        let (session, meta) = CallSession::start_with(
            Arc::new(Silent),
            temp_store(),
            Arc::new(FakeQueue::default()),
            &OneSecondCapture,
            &NoCaptions, &NoTranslation,
            options(),
        )
        .unwrap();

        // Assert
        assert_eq!(session.id(), meta.id);
    }

    #[test]
    fn start_reports_capture_error_without_creating_entry() {
        // Arrange
        let store = temp_store();
        let queue = Arc::new(FakeQueue::default());
        let before = store.list().unwrap().len();

        // Act
        let result = CallSession::start_with(Arc::new(Silent), store.clone(), queue.clone(), &FailingCapture, &NoCaptions, &NoTranslation, options());

        // Assert
        let message = result.err().map(|e| e.to_string()).unwrap_or_default();
        assert!(message.contains("permission denied"), "got {message:?}");
        assert_eq!(store.list().unwrap().len(), before);
        assert!(queue.0.lock().unwrap().is_empty(), "the queue was touched: {:?}", queue.0.lock().unwrap());
    }

    #[test]
    fn call_start_requeues_running_job_and_unloads_engine() {
        // Arrange
        let store = temp_store();
        let queue = Arc::new(FakeQueue::default());

        // Act
        let (session, _) =
            CallSession::start_with(Arc::new(Silent), store, queue.clone(), &OneSecondCapture, &NoCaptions, &NoTranslation, options()).unwrap();
        let on_start = queue.0.lock().unwrap().clone();
        session.stop().unwrap();

        // Assert: held first, so the worker cannot pick the next job while
        // the running one is being cancelled; released only at stop.
        assert_eq!(on_start, vec!["hold", "requeue_current", "unload_engine"]);
        assert_eq!(*queue.0.lock().unwrap(), vec!["hold", "requeue_current", "unload_engine", "release"]);
    }

    #[test]
    fn should_record_into_a_call_entry_and_mark_it_done_at_stop() {
        // Arrange
        let store = temp_store();

        // Act
        let (session, started) = CallSession::start_with(
            Arc::new(Silent),
            store.clone(),
            Arc::new(FakeQueue::default()),
            &OneSecondCapture,
            &NoCaptions, &NoTranslation,
            options(),
        )
        .unwrap();
        let stopped = session.stop().unwrap();

        // Assert
        assert_eq!((started.status, started.source), (Status::Recording, Source::Call));
        assert_eq!(stopped.audio_path, store.entry_dir(&stopped.id).join("call.wav"));
        assert_eq!((stopped.status, stopped.duration), (Status::Done, Some(1.0)));
        assert_eq!(stopped.options.languages, vec!["en"]);
        assert_eq!(store.meta(&stopped.id).unwrap().status, Status::Done);
        let samples = crate::engine::audio::load_mono_16k(&stopped.audio_path, |_| {}, || false).unwrap();
        assert_eq!(samples.len(), SAMPLE_RATE as usize);
    }

    #[test]
    fn should_release_the_queue_when_a_session_is_dropped_without_stop() {
        // Arrange
        let queue = Arc::new(FakeQueue::default());
        let (session, _) =
            CallSession::start_with(Arc::new(Silent), temp_store(), queue.clone(), &OneSecondCapture, &NoCaptions, &NoTranslation, options()).unwrap();

        // Act
        drop(session);

        // Assert
        assert_eq!(queue.0.lock().unwrap().last(), Some(&"release"));
    }

    /// Captions are off in `options()`: never asked to start.
    struct NoCaptions;
    impl CaptionsFactory for NoCaptions {
        fn start(&self, _: Option<String>, _: Sender<Caption>) -> Result<StartedCaptions> {
            Err(anyhow!("captions are off"))
        }
    }

    /// Keeps the audio it is sent and stops with the given finals.
    struct FakeCaptions {
        heard: Arc<Mutex<Vec<f32>>>,
        finals: Vec<Caption>,
        fail: bool,
    }
    struct FakeCaptioner {
        rx: Receiver<Vec<f32>>,
        heard: Arc<Mutex<Vec<f32>>>,
        finals: Vec<Caption>,
    }
    impl CaptionsFactory for FakeCaptions {
        fn start(&self, _: Option<String>, on_final: Sender<Caption>) -> Result<StartedCaptions> {
            if self.fail {
                return Err(anyhow!("the fast model is not downloaded"));
            }
            for c in &self.finals {
                on_final.send(c.clone()).ok();
            }
            let (tx, rx) = sync_channel(FRAME_QUEUE);
            Ok((Box::new(FakeCaptioner { rx, heard: self.heard.clone(), finals: self.finals.clone() }), tx))
        }
    }
    impl Captions for FakeCaptioner {
        fn stop(self: Box<Self>) -> Vec<Caption> {
            self.heard.lock().unwrap().extend(self.rx.try_iter().flatten());
            self.finals
        }
    }

    fn captions_on() -> CallOptions {
        CallOptions { record_mic: true, mic_id: Some("mic".into()), captions: true, ..options() }
    }

    fn final_caption(utterance: u64, start: f64, end: f64, text: &str) -> Caption {
        Caption { utterance, start, end, text: text.into(), language: "en".into(), is_final: true }
    }

    /// One second of call audio at 0.1 and one of microphone at 0.2.
    struct CallAndMicCapture;
    impl CaptureFactory for CallAndMicCapture {
        fn start(&self, _mic: Option<&str>, tx: SyncSender<Frame>) -> Result<Box<dyn Any + Send>> {
            tx.send(Frame::Audio { source: Stream::Call, samples: vec![0.1; SAMPLE_RATE as usize] })?;
            tx.send(Frame::Audio { source: Stream::Mic, samples: vec![0.2; SAMPLE_RATE as usize] })?;
            Ok(Box::new(tx))
        }
    }

    #[test]
    fn should_send_only_the_call_stream_to_the_captions() {
        // Arrange
        let heard = Arc::new(Mutex::new(Vec::new()));
        let captions = FakeCaptions { heard: heard.clone(), finals: Vec::new(), fail: false };

        // Act
        let (session, _) = CallSession::start_with(
            Arc::new(Silent),
            temp_store(),
            Arc::new(FakeQueue::default()),
            &CallAndMicCapture,
            &captions, &NoTranslation,
            captions_on(),
        )
        .unwrap();
        session.stop().unwrap();

        // Assert
        let heard = heard.lock().unwrap();
        assert_eq!(heard.len(), SAMPLE_RATE as usize);
        assert!(heard.iter().all(|s| *s == 0.1), "microphone audio reached the captions");
    }

    #[test]
    fn should_save_the_finals_as_the_draft_at_stop() {
        // Arrange
        let store = temp_store();
        let finals = vec![final_caption(0, 1.0, 3.0, "Hello there everyone."), final_caption(2, 5.0, 6.0, "Welcome.")];
        let captions = FakeCaptions { heard: Default::default(), finals, fail: false };

        // Act
        let (session, _) = CallSession::start_with(
            Arc::new(Silent),
            store.clone(),
            Arc::new(FakeQueue::default()),
            &OneSecondCapture,
            &captions, &NoTranslation,
            captions_on(),
        )
        .unwrap();
        let meta = session.stop().unwrap();

        // Assert
        let draft = store.draft(&meta.id).unwrap().expect("a draft");
        assert_eq!((draft.language.as_str(), draft.speakers, draft.paragraphs.len()), ("en", 1, 2));
        let first = &draft.paragraphs[0];
        assert_eq!((first.speaker, first.start), (0, 1.0));
        let words: Vec<(&str, f64, f64)> = first.words.iter().map(|w| (w.text.as_str(), w.start, w.end)).collect();
        let third = 2.0 / 3.0;
        assert_eq!(words.len(), 3);
        assert_eq!(words[0].0, "Hello");
        assert!((words[1].1 - (1.0 + third)).abs() < 1e-9 && (words[2].2 - 3.0).abs() < 1e-9, "{words:?}");
        assert_eq!(draft.paragraphs[1].words[0].text, "Welcome.");
    }

    #[test]
    fn should_record_without_captions_when_they_cannot_start() {
        // Arrange
        let store = temp_store();
        let captions = FakeCaptions { heard: Default::default(), finals: Vec::new(), fail: true };

        // Act
        let (session, _) = CallSession::start_with(
            Arc::new(Silent),
            store.clone(),
            Arc::new(FakeQueue::default()),
            &OneSecondCapture,
            &captions, &NoTranslation,
            captions_on(),
        )
        .unwrap();
        let meta = session.stop().unwrap();

        // Assert
        assert_eq!((meta.status, meta.duration), (Status::Done, Some(1.0)));
        assert!(store.draft(&meta.id).unwrap().is_none());
    }

    /// Translation is off in `options()`: never asked to load.
    struct NoTranslation;
    impl TranslationFactory for NoTranslation {
        fn loader(&self, _target: &str) -> LoadTranslator {
            Box::new(|| Err(anyhow!("translation is off")))
        }
    }

    /// Prefixes the target and keeps what it was asked.
    struct FakeTranslator(Arc<Mutex<Vec<String>>>);
    impl Translate for FakeTranslator {
        fn translate(&mut self, text: &str) -> Result<String> {
            self.0.lock().unwrap().push(text.to_string());
            Ok(format!("fr:{text}"))
        }
    }

    /// Keeps the translation events it is sent.
    #[derive(Default)]
    struct Recording(Mutex<Vec<CaptionTranslation>>);
    impl Notify for Recording {
        fn status(&self, _meta: &Meta) {}
        fn tick(&self, _id: &str, _elapsed: f64) {}
        fn translation(&self, translation: &CaptionTranslation) {
            self.0.lock().unwrap().push(translation.clone());
        }
        fn open_captions(&self, _calls: &CallSettings) {}
        fn close_captions(&self) {}
    }

    /// Keeps what the session asked of the captions window, in order.
    #[derive(Default)]
    struct WindowCalls(Mutex<Vec<&'static str>>);
    impl Notify for WindowCalls {
        fn status(&self, _meta: &Meta) {}
        fn tick(&self, _id: &str, _elapsed: f64) {}
        fn translation(&self, _translation: &CaptionTranslation) {}
        fn open_captions(&self, _calls: &CallSettings) {
            self.0.lock().unwrap().push("open");
        }
        fn close_captions(&self) {
            self.0.lock().unwrap().push("close");
        }
    }

    #[test]
    fn should_open_the_captions_window_at_start_and_close_it_at_stop() {
        // Arrange
        let notify = Arc::new(WindowCalls::default());
        let captions = FakeCaptions { heard: Default::default(), finals: Vec::new(), fail: false };

        // Act
        let (session, _) = CallSession::start_with(
            notify.clone(),
            temp_store(),
            Arc::new(FakeQueue::default()),
            &OneSecondCapture,
            &captions,
            &NoTranslation,
            captions_on(),
        )
        .unwrap();
        let on_start = notify.0.lock().unwrap().clone();
        session.stop().unwrap();

        // Assert
        assert_eq!(on_start, vec!["open"]);
        assert_eq!(*notify.0.lock().unwrap(), vec!["open", "close"]);
    }

    #[test]
    fn should_close_the_captions_window_when_a_session_is_dropped_without_stop() {
        // Arrange
        let notify = Arc::new(WindowCalls::default());
        let captions = FakeCaptions { heard: Default::default(), finals: Vec::new(), fail: false };
        let (session, _) = CallSession::start_with(
            notify.clone(),
            temp_store(),
            Arc::new(FakeQueue::default()),
            &OneSecondCapture,
            &captions,
            &NoTranslation,
            captions_on(),
        )
        .unwrap();

        // Act
        drop(session);

        // Assert
        assert_eq!(*notify.0.lock().unwrap(), vec!["open", "close"]);
    }

    #[test]
    fn should_not_open_the_captions_window_without_captions() {
        // Arrange
        let notify = Arc::new(WindowCalls::default());
        let failing = FakeCaptions { heard: Default::default(), finals: Vec::new(), fail: true };

        // Act: captions off, then captions on but unable to start
        for (captions, opts) in [(&NoCaptions as &dyn CaptionsFactory, options()), (&failing, captions_on())] {
            let (session, _) = CallSession::start_with(
                notify.clone(),
                temp_store(),
                Arc::new(FakeQueue::default()),
                &OneSecondCapture,
                captions,
                &NoTranslation,
                opts,
            )
            .unwrap();
            session.stop().unwrap();
        }

        // Assert
        assert!(notify.0.lock().unwrap().is_empty(), "{:?}", notify.0.lock().unwrap());
    }

    fn send_all(captions: Vec<Caption>) -> Receiver<Caption> {
        let (tx, rx) = channel();
        for c in captions {
            tx.send(c).unwrap();
        }
        rx
    }

    #[test]
    fn skips_sentences_not_in_source_language() {
        // Arrange
        let asked = Arc::new(Mutex::new(Vec::new()));
        let notify = Recording::default();
        let mut spanish = final_caption(0, 0.0, 2.0, "Buenos dias a todos.");
        spanish.language = "es".into();
        let rx = send_all(vec![spanish]);

        // Act
        translate_finals(rx, &mut FakeTranslator(asked.clone()), "fr", &notify, &AtomicBool::new(false));

        // Assert
        assert!(notify.0.lock().unwrap().is_empty());
        assert!(asked.lock().unwrap().is_empty(), "the translator was called for Spanish");
    }

    #[test]
    fn translates_finals_in_order() {
        // Arrange
        let notify = Recording::default();
        let rx = send_all(vec![
            final_caption(3, 0.0, 1.0, "First."),
            final_caption(5, 1.0, 2.0, "Second."),
            final_caption(8, 2.0, 3.0, "Third."),
        ]);

        // Act
        translate_finals(rx, &mut FakeTranslator(Default::default()), "fr", &notify, &AtomicBool::new(false));

        // Assert
        let got: Vec<(u64, String, String)> =
            notify.0.lock().unwrap().iter().map(|t| (t.utterance, t.text.clone(), t.target.clone())).collect();
        let fr = |n: u64, text: &str| (n, format!("fr:{text}"), "fr".to_string());
        assert_eq!(got, vec![fr(3, "First."), fr(5, "Second."), fr(8, "Third.")]);
    }

    #[test]
    fn skips_empty_finals_and_survives_a_failing_translation() {
        // Arrange
        struct FailsOnce(bool);
        impl Translate for FailsOnce {
            fn translate(&mut self, text: &str) -> Result<String> {
                if !std::mem::replace(&mut self.0, true) {
                    return Err(anyhow!("model error"));
                }
                Ok(text.to_uppercase())
            }
        }
        let notify = Recording::default();
        let rx = send_all(vec![
            final_caption(0, 0.0, 1.0, "Lost."),
            final_caption(1, 1.0, 2.0, "   "),
            final_caption(2, 2.0, 3.0, "Kept."),
        ]);

        // Act
        translate_finals(rx, &mut FailsOnce(false), "fr", &notify, &AtomicBool::new(false));

        // Assert
        let got: Vec<(u64, String)> = notify.0.lock().unwrap().iter().map(|t| (t.utterance, t.text.clone())).collect();
        assert_eq!(got, vec![(2, "KEPT.".to_string())]);
    }

    /// Hands out a translator that records what it was asked.
    struct FakeTranslation(Arc<Mutex<Vec<String>>>);
    impl TranslationFactory for FakeTranslation {
        fn loader(&self, target: &str) -> LoadTranslator {
            assert_eq!(target, "fr");
            let asked = self.0.clone();
            Box::new(move || Ok(Box::new(FakeTranslator(asked)) as Box<dyn Translate>))
        }
    }

    #[test]
    fn translates_the_finals_of_a_call_before_stop_returns() {
        // Arrange
        let asked = Arc::new(Mutex::new(Vec::new()));
        let notify = Arc::new(Recording::default());
        let finals = vec![final_caption(0, 1.0, 3.0, "Hello there."), final_caption(2, 5.0, 6.0, "Welcome.")];
        let captions = FakeCaptions { heard: Default::default(), finals, fail: false };
        let opts = CallOptions { translate_to: Some("fr".into()), ..captions_on() };

        // Act
        let (session, _) = CallSession::start_with(
            notify.clone(),
            temp_store(),
            Arc::new(FakeQueue::default()),
            &OneSecondCapture,
            &captions,
            &FakeTranslation(asked.clone()),
            opts,
        )
        .unwrap();
        session.stop().unwrap();

        // Assert
        let texts: Vec<String> = notify.0.lock().unwrap().iter().map(|t| t.text.clone()).collect();
        assert_eq!(texts, vec!["fr:Hello there.", "fr:Welcome."]);
    }

    #[test]
    fn should_record_without_translation_when_the_model_cannot_load() {
        // Arrange
        let captions = FakeCaptions { heard: Default::default(), finals: vec![final_caption(0, 0.0, 1.0, "Hi.")], fail: false };
        let opts = CallOptions { translate_to: Some("fr".into()), ..captions_on() };

        // Act
        let (session, _) = CallSession::start_with(
            Arc::new(Silent),
            temp_store(),
            Arc::new(FakeQueue::default()),
            &OneSecondCapture,
            &captions,
            &NoTranslation,
            opts,
        )
        .unwrap();
        let meta = session.stop().unwrap();

        // Assert
        assert_eq!(meta.status, Status::Done);
    }

    #[test]
    fn should_not_load_a_translator_when_the_call_language_is_not_english() {
        // Arrange
        struct Asked(Arc<AtomicBool>);
        impl TranslationFactory for Asked {
            fn loader(&self, _target: &str) -> LoadTranslator {
                self.0.store(true, Ordering::SeqCst);
                Box::new(|| Err(anyhow!("not expected")))
            }
        }
        let asked = Arc::new(AtomicBool::new(false));
        let captions = FakeCaptions { heard: Default::default(), finals: Vec::new(), fail: false };
        let opts = CallOptions { translate_to: Some("fr".into()), language: Some("fr".into()), ..captions_on() };

        // Act
        let (session, _) = CallSession::start_with(
            Arc::new(Silent),
            temp_store(),
            Arc::new(FakeQueue::default()),
            &OneSecondCapture,
            &captions,
            &Asked(asked.clone()),
            opts,
        )
        .unwrap();
        session.stop().unwrap();

        // Assert
        assert!(!asked.load(Ordering::SeqCst), "a translator was requested for a French call");
    }

    #[test]
    fn should_not_emit_an_empty_translation() {
        // Arrange
        struct Blank;
        impl Translate for Blank {
            fn translate(&mut self, _text: &str) -> Result<String> {
                Ok("  ".into())
            }
        }
        let notify = Recording::default();
        let rx = send_all(vec![final_caption(0, 0.0, 1.0, "Hello.")]);

        // Act
        translate_finals(rx, &mut Blank, "fr", &notify, &AtomicBool::new(false));

        // Assert
        assert!(notify.0.lock().unwrap().is_empty());
    }

    #[test]
    fn should_finish_entries_left_recording_by_a_crash() {
        // Arrange: a call whose app died after 2 s were flushed
        let store = temp_store();
        let id = "crashed";
        let audio_path = store.entry_dir(id).join("call.wav");
        std::fs::create_dir_all(store.entry_dir(id)).unwrap();
        std::fs::write(&audio_path, vec![0u8; 44 + 2 * 2 * SAMPLE_RATE as usize]).unwrap();
        let mut meta = new_meta(id.into(), audio_path, &options(), &Settings::default());
        meta.status = Status::Recording;
        store.save_meta(&meta).unwrap();

        // Act
        recover_interrupted(&store);

        // Assert
        let meta = store.meta(id).unwrap();
        assert_eq!((meta.status, meta.duration), (Status::Done, Some(2.0)));
    }
}
