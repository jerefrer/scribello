//! Live captions of the call stream.
//!
//! Two threads: the segmenting thread runs the voice activity detector and
//! the [`Segmenter`] over the incoming audio; the recognition thread owns
//! the Whisper turbo model. Between them, a [`Mailbox`] holds the finals in
//! order and only the newest partial: when recognition falls behind, partial
//! updates are skipped, finals only come later. The recording never waits.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use serde::Serialize;
use sherpa_onnx::{SileroVadModelConfig, VadModelConfig, VoiceActivityDetector};
use tauri::{AppHandle, Emitter};

use super::segmenter::{Job, Segmenter, SegmenterConfig};
use crate::engine::asr::{Recognizer, Request};
use crate::engine::audio::SAMPLE_RATE;
use crate::engine::models::Quality;
use crate::engine::repeat;

/// Samples Silero VAD looks at in one go, at 16 kHz.
const WINDOW: usize = 512;
/// Audio blocks waiting for the segmenting thread. It runs far faster than
/// real time, so this only absorbs scheduling hiccups.
const AUDIO_QUEUE: usize = 512;
/// Language detection reads at most this much audio (Whisper's window).
const DETECT_SECONDS: usize = 30;
/// With no language chosen, the detected one is checked again this often.
const RECHECK_EVERY: u32 = 10;

/// One line of captions, sent to the interface as the `caption` event.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Caption {
    pub utterance: u64,
    /// Seconds from the start of the recording.
    pub start: f64,
    pub end: f64,
    pub text: String,
    pub language: String,
    /// A partial may still change; a final is the utterance's last word.
    pub is_final: bool,
}

/// Speech to text for one utterance. Returns (text, language).
///
/// `fast` is set for partials, which are redone a second later anyway.
pub trait Recognize {
    fn recognize(&mut self, samples: &[f32], offset: f64, fast: bool) -> Result<(String, String)>;
}

/// Whether a window of [`WINDOW`] samples holds speech.
pub trait DetectSpeech: Send {
    fn accept(&mut self, window: &[f32]) -> bool;
}

/// The jobs between the two threads.
#[derive(Default)]
struct Mailbox {
    state: Mutex<Pending>,
    ready: Condvar,
}

#[derive(Default)]
struct Pending {
    /// Only the newest partial is worth recognising.
    partial: Option<Job>,
    finals: VecDeque<Job>,
    /// No more jobs will come.
    closed: bool,
    /// Nobody will take jobs any more: new ones are thrown away.
    abandoned: bool,
}

impl Mailbox {
    fn lock(&self) -> MutexGuard<'_, Pending> {
        // Both sides only move jobs in and out: the state stays valid even if
        // a thread panicked while holding the lock.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn push(&self, job: Job) {
        let mut p = self.lock();
        if p.abandoned {
            return;
        }
        match job {
            Job::Partial { .. } => p.partial = Some(job),
            Job::Final { utterance, .. } => {
                // A pending partial of this utterance is superseded by its final.
                if matches!(p.partial, Some(Job::Partial { utterance: u, .. }) if u <= utterance) {
                    p.partial = None;
                }
                p.finals.push_back(job);
            }
        }
        self.ready.notify_one();
    }

    fn close(&self) {
        self.lock().closed = true;
        self.ready.notify_one();
    }

    fn abandon(&self) {
        let mut p = self.lock();
        p.abandoned = true;
        p.partial = None;
        p.finals.clear();
    }

    /// The next job, finals first; `None` once closed and empty.
    fn next(&self) -> Option<Job> {
        let mut p = self.lock();
        loop {
            if let Some(job) = p.finals.pop_front() {
                return Some(job);
            }
            if let Some(job) = p.partial.take() {
                return Some(job);
            }
            if p.closed {
                return None;
            }
            p = self.ready.wait(p).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// Runs on the recognition thread until the mailbox is closed and empty.
/// Adds the finals to `finals`, in order, as each one is recognised.
fn recognize_jobs(
    mailbox: &Mailbox,
    recognizer: &mut dyn Recognize,
    emit: &dyn Fn(&Caption),
    on_final: &Sender<Caption>,
    finals: &Mutex<Vec<Caption>>,
) {
    while let Some(job) = mailbox.next() {
        let (utterance, start, samples, is_final) = match &job {
            Job::Partial { utterance, start, samples } => (*utterance, *start, samples, false),
            Job::Final { utterance, start, samples } => (*utterance, *start, samples, true),
        };
        let (text, language) = match recognizer.recognize(samples, start, !is_final) {
            Ok(out) => out,
            Err(e) => {
                log::warn!("live captions: utterance {utterance} not recognised: {e:#}");
                continue;
            }
        };
        let end = start + samples.len() as f64 / f64::from(SAMPLE_RATE);
        let caption = Caption { utterance, start, end, text, language, is_final };
        // Emitted even when empty, so the interface can clear the partial line.
        emit(&caption);
        if is_final && !caption.text.is_empty() {
            // Nobody listening (no translation) is fine.
            on_final.send(caption.clone()).ok();
            finals.lock().unwrap_or_else(PoisonError::into_inner).push(caption);
        }
    }
}

/// Runs on the segmenting thread until every audio sender is gone.
fn segment(audio: std::sync::mpsc::Receiver<Vec<f32>>, mut detector: Box<dyn DetectSpeech>, mailbox: &Mailbox) {
    // Closed even if this thread panics, or recognition would wait forever.
    let _close = CloseOnDrop(mailbox);
    let mut segmenter = Segmenter::new(SegmenterConfig::default());
    let mut pending: Vec<f32> = Vec::new();
    for block in audio {
        pending.extend_from_slice(&block);
        let whole = pending.len() / WINDOW * WINDOW;
        for window in pending[..whole].as_chunks::<WINDOW>().0 {
            let speech = detector.accept(window);
            for job in segmenter.push(window, speech) {
                mailbox.push(job);
            }
        }
        pending.drain(..whole);
    }
    for job in segmenter.finish() {
        mailbox.push(job);
    }
}

struct CloseOnDrop<'a>(&'a Mailbox);

impl Drop for CloseOnDrop<'_> {
    fn drop(&mut self) {
        self.0.close();
    }
}

/// Silero VAD through sherpa-onnx.
pub struct Silero(VoiceActivityDetector);

impl Silero {
    pub fn load(model: &Path) -> Result<Self> {
        let config = VadModelConfig {
            silero_vad: SileroVadModelConfig {
                model: Some(model.to_string_lossy().into_owned()),
                threshold: 0.5,
                // A pause this long ends the utterance.
                min_silence_duration: 0.4,
                min_speech_duration: 0.25,
                window_size: WINDOW as i32,
                // The segmenter cuts long utterances itself, at 18 s.
                max_speech_duration: 60.0,
            },
            sample_rate: SAMPLE_RATE as i32,
            num_threads: 1,
            ..Default::default()
        };
        VoiceActivityDetector::create(&config, 30.0)
            .map(Self)
            .ok_or_else(|| anyhow!("could not load the voice activity model"))
    }
}

impl DetectSpeech for Silero {
    fn accept(&mut self, window: &[f32]) -> bool {
        self.0.accept_waveform(window);
        // Only the speech/pause state is used: drop the segments it collects.
        while !self.0.is_empty() {
            self.0.pop();
        }
        self.0.detected()
    }
}

/// Which language to decode in, when the user did not choose one.
struct LanguagePolicy {
    chosen: bool,
    current: Option<String>,
    finals: u32,
}

impl LanguagePolicy {
    fn new(language: Option<String>) -> Self {
        Self { chosen: language.is_some(), current: language, finals: 0 }
    }

    /// Called once per final: whether to detect its language first.
    fn wants_detection(&mut self) -> bool {
        let wants = !self.chosen && (self.current.is_none() || self.finals.is_multiple_of(RECHECK_EVERY));
        self.finals += 1;
        wants
    }

    fn detected(&mut self, language: String) {
        self.current = Some(language);
    }

    fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }
}

/// The turbo model, decoding each utterance with no prompt (previous text
/// as a prompt invites Whisper's repetition loops).
struct LiveWhisper {
    recognizer: Recognizer,
    language: LanguagePolicy,
}

impl LiveWhisper {
    fn load(model: &Path, language: Option<String>) -> Result<Self> {
        let recognizer = Recognizer::load(model, Quality::Fast.dtw())?;
        Ok(Self { recognizer, language: LanguagePolicy::new(language) })
    }
}

impl Recognize for LiveWhisper {
    fn recognize(&mut self, samples: &[f32], offset: f64, fast: bool) -> Result<(String, String)> {
        // Only finals are decoded slowly; they settle the language.
        if !fast && self.language.wants_detection() {
            let window = &samples[..samples.len().min(DETECT_SECONDS * SAMPLE_RATE as usize)];
            let probs = self.recognizer.language_probs(window)?;
            if let Some((language, _)) = probs.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
                self.language.detected(language);
            }
        }
        // Before the first final, Whisper guesses the language of each partial.
        let language = self.language.current().unwrap_or("auto").to_string();
        let request = Request { samples, offset, language: &language, prompt: "", retry: false, fast };
        let out = self.recognizer.transcribe(&request, |_| {}, Arc::new(AtomicBool::new(false)))?;
        let words = repeat::collapse(out.words);
        let text = words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
        Ok((text, out.language))
    }
}

/// Captions the call stream live. Dropping the audio sender ends it.
pub struct Captioner {
    segmenting: JoinHandle<()>,
    recognition: JoinHandle<()>,
    mailbox: Arc<Mailbox>,
    /// The finals recognised so far, in order.
    finals: Arc<Mutex<Vec<Caption>>>,
    /// Disconnected once the recognition thread is done.
    done: Receiver<()>,
}

impl Captioner {
    /// Starts captioning. The model loads on the recognition thread, so this
    /// returns at once; audio sent meanwhile is segmented and waits.
    pub fn spawn(
        app: AppHandle,
        model: &Path,
        vad_model: &Path,
        language: Option<String>,
        on_final: Sender<Caption>,
    ) -> Result<(Captioner, SyncSender<Vec<f32>>)> {
        let detector = Silero::load(vad_model)?;
        let model = model.to_path_buf();
        let load = move || LiveWhisper::load(&model, language).map(|w| Box::new(w) as Box<dyn Recognize>);
        let emit = move |c: &Caption| {
            app.emit("caption", c).ok();
        };
        Self::spawn_with(Box::new(detector), load, Box::new(emit), on_final)
    }

    fn spawn_with(
        detector: Box<dyn DetectSpeech>,
        load: impl FnOnce() -> Result<Box<dyn Recognize>> + Send + 'static,
        emit: Box<dyn Fn(&Caption) + Send>,
        on_final: Sender<Caption>,
    ) -> Result<(Captioner, SyncSender<Vec<f32>>)> {
        let mailbox = Arc::new(Mailbox::default());
        let finals: Arc<Mutex<Vec<Caption>>> = Arc::default();
        let (done_tx, done) = channel::<()>();
        let recognition = {
            let (mailbox, finals) = (mailbox.clone(), finals.clone());
            std::thread::Builder::new()
                .name("call-captions-asr".into())
                .spawn(move || {
                    // Dropped when the thread ends, even by a panic.
                    let _done = done_tx;
                    match load() {
                        Ok(mut recognizer) => recognize_jobs(&mailbox, recognizer.as_mut(), emit.as_ref(), &on_final, &finals),
                        Err(e) => {
                            log::error!("live captions are off: {e:#}");
                            mailbox.abandon();
                        }
                    }
                })
                .context("cannot start the captions thread")?
        };
        let (tx, rx) = sync_channel::<Vec<f32>>(AUDIO_QUEUE);
        let segmenting = {
            let mailbox = mailbox.clone();
            std::thread::Builder::new().name("call-captions-vad".into()).spawn(move || segment(rx, detector, &mailbox))
        };
        let segmenting = match segmenting {
            Ok(thread) => thread,
            Err(e) => {
                // The recognition thread waits for jobs that will never come.
                mailbox.close();
                return Err(e).context("cannot start the captions thread");
            }
        };
        Ok((Captioner { segmenting, recognition, mailbox, finals, done }, tx))
    }

    /// Waits for the audio already sent to be captioned, once every audio
    /// sender is dropped, but at most `limit`: past it, the utterances not
    /// yet recognised are dropped (the recognition thread ends after the one
    /// it is on). Returns the finals recognised, in order.
    pub fn stop(self, limit: Duration) -> Vec<Caption> {
        let deadline = Instant::now() + limit;
        // Quick: the detector runs far faster than real time.
        if self.segmenting.join().is_err() {
            log::error!("live captions: the segmenting thread panicked");
        }
        match self.done.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                if self.recognition.join().is_err() {
                    log::error!("live captions: the recognition thread panicked");
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                log::warn!("live captions are not done after {limit:?}: keeping the sentences already recognised");
                self.mailbox.abandon();
            }
        }
        std::mem::take(&mut *self.finals.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use crate::engine::audio::SAMPLE_RATE;

    /// One recognition the fake was asked for: (offset, fast).
    type Calls = Arc<Mutex<Vec<(f64, bool)>>>;

    /// As slow as a real model on a busy machine.
    struct SlowFake(Calls);
    impl Recognize for SlowFake {
        fn recognize(&mut self, samples: &[f32], offset: f64, fast: bool) -> Result<(String, String)> {
            self.0.lock().unwrap().push((offset, fast));
            std::thread::sleep(Duration::from_millis(300));
            Ok((format!("at {offset} ({} samples)", samples.len()), "en".into()))
        }
    }

    fn partial(utterance: u64, len: usize) -> Job {
        Job::Partial { utterance, start: utterance as f64 * 10.0, samples: vec![0.0; len] }
    }

    fn final_(utterance: u64) -> Job {
        Job::Final { utterance, start: utterance as f64 * 10.0, samples: vec![0.0; 5_000] }
    }

    #[test]
    fn drops_stale_partials_when_backlogged() {
        // Arrange
        let calls: Calls = Default::default();
        let mailbox = Arc::new(Mailbox::default());
        let (on_final, finals_rx) = channel();
        let worker = {
            let (mailbox, mut fake) = (mailbox.clone(), SlowFake(calls.clone()));
            std::thread::spawn(move || {
                let finals = Mutex::new(Vec::new());
                recognize_jobs(&mailbox, &mut fake, &|_: &Caption| {}, &on_final, &finals);
                finals.into_inner().unwrap()
            })
        };

        // Act: three utterances, each with 5 partials then its final, far
        // faster than the fake recognises
        for u in 0..3 {
            for i in 1..=5 {
                mailbox.push(partial(u, i * 1_000));
            }
            mailbox.push(final_(u));
        }
        mailbox.close();
        let finals = worker.join().unwrap();

        // Assert
        let calls = calls.lock().unwrap().clone();
        for u in 0..3 {
            let offset = u as f64 * 10.0;
            let partials = calls.iter().filter(|(o, fast)| *o == offset && *fast).count();
            let finals = calls.iter().filter(|(o, fast)| *o == offset && !*fast).count();
            assert!(partials <= 2, "utterance {u}: {partials} partials recognised");
            assert_eq!(finals, 1, "utterance {u}: final recognised {finals} times");
        }
        let order: Vec<u64> = finals.iter().map(|c| c.utterance).collect();
        assert_eq!(order, vec![0, 1, 2]);
        assert!(finals.iter().all(|c| c.is_final));
        let sent: Vec<u64> = finals_rx.try_iter().map(|c| c.utterance).collect();
        assert_eq!(sent, vec![0, 1, 2]);
    }

    #[test]
    fn should_time_each_caption_from_its_start_and_length() {
        // Arrange
        let mailbox = Mailbox::default();
        let (on_final, _rx) = channel();
        let emitted = Mutex::new(Vec::new());
        mailbox.push(Job::Final { utterance: 4, start: 3.0, samples: vec![0.0; SAMPLE_RATE as usize * 2] });
        mailbox.close();

        // Act
        let finals = Mutex::new(Vec::new());
        recognize_jobs(&mailbox, &mut SlowFake(Default::default()), &|c: &Caption| emitted.lock().unwrap().push(c.clone()), &on_final, &finals);

        // Assert
        let finals = finals.into_inner().unwrap();
        let c = &finals[0];
        assert_eq!((c.utterance, c.start, c.end, c.language.as_str()), (4, 3.0, 5.0, "en"));
        assert_eq!(emitted.lock().unwrap().len(), 1);
    }

    #[test]
    fn should_keep_no_final_whose_text_is_empty() {
        // Arrange
        struct Mute;
        impl Recognize for Mute {
            fn recognize(&mut self, _: &[f32], _: f64, _: bool) -> Result<(String, String)> {
                Ok((String::new(), "en".into()))
            }
        }
        let mailbox = Mailbox::default();
        let (on_final, rx) = channel();
        mailbox.push(final_(0));
        mailbox.close();

        // Act
        let finals = Mutex::new(Vec::new());
        recognize_jobs(&mailbox, &mut Mute, &|_: &Caption| {}, &on_final, &finals);

        // Assert
        assert!(finals.into_inner().unwrap().is_empty());
        assert!(rx.try_recv().is_err());
    }

    /// Hears speech wherever the sound is not silent.
    struct Loudness;
    impl DetectSpeech for Loudness {
        fn accept(&mut self, window: &[f32]) -> bool {
            window.iter().any(|s| s.abs() > 0.01)
        }
    }

    struct QuickFake;
    impl Recognize for QuickFake {
        fn recognize(&mut self, _: &[f32], offset: f64, _: bool) -> Result<(String, String)> {
            Ok((format!("said at {offset:.1}"), "en".into()))
        }
    }

    #[test]
    fn should_caption_speech_still_going_when_the_audio_ends() {
        // Arrange
        let (on_final, _rx) = channel();
        let (captioner, audio) =
            Captioner::spawn_with(Box::new(Loudness), || Ok(Box::new(QuickFake) as Box<dyn Recognize>), Box::new(|_: &Caption| {}), on_final)
                .unwrap();

        // Act: 1 s of silence, then 1.5 s of sound, cut off by the end of the call
        audio.send(vec![0.0; SAMPLE_RATE as usize]).unwrap();
        audio.send(vec![0.5; SAMPLE_RATE as usize * 3 / 2]).unwrap();
        drop(audio);
        let finals = captioner.stop(Duration::from_secs(10));

        // Assert
        assert_eq!(finals.len(), 1, "{finals:?}");
        assert!((finals[0].start - 1.0).abs() <= 0.35, "start {}", finals[0].start);
        assert!((finals[0].end - 2.5).abs() <= 0.05, "end {}", finals[0].end);
    }

    #[test]
    fn should_return_no_captions_when_the_model_cannot_load() {
        // Arrange
        let (on_final, _rx) = channel();
        let (captioner, audio) = Captioner::spawn_with(
            Box::new(Loudness),
            || Err(anyhow::anyhow!("model missing")),
            Box::new(|_: &Caption| {}),
            on_final,
        )
        .unwrap();

        // Act
        audio.send(vec![0.5; SAMPLE_RATE as usize * 2]).unwrap();
        drop(audio);

        // Assert
        assert!(captioner.stop(Duration::from_secs(10)).is_empty());
    }

    /// Quick on the first final, then as slow as a stuck model.
    struct StuckAfterFirst(bool);
    impl Recognize for StuckAfterFirst {
        fn recognize(&mut self, _: &[f32], offset: f64, fast: bool) -> Result<(String, String)> {
            if !fast && std::mem::replace(&mut self.0, true) {
                std::thread::sleep(Duration::from_secs(3));
            }
            Ok((format!("said at {offset:.1}"), "en".into()))
        }
    }

    #[test]
    fn should_stop_waiting_after_the_limit_and_keep_the_finals_already_recognised() {
        // Arrange: three utterances of 1 s, each followed by 1 s of silence
        let (on_final, _rx) = channel();
        let (captioner, audio) = Captioner::spawn_with(
            Box::new(Loudness),
            || Ok(Box::new(StuckAfterFirst(false)) as Box<dyn Recognize>),
            Box::new(|_: &Caption| {}),
            on_final,
        )
        .unwrap();
        for _ in 0..3 {
            audio.send(vec![0.5; SAMPLE_RATE as usize]).unwrap();
            audio.send(vec![0.0; SAMPLE_RATE as usize]).unwrap();
        }
        drop(audio);
        // Lets the first final through before the stuck ones
        std::thread::sleep(Duration::from_millis(300));

        // Act
        let asked = Instant::now();
        let finals = captioner.stop(Duration::from_millis(500));

        // Assert
        assert!(asked.elapsed() < Duration::from_secs(2), "stop waited {:?}", asked.elapsed());
        let texts: Vec<&str> = finals.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts.len(), 1, "{texts:?}");
        assert!(texts[0].starts_with("said at"), "{texts:?}");
    }

    #[test]
    fn should_detect_the_language_on_the_first_final_then_every_ten() {
        // Arrange
        let mut policy = LanguagePolicy::new(None);

        // Act
        let mut checks = Vec::new();
        for i in 0..25 {
            if policy.wants_detection() {
                checks.push(i);
                policy.detected("en".into());
            }
        }

        // Assert
        assert_eq!(checks, vec![0, 10, 20]);
    }

    #[test]
    fn should_never_detect_a_language_the_user_chose() {
        // Arrange
        let mut policy = LanguagePolicy::new(Some("fr".into()));

        // Act
        let checks = (0..25).filter(|_| policy.wants_detection()).count();

        // Assert
        assert_eq!((checks, policy.current()), (0, Some("fr")));
    }

    #[test]
    fn silero_hears_no_speech_in_silence() {
        // Arrange
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/vad/silero_vad.onnx");
        let mut vad = Silero::load(&path).unwrap();

        // Act
        let heard = vec![0.0f32; SAMPLE_RATE as usize].chunks(WINDOW).any(|w| vad.accept(w));

        // Assert
        assert!(!heard);
    }

    /// Needs the turbo model: `SCRIBELLO_TURBO_MODEL=/path/to/ggml-large-v3-turbo.bin`.
    #[test]
    #[ignore]
    fn should_decode_silence_with_the_turbo_model() {
        // Arrange
        let model = std::env::var("SCRIBELLO_TURBO_MODEL").unwrap();
        let mut whisper = LiveWhisper::load(std::path::Path::new(&model), Some("en".into())).unwrap();

        // Act
        let (text, language) = whisper.recognize(&vec![0.0; SAMPLE_RATE as usize * 2], 0.0, false).unwrap();

        // Assert
        assert_eq!(language, "en");
        assert!(text.len() < 200, "{text}");
    }
}
