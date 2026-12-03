//! The transcription queue: one job at a time on a background thread.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::engine::glossary::key;
use crate::engine::models::Quality;
use crate::engine::pipeline::{Engine, Event, Options, Paths, Transcript};
use crate::engine::CANCELLED;
use crate::store::{Meta, Source, Status, Store};

/// What the user chose in the "new transcription" sheet.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobOptions {
    /// Languages spoken in the recording; empty means any.
    #[serde(alias = "language", default, deserialize_with = "crate::store::one_or_many")]
    pub languages: Vec<String>,
    pub speakers: Option<u32>,
    pub quality: Quality,
    pub use_glossary: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobEvent {
    id: String,
    event: Event,
}

/// Cheap to clone: every clone drives the same queue and worker.
#[derive(Clone)]
pub struct Jobs {
    store: Arc<Store>,
    app: AppHandle,
    queue: Sender<String>,
    current: Arc<Mutex<Option<(String, Arc<AtomicBool>)>>>,
    /// Holds the loaded Whisper model; emptied before the app exits.
    engine: Arc<Mutex<Engine>>,
    /// Set on exit: queued jobs are skipped instead of reloading the model.
    stopping: Arc<AtomicBool>,
    /// Held while a call is recorded, so the GPU stays free for it.
    gate: Arc<Gate>,
}

/// Lets the worker take its next job only while not held. A count, so each
/// `hold` is undone by its own `release` only.
#[derive(Default)]
pub(crate) struct Gate {
    holds: Mutex<usize>,
    released: Condvar,
}

impl Gate {
    /// Blocks while the gate is held, then runs `start` with the gate's lock
    /// still taken: a `hold` cannot slip in between, so once `hold` returns,
    /// a job either has not started or is already marked as current.
    pub(crate) fn pass<T>(&self, start: impl FnOnce() -> T) -> T {
        // A panic while holding this lock leaves a plain counter: still usable.
        let mut holds = self.holds.lock().unwrap_or_else(PoisonError::into_inner);
        while *holds > 0 {
            holds = self.released.wait(holds).unwrap_or_else(PoisonError::into_inner);
        }
        start()
    }

    pub(crate) fn hold(&self) {
        *self.holds.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    }

    pub(crate) fn release(&self) {
        let mut holds = self.holds.lock().unwrap_or_else(PoisonError::into_inner);
        *holds = holds.saturating_sub(1);
        drop(holds);
        self.released.notify_all();
    }

    /// Opens the gate whatever holds it, for good: the app is exiting.
    pub(crate) fn open(&self) {
        *self.holds.lock().unwrap_or_else(PoisonError::into_inner) = 0;
        self.released.notify_all();
    }
}

impl Jobs {
    /// `resources`: the bundled resource folder (word lists, sound model).
    pub fn start(app: AppHandle, store: Arc<Store>, resources: PathBuf) -> Self {
        // Jobs left running or queued by a previous session cannot resume.
        if let Ok(list) = store.list() {
            for mut m in list.into_iter().filter(|m| matches!(m.status, Status::Queued | Status::Running)) {
                m.status = Status::Failed;
                m.error = Some("interrupted".into());
                store.save_meta(&m).ok();
            }
        }
        let (tx, rx) = channel::<String>();
        let current: Arc<Mutex<Option<(String, Arc<AtomicBool>)>>> = Arc::default();
        let engine: Arc<Mutex<Engine>> = Arc::default();
        let stopping = Arc::new(AtomicBool::new(false));
        let gate: Arc<Gate> = Arc::default();
        {
            let (store, app, current) = (store.clone(), app.clone(), current.clone());
            let (engine, stopping, gate) = (engine.clone(), stopping.clone(), gate.clone());
            std::thread::Builder::new()
                .name("transcription".into())
                .spawn(move || {
                    for id in rx {
                        // Marked as current under the gate's lock, so a call
                        // holding the queue then always finds it to requeue.
                        let started = gate.pass(|| {
                            if stopping.load(Ordering::Relaxed) {
                                return None;
                            }
                            let cancel = Arc::new(AtomicBool::new(false));
                            *current.lock().unwrap() = Some((id.clone(), cancel.clone()));
                            Some(cancel)
                        });
                        let Some(cancel) = started else { continue };
                        let Ok(mut engine) = engine.lock() else { break };
                        run_one(&mut engine, &app, &store, &resources, &id, cancel);
                        drop(engine);
                        *current.lock().unwrap() = None;
                    }
                })
                .expect("cannot start the transcription thread");
        }
        Self { store, app, queue: tx, current, engine, stopping, gate }
    }

    pub fn submit(&self, audio_path: PathBuf, options: JobOptions) -> Result<Meta> {
        if !audio_path.is_file() {
            bail!("file not found");
        }
        let title = audio_path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let meta = Meta {
            id: uuid::Uuid::new_v4().to_string(),
            title,
            audio_path,
            created_at: now_ms(),
            status: Status::Queued,
            error: None,
            options,
            duration: None,
            language: None,
            speaker_names: Vec::new(),
            source: Source::File,
        };
        self.store.save_meta(&meta)?;
        self.queue.send(meta.id.clone())?;
        self.app.emit("job-status", &meta).ok();
        Ok(meta)
    }

    /// Queues an entry already in the library (a recorded call) with `options`.
    pub fn transcribe(&self, id: &str, options: JobOptions) -> Result<Meta> {
        let mut meta = self.store.meta(id)?;
        meta.options = options;
        self.store.save_meta(&meta)?;
        self.retry(id)
    }

    pub fn retry(&self, id: &str) -> Result<Meta> {
        let mut meta = self.store.meta(id)?;
        meta.status = Status::Queued;
        meta.error = None;
        self.store.save_meta(&meta)?;
        self.queue.send(meta.id.clone())?;
        self.app.emit("job-status", &meta).ok();
        Ok(meta)
    }

    /// Called as the app exits: cancels the running job, skips queued ones,
    /// and frees the Whisper model. whisper.cpp aborts the process at exit
    /// ("you haven't deallocated all Metal resources") if the model is still
    /// loaded on the GPU, so macOS reported a crash on every quit after a
    /// transcription.
    pub fn shutdown(&self) {
        self.stopping.store(true, Ordering::Relaxed);
        // A worker waiting on a held queue would otherwise never see `stopping`.
        self.gate.open();
        if let Some((_, flag)) = self.current.lock().unwrap().as_ref() {
            flag.store(true, Ordering::Relaxed);
        }
        // Waits for a cancelled job to return, which takes at most a moment.
        if let Ok(mut engine) = self.engine.lock() {
            *engine = Engine::default();
            log::info!("speech model released before exit");
        }
    }

    /// Queued jobs wait until [`Jobs::release`]; a running job is not affected.
    pub fn hold(&self) {
        self.gate.hold();
    }

    pub fn release(&self) {
        self.gate.release();
    }

    /// Cancels the running job and puts it back at the end of the queue.
    /// Returns its id, or `None` when nothing was running or the job ended
    /// on its own before the cancellation reached it.
    pub fn requeue_current(&self) -> Result<Option<String>> {
        let running = self.current.lock().map_err(|_| anyhow!("the queue state is poisoned"))?.clone();
        let Some((id, flag)) = running else { return Ok(None) };
        flag.store(true, Ordering::Relaxed);
        // The worker clears `current` once the job has returned and saved its
        // status; cancelling takes at most a moment.
        loop {
            let still = self.current.lock().map_err(|_| anyhow!("the queue state is poisoned"))?;
            if !matches!(still.as_ref(), Some((_, f)) if Arc::ptr_eq(f, &flag)) {
                break;
            }
            drop(still);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let mut meta = self.store.meta(&id)?;
        if meta.status != Status::Cancelled {
            return Ok(None);
        }
        meta.status = Status::Queued;
        meta.error = None;
        self.store.save_meta(&meta)?;
        self.queue.send(id.clone())?;
        self.app.emit("job-status", &meta).ok();
        log::info!("job {id}: put back in the queue for a call");
        Ok(Some(id))
    }

    /// Frees the Whisper model the worker keeps loaded between jobs.
    pub fn unload_engine(&self) {
        if let Ok(mut engine) = self.engine.lock() {
            *engine = Engine::default();
            log::info!("speech model released for a call");
        }
    }

    pub fn cancel(&self, id: &str) -> Result<()> {
        if let Some((cur, flag)) = self.current.lock().unwrap().as_ref() {
            if cur == id {
                flag.store(true, Ordering::Relaxed);
                return Ok(());
            }
        }
        // Still waiting in the queue: the worker skips anything not Queued.
        let mut meta = self.store.meta(id)?;
        if meta.status == Status::Queued {
            meta.status = Status::Cancelled;
            self.store.save_meta(&meta)?;
            self.app.emit("job-status", &meta).ok();
        }
        Ok(())
    }
}

fn run_one(
    engine: &mut Engine,
    app: &AppHandle,
    store: &Store,
    resources: &std::path::Path,
    id: &str,
    cancel: Arc<AtomicBool>,
) {
    let Ok(mut meta) = store.meta(id) else { return };
    if meta.status != Status::Queued {
        return;
    }
    meta.status = Status::Running;
    store.save_meta(&meta).ok();
    app.emit("job-status", &meta).ok();

    let mut glossary = store.glossary();
    let terms = if meta.options.use_glossary { prioritised(&glossary.terms, &glossary.usage) } else { Vec::new() };
    let options = Options {
        languages: meta.options.languages.clone(),
        speakers: meta.options.speakers,
        quality: meta.options.quality,
        glossary: terms,
    };
    let paths = Paths::new(store.models_dir(), resources);
    let size_mb = std::fs::metadata(&meta.audio_path).map(|m| m.len() as f64 / 1e6).unwrap_or(0.0);
    log::info!(
        "job {id}: start {:?} ({size_mb:.0} MB), languages {:?}, quality {:?}, speakers {:?}, {} glossary terms",
        meta.audio_path,
        options.languages,
        options.quality,
        options.speakers,
        options.glossary.len()
    );
    let started = Instant::now();
    let _activity = crate::activity::Activity::begin("Transcribing a recording");
    let emitter = app.clone();
    let job_id = id.to_string();
    let decile = std::sync::atomic::AtomicU32::new(0);
    let throttle = Mutex::new(ProgressThrottle::default());
    let result = engine.run(
        &meta.audio_path,
        &options,
        &paths,
        move |event| {
            log_event(&job_id, started, &decile, &event);
            if let Event::Progress { fraction } = event {
                if !throttle.lock().map(|mut t| t.pass(fraction)).unwrap_or(true) {
                    return;
                }
            }
            emitter.emit("job", JobEvent { id: job_id.clone(), event }).ok();
        },
        cancel,
    );
    let seconds = started.elapsed().as_secs();

    match result {
        Ok(transcript) => {
            if let Err(e) = store.save_result(id, &transcript) {
                meta.status = Status::Failed;
                meta.error = Some(e.to_string());
            } else {
                let skipped = transcript.paragraphs.iter().filter(|p| p.skipped_until.is_some()).count();
                log::info!(
                    "job {id}: done in {seconds} s for {:.0} s of audio, {} paragraphs ({skipped} untranscribed), {} speakers, mostly {}",
                    transcript.duration,
                    transcript.paragraphs.len(),
                    transcript.speakers,
                    transcript.language
                );
                meta.status = Status::Done;
                meta.duration = Some(transcript.duration);
                meta.language = Some(transcript.language.clone());
                if meta.options.use_glossary {
                    count_usage(&transcript, &mut glossary);
                    store.save_glossary(&glossary).ok();
                }
            }
        }
        Err(e) if e.to_string() == CANCELLED => {
            log::info!("job {id}: cancelled after {seconds} s");
            meta.status = Status::Cancelled;
        }
        Err(e) => {
            log::error!("job {id}: failed after {seconds} s: {e:#}");
            meta.status = Status::Failed;
            meta.error = Some(format!("{e:#}"));
        }
    }
    store.save_meta(&meta).ok();
    app.emit("job-status", &meta).ok();
}

/// Lets through one progress event per 0.1%. Reading a file reports every
/// audio packet: about 300,000 events in a few seconds for a two-hour
/// recording, which flooded the interface and kept its bar from settling.
#[derive(Default)]
struct ProgressThrottle {
    last: f32,
}

impl ProgressThrottle {
    const STEP: f32 = 0.001;

    fn pass(&mut self, fraction: f32) -> bool {
        let done = fraction >= 1.0 && self.last < 1.0;
        if done || fraction - self.last >= Self::STEP - 1e-6 {
            self.last = fraction;
            return true;
        }
        false
    }
}

/// One log line per stage, language and duration, and one per 10% of progress;
/// words are left out.
fn log_event(id: &str, started: Instant, decile: &std::sync::atomic::AtomicU32, event: &Event) {
    let t = started.elapsed().as_secs_f32();
    match event {
        Event::Stage { stage } => log::info!("job {id}: +{t:.1} s stage {stage:?}"),
        Event::Duration { seconds } => log::info!("job {id}: +{t:.1} s audio is {seconds:.0} s long"),
        Event::Language { language } => log::info!("job {id}: +{t:.1} s language {language}"),
        Event::Progress { fraction } => {
            let d = (fraction * 10.0) as u32;
            if d > decile.fetch_max(d, Ordering::Relaxed) {
                log::info!("job {id}: +{t:.1} s {}%", d * 10);
            }
        }
        Event::Words { .. } => {}
    }
}

/// Terms seen most often in past transcripts first, then the user's order.
fn prioritised(terms: &[String], usage: &std::collections::HashMap<String, u32>) -> Vec<String> {
    let mut ranked: Vec<(usize, &String)> = terms.iter().enumerate().collect();
    ranked.sort_by_key(|(i, t)| (std::cmp::Reverse(usage.get(*t).copied().unwrap_or(0)), *i));
    ranked.into_iter().map(|(_, t)| t.clone()).collect()
}

fn count_usage(transcript: &Transcript, glossary: &mut crate::store::Glossary) {
    let by_key: std::collections::HashMap<String, &String> = glossary.terms.iter().map(|t| (key(t), t)).collect();
    let mut counts: std::collections::HashMap<String, u32> = Default::default();
    for p in &transcript.paragraphs {
        for w in &p.words {
            let core: String = w.text.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
            if let Some(term) = by_key.get(&key(&core)) {
                *counts.entry((*term).clone()).or_default() += 1;
            }
        }
    }
    for (t, n) in counts {
        *glossary.usage.entry(t).or_default() += n;
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn should_pass_one_progress_event_per_tenth_of_a_percent_when_reading_floods_them() {
        // Arrange: 300,000 packets, as when reading a two-hour recording.
        let mut throttle = super::ProgressThrottle::default();

        // Act
        let passed = (1..=300_000).filter(|i| throttle.pass(*i as f32 / 300_000.0 * 0.04)).count();

        // Assert: 4% of the bar in steps of 0.1%.
        assert_eq!(passed, 40);
    }

    #[test]
    fn should_always_pass_the_end_of_a_job() {
        // Arrange
        let mut throttle = super::ProgressThrottle::default();
        throttle.pass(0.9995);

        // Act
        let end = throttle.pass(1.0);

        // Assert
        assert!(end);
    }

    use super::*;

    #[test]
    fn held_queue_does_not_start_next_job() {
        // Arrange
        let gate = Arc::new(Gate::default());
        gate.hold();
        let (passed_tx, passed_rx) = std::sync::mpsc::channel();
        let worker = gate.clone();
        std::thread::spawn(move || {
            worker.pass(|| ());
            passed_tx.send(()).ok();
        });

        // Act
        let while_held = passed_rx.recv_timeout(std::time::Duration::from_millis(200));
        gate.release();
        let after_release = passed_rx.recv_timeout(std::time::Duration::from_millis(200));

        // Assert
        assert!(while_held.is_err(), "the worker went on while the queue was held");
        assert!(after_release.is_ok(), "the worker stayed blocked after release");
    }

    #[test]
    fn should_not_block_when_the_queue_is_not_held() {
        // Arrange
        let gate = Gate::default();

        // Act + Assert: returns at once instead of hanging the test
        gate.pass(|| ());
    }

    #[test]
    fn should_let_a_hold_wait_until_a_starting_job_is_marked_current() {
        // Arrange: the worker is past the gate, about to mark its job current
        let gate = Arc::new(Gate::default());
        let current = Arc::new(Mutex::new(None::<&str>));
        let (entered_tx, entered) = std::sync::mpsc::channel();
        let worker = {
            let (gate, current) = (gate.clone(), current.clone());
            std::thread::spawn(move || {
                gate.pass(|| {
                    entered_tx.send(()).ok();
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    *current.lock().unwrap() = Some("job");
                })
            })
        };
        entered.recv().unwrap();

        // Act: a call holds the queue, then looks for the running job
        gate.hold();
        let seen = *current.lock().unwrap();

        // Assert
        assert_eq!(seen, Some("job"));
        worker.join().unwrap();
    }

    #[test]
    fn should_stay_held_until_every_hold_is_released() {
        // Arrange
        let gate = Arc::new(Gate::default());
        gate.hold();
        gate.hold();
        gate.release();
        let (passed_tx, passed_rx) = std::sync::mpsc::channel();
        let worker = gate.clone();
        std::thread::spawn(move || {
            worker.pass(|| ());
            passed_tx.send(()).ok();
        });

        // Act
        let while_held = passed_rx.recv_timeout(std::time::Duration::from_millis(200));
        gate.release();
        let after_release = passed_rx.recv_timeout(std::time::Duration::from_secs(2));

        // Assert
        assert!(while_held.is_err(), "one release opened a gate held twice");
        assert!(after_release.is_ok());
    }

    #[test]
    fn should_open_a_held_gate_for_good_at_exit() {
        // Arrange
        let gate = Gate::default();
        gate.hold();
        gate.hold();

        // Act
        gate.open();

        // Assert: returns at once instead of hanging the test
        gate.pass(|| ());
    }

    #[test]
    fn should_put_frequent_terms_first_and_keep_list_order_otherwise() {
        // Arrange
        let terms: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        let usage = [("c".to_string(), 5), ("d".to_string(), 2)].into_iter().collect();

        // Act
        let out = prioritised(&terms, &usage);

        // Assert
        assert_eq!(out, vec!["c", "d", "a", "b"]);
    }
}
