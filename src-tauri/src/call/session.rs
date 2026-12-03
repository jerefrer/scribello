//! A call being recorded: capture → mixer → `call.wav` in a new entry,
//! with the transcription queue held meanwhile.
//!
//! The mixing and the WAV writes run on the session's own thread, never in
//! an audio callback: the writer syncs the file to disk every 2 s.

use std::any::Any;
use std::path::PathBuf;
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use super::capture::{self, Frame};
use super::mixer::Mixer;
use super::wav::WavWriter;
use crate::engine::audio::SAMPLE_RATE;
use crate::jobs::{JobOptions, Jobs};
use crate::store::{Meta, Settings, Source, Status, Store};

/// Frames waiting for the session thread: about 10 s of audio at typical
/// buffer sizes, room for the queue to settle at start.
const FRAME_QUEUE: usize = 1024;
/// How often the session thread wakes without audio, to keep ticking.
const POLL: Duration = Duration::from_millis(200);
const WAV_HEADER_LEN: u64 = 44;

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

impl Notify for AppHandle {
    fn status(&self, meta: &Meta) {
        self.emit("job-status", meta).ok();
    }
    fn tick(&self, id: &str, elapsed: f64) {
        self.emit("call-tick", Tick { id, elapsed }).ok();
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
        Self::start_with(Arc::new(app.clone()), store.clone(), Arc::new(jobs.clone()), &CpalCapture, opts)
    }

    pub(crate) fn start_with(
        notify: Arc<dyn Notify>,
        store: Arc<Store>,
        queue: Arc<dyn QueueControl>,
        factory: &dyn CaptureFactory,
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
        let started = (|| -> Result<JoinHandle<Result<f64>>> {
            std::fs::create_dir_all(&dir).context("cannot create the recording's folder")?;
            let wav = WavWriter::create(&meta.audio_path)?;
            store.save_meta(&meta)?;
            let (mixer, notify) = (Mixer::new(mic.is_some()), notify.clone());
            std::thread::Builder::new()
                .name("call-recording".into())
                .spawn(move || record(rx, mixer, wav, &id, notify.as_ref()))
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

        log::info!("call {}: recording, microphone {}", meta.id, if mic.is_some() { "on" } else { "off" });
        notify.status(&meta);
        let session = Self { meta: meta.clone(), store, queue, notify, capture: Some(capture), thread: Some(thread) };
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
        drop(capture);
        let outcome = match self.thread.take() {
            Some(thread) => thread.join().map_err(|_| anyhow!("the recording thread panicked")).and_then(|r| r),
            None => Err(anyhow!("the recording thread is missing")),
        };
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

/// Runs on the session thread until every sender is gone.
fn record(rx: Receiver<Frame>, mut mixer: Mixer, mut wav: WavWriter, id: &str, notify: &dyn Notify) -> Result<f64> {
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
                mixer.push(&frame);
                let ready = mixer.take_ready();
                if failed.is_none() && !ready.is_empty() {
                    if let Err(e) = wav.write(&ready) {
                        log::error!("call {id}: writing the recording failed: {e:#}");
                        failed = Some(e);
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let elapsed = started.elapsed().as_secs_f64();
        if elapsed >= next_tick {
            notify.tick(id, elapsed);
            next_tick = elapsed.floor() + 1.0;
        }
    }
    if let Some(e) = failed {
        return Err(e);
    }
    wav.write(&mixer.drain())?;
    wav.finish()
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
            CallSession::start_with(Arc::new(Silent), store, Arc::new(SlowQueue), &FloodCapture, options()).unwrap();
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
        let result = CallSession::start_with(Arc::new(Silent), store.clone(), queue.clone(), &FailingCapture, options());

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
            CallSession::start_with(Arc::new(Silent), store, queue.clone(), &OneSecondCapture, options()).unwrap();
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
            CallSession::start_with(Arc::new(Silent), temp_store(), queue.clone(), &OneSecondCapture, options()).unwrap();

        // Act
        drop(session);

        // Assert
        assert_eq!(queue.0.lock().unwrap().last(), Some(&"release"));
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
