//! The transcription queue: one job at a time on a background thread.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::engine::glossary::{key, parse_entry};
use crate::engine::models::Quality;
use crate::engine::pipeline::{Engine, Event, Options, Paths, Transcript};
use crate::engine::CANCELLED;
use crate::store::{Meta, Status, Store};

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

pub struct Jobs {
    store: Arc<Store>,
    app: AppHandle,
    queue: Sender<String>,
    current: Arc<Mutex<Option<(String, Arc<AtomicBool>)>>>,
    /// Holds the loaded Whisper model; emptied before the app exits.
    engine: Arc<Mutex<Engine>>,
    /// Set on exit: queued jobs are skipped instead of reloading the model.
    stopping: Arc<AtomicBool>,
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
        {
            let (store, app, current) = (store.clone(), app.clone(), current.clone());
            let (engine, stopping) = (engine.clone(), stopping.clone());
            std::thread::Builder::new()
                .name("transcription".into())
                .spawn(move || {
                    for id in rx {
                        if stopping.load(Ordering::Relaxed) {
                            continue;
                        }
                        let cancel = Arc::new(AtomicBool::new(false));
                        *current.lock().unwrap() = Some((id.clone(), cancel.clone()));
                        let Ok(mut engine) = engine.lock() else { break };
                        run_one(&mut engine, &app, &store, &resources, &id, cancel);
                        drop(engine);
                        *current.lock().unwrap() = None;
                    }
                })
                .expect("cannot start the transcription thread");
        }
        Self { store, app, queue: tx, current, engine, stopping }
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
        };
        self.store.save_meta(&meta)?;
        self.queue.send(meta.id.clone())?;
        self.app.emit("job-status", &meta).ok();
        Ok(meta)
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
        if let Some((_, flag)) = self.current.lock().unwrap().as_ref() {
            flag.store(true, Ordering::Relaxed);
        }
        // Waits for a cancelled job to return, which takes at most a moment.
        if let Ok(mut engine) = self.engine.lock() {
            *engine = Engine::default();
            log::info!("speech model released before exit");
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
/// Usage is keyed by an entry's term, not its whole line, so adding variants keeps it.
fn prioritised(terms: &[String], usage: &std::collections::HashMap<String, u32>) -> Vec<String> {
    let mut ranked: Vec<(usize, &String)> = terms.iter().enumerate().collect();
    ranked.sort_by_key(|(i, t)| (std::cmp::Reverse(usage.get(&parse_entry(t).term).copied().unwrap_or(0)), *i));
    ranked.into_iter().map(|(_, t)| t.clone()).collect()
}

fn count_usage(transcript: &Transcript, glossary: &mut crate::store::Glossary) {
    let by_key: std::collections::HashMap<String, String> = glossary
        .terms
        .iter()
        .map(|t| {
            let term = parse_entry(t).term;
            (key(&term), term)
        })
        .collect();
    let mut counts: std::collections::HashMap<String, u32> = Default::default();
    for p in &transcript.paragraphs {
        for w in &p.words {
            let core: String = w.text.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
            if let Some(term) = by_key.get(&key(&core)) {
                *counts.entry(term.clone()).or_default() += 1;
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
    fn should_put_frequent_terms_first_and_keep_list_order_otherwise() {
        // Arrange
        let terms: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        let usage = [("c".to_string(), 5), ("d".to_string(), 2)].into_iter().collect();

        // Act
        let out = prioritised(&terms, &usage);

        // Assert
        assert_eq!(out, vec!["c", "d", "a", "b"]);
    }

    #[test]
    fn should_count_entry_with_variants_when_its_term_appears() {
        // Arrange
        let word = |text: &str| crate::engine::types::Word { text: text.into(), start: 0.0, end: 1.0, prob: 0.9, heard: None };
        let transcript = Transcript {
            language: "en".into(),
            duration: 2.0,
            speakers: 1,
            paragraphs: vec![crate::engine::assemble::Paragraph {
                speaker: 0,
                start: 0.0,
                words: vec![word("the"), word("Mahāyāna,")],
                skipped_until: None,
            }],
        };
        let entry = "Mahāyāna = Mayana, Mayani".to_string();
        let mut glossary = crate::store::Glossary { terms: vec![entry.clone()], usage: Default::default() };

        // Act
        count_usage(&transcript, &mut glossary);

        // Assert: counted under the term, so adding variants later keeps the count.
        assert_eq!(glossary.usage.get("Mahāyāna"), Some(&1));
    }

    #[test]
    fn should_rank_entry_by_its_term_usage_when_it_has_variants() {
        // Arrange
        let terms: Vec<String> = vec!["Rinpoche".into(), "Mahāyāna = Mayana".into()];
        let usage = [("Mahāyāna".to_string(), 3)].into_iter().collect();

        // Act
        let out = prioritised(&terms, &usage);

        // Assert
        assert_eq!(out, vec!["Mahāyāna = Mayana", "Rinpoche"]);
    }
}
