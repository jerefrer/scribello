//! One transcription from start to finish. See docs/design.md, "Transcription pipeline".

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};

use super::assemble::{paragraphs, Paragraph};
use super::asr::{Recognizer, Request};
use super::audio::{self, SAMPLE_RATE};
use super::diarize::{diarize, Turn};
use super::glossary::{build_prompt, dictionary_from_lists, Normalizer};
use super::language::{self, Verdict};
use super::models::{self, ModelId, Quality};
use super::sounds::{self, SpeechMap, Tagger};
use super::types::Word;
use super::{chunk, repeat, CANCELLED};

/// Token budget for the glossary prompt (whisper allows ~224; see the benchmark).
const PROMPT_BUDGET: usize = 180;
/// Pieces whose loudest 20 ms frame stays below this hold no speech; skipping
/// them avoids Whisper inventing text ("Thank you.") in silence.
const SPEECH_FLOOR_DB: f32 = -45.0;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    /// ISO 639-1 codes of the languages spoken; empty means any. Each piece
    /// is decoded in the likeliest of them.
    pub languages: Vec<String>,
    /// `None` estimates the number of speakers; `Some(1)` skips speaker detection.
    pub speakers: Option<u32>,
    pub quality: Quality,
    /// Glossary terms, most important first.
    pub glossary: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    /// The language most of the recording is in.
    pub language: String,
    pub duration: f64,
    pub speakers: u32,
    pub paragraphs: Vec<Paragraph>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    LoadingModel,
    ReadingAudio,
    Transcribing,
    FindingSpeakers,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Event {
    Stage { stage: Stage },
    /// Overall progress, 0.0–1.0.
    Progress { fraction: f32 },
    Duration { seconds: f64 },
    /// The language of the piece being transcribed, when it changes.
    Language { language: String },
    /// Newly transcribed words, for the live preview.
    Words { words: Vec<Word> },
}

pub struct Paths {
    pub models: PathBuf,
    pub wordlists: PathBuf,
    /// The sound classifier that finds passages without speech.
    pub sound_tagging: PathBuf,
}

impl Paths {
    /// `resources`: the folder bundled with the app.
    pub fn new(models: PathBuf, resources: &Path) -> Self {
        Self { models, wordlists: resources.join("wordlists"), sound_tagging: resources.join("sound-tagging") }
    }
}

/// Holds the loaded speech model between transcriptions (loading takes seconds).
#[derive(Default)]
pub struct Engine {
    recognizer: Option<(Quality, Recognizer)>,
}

const DECODE_SHARE: f32 = 0.04;
const SPEAKER_SHARE: f32 = 0.03;

impl Engine {
    pub fn run(
        &mut self,
        audio_path: &Path,
        opts: &Options,
        paths: &Paths,
        emit: impl Fn(Event) + Send + Sync + 'static,
        cancel: Arc<AtomicBool>,
    ) -> Result<Transcript> {
        let emit = Arc::new(emit);
        let check = |c: &AtomicBool| if c.load(Ordering::Relaxed) { Err(anyhow!(CANCELLED)) } else { Ok(()) };

        emit(Event::Stage { stage: Stage::LoadingModel });
        let recognizer = self.recognizer(opts.quality, &paths.models)?;
        check(&cancel)?;

        emit(Event::Stage { stage: Stage::ReadingAudio });
        let mut timing = Timing::default();
        let reading = std::time::Instant::now();
        let samples = {
            let emit = emit.clone();
            let c = cancel.clone();
            audio::load_mono_16k(
                audio_path,
                move |f| emit(Event::Progress { fraction: f * DECODE_SHARE }),
                move || c.load(Ordering::Relaxed),
            )?
        };
        timing.reading = reading.elapsed();
        let samples = Arc::new(samples);
        let duration = samples.len() as f64 / SAMPLE_RATE as f64;
        emit(Event::Duration { seconds: duration });

        // Speakers are found on the CPU while Whisper runs on the GPU.
        let speakers = opts.speakers;
        let diarization = (speakers != Some(1)).then(|| {
            let samples = samples.clone();
            let seg = models::path(&paths.models, ModelId::Segmentation);
            let emb = models::path(&paths.models, ModelId::SpeakerEmbedding);
            std::thread::spawn(move || {
                let t = std::time::Instant::now();
                let turns = diarize(&samples, &seg, &emb, speakers);
                log::info!("speakers found in {:.1} s", t.elapsed().as_secs_f32());
                turns
            })
        });

        emit(Event::Stage { stage: Stage::Transcribing });
        let tagger = Tagger::load(&paths.sound_tagging)?;
        let tagging = std::cell::Cell::new(std::time::Duration::ZERO);
        let mut speech_map = SpeechMap::new(samples.len(), |r: Range<usize>| {
            let t = std::time::Instant::now();
            let p = tagger.speech(&samples[r]);
            tagging.set(tagging.get() + t.elapsed());
            Ok(p)
        });
        let prompt = build_prompt(&opts.glossary, PROMPT_BUDGET, |t| recognizer.count_tokens(t));
        let mut normalizers: HashMap<String, Normalizer> = HashMap::new();
        let mut words: Vec<Word> = Vec::new();
        let mut skipped: Vec<Range<f64>> = Vec::new();
        let mut last_was_skipped = false;
        let mut seconds_per_language: HashMap<String, f64> = HashMap::new();
        let mut current_language: Option<String> = None;
        let total = samples.len() as f32;
        let seconds = |r: &Range<usize>| (r.start as f64 / SAMPLE_RATE as f64)..(r.end as f64 / SAMPLE_RATE as f64);

        for piece in chunk::plan(&samples) {
            check(&cancel)?;
            if loudest_db(&samples[piece.clone()]) < SPEECH_FLOOR_DB {
                continue;
            }
            // Music and chanting are left out before Whisper hears them: its
            // language detector cannot tell music from speech.
            let without_speech = speech_map.without_speech(piece.clone())?;
            for gap in &without_speech {
                let t = seconds(gap);
                log::info!("no speech from {:.0} s to {:.0} s, left untranscribed", t.start, t.end);
            }
            let mut parts = Vec::new();
            for (range, speech) in sounds::partition(piece, &without_speech) {
                if !speech {
                    parts.push((range, Verdict::Unrecognized));
                    continue;
                }
                let mut judge = |r: Range<usize>| {
                    let t = std::time::Instant::now();
                    let p = recognizer.language_probs(&samples[r]);
                    timing.language += t.elapsed();
                    timing.language_passes += 1;
                    p
                };
                let split = |r: Range<usize>| r.start + chunk::split_point(&samples[r.clone()]);
                parts.extend(language::spans(range, &opts.languages, &mut judge, &split)?);
            }
            for (part, verdict) in parts {
                check(&cancel)?;
                let slice = &samples[part.clone()];
                let base = DECODE_SHARE + (1.0 - DECODE_SHARE - SPEAKER_SHARE) * part.start as f32 / total;
                let span = (1.0 - DECODE_SHARE - SPEAKER_SHARE) * slice.len() as f32 / total;
                let time = seconds(&part);
                let language = match verdict {
                    Verdict::Speech(l) => l,
                    Verdict::Unrecognized => {
                        match skipped.last_mut() {
                            Some(last) if last_was_skipped => last.end = time.end,
                            _ => skipped.push(time),
                        }
                        last_was_skipped = true;
                        emit(Event::Progress { fraction: base + span });
                        continue;
                    }
                };
                last_was_skipped = false;
                *seconds_per_language.entry(language.clone()).or_default() += time.end - time.start;
                if current_language.as_ref() != Some(&language) {
                    emit(Event::Language { language: language.clone() });
                    current_language = Some(language.clone());
                }
                let progress = {
                    let emit = emit.clone();
                    move |f: f32| emit(Event::Progress { fraction: base + span * f })
                };
                let mut req = Request { samples: slice, offset: time.start, language: &language, prompt: &prompt, retry: false, fast: false };
                let t = std::time::Instant::now();
                let first = recognizer.transcribe(&req, progress.clone(), cancel.clone())?;
                timing.decoding += t.elapsed();
                timing.decodes += 1;
                let mut piece_words = first.words;
                if repeat::loop_words(&piece_words) > 0 {
                    check(&cancel)?;
                    req.retry = true;
                    let t = std::time::Instant::now();
                    let second = recognizer.transcribe(&req, progress, cancel.clone())?;
                    timing.decoding += t.elapsed();
                    timing.decodes += 1;
                    if repeat::loop_words(&second.words) < repeat::loop_words(&piece_words) {
                        piece_words = second.words;
                    }
                    piece_words = repeat::collapse(piece_words);
                }
                let norm = normalizers
                    .entry(language.clone())
                    .or_insert_with(|| load_normalizer(&opts.glossary, &paths.wordlists, &language));
                let piece_words = norm.normalize_words(piece_words);
                emit(Event::Words { words: piece_words.clone() });
                words.extend(piece_words);
                emit(Event::Progress { fraction: base + span });
            }
        }

        emit(Event::Stage { stage: Stage::FindingSpeakers });
        timing.tagging = tagging.get();
        let waiting = std::time::Instant::now();
        let turns: Vec<Turn> = match diarization {
            None => Vec::new(),
            Some(handle) => handle.join().map_err(|_| anyhow!("speaker detection crashed"))??,
        };
        check(&cancel)?;
        let language = seconds_per_language
            .into_iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(l, _)| l)
            .or_else(|| opts.languages.first().cloned())
            .unwrap_or_else(|| "en".into());
        let paragraphs = paragraphs(words, &turns, &skipped);
        let speakers = paragraphs.iter().map(|p| p.speaker + 1).max().unwrap_or(0);
        emit(Event::Progress { fraction: 1.0 });
        timing.speakers_wait = waiting.elapsed();
        log::info!("timing: {timing}");
        Ok(Transcript { language, duration, speakers, paragraphs })
    }

    fn recognizer(&mut self, quality: Quality, models_dir: &Path) -> Result<&mut Recognizer> {
        if self.recognizer.as_ref().map(|(q, _)| *q) != Some(quality) {
            self.recognizer = None; // free the previous model before loading another
            let model = models::path(models_dir, quality.model());
            self.recognizer = Some((quality, Recognizer::load(&model, quality.dtw())?));
        }
        Ok(&mut self.recognizer.as_mut().unwrap().1)
    }
}

/// Where a transcription's time went, logged when it ends.
#[derive(Default)]
struct Timing {
    reading: std::time::Duration,
    tagging: std::time::Duration,
    language: std::time::Duration,
    language_passes: u32,
    decoding: std::time::Duration,
    decodes: u32,
    speakers_wait: std::time::Duration,
}

impl std::fmt::Display for Timing {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(
            f,
            "reading {:.1} s, sound tagging {:.1} s, language {:.1} s ({} passes), decoding {:.1} s ({} runs), waiting for speakers {:.1} s",
            self.reading.as_secs_f32(),
            self.tagging.as_secs_f32(),
            self.language.as_secs_f32(),
            self.language_passes,
            self.decoding.as_secs_f32(),
            self.decodes,
            self.speakers_wait.as_secs_f32()
        )
    }
}

/// Shared engine handle for the app: one transcription runs at a time.
pub type SharedEngine = Arc<Mutex<Engine>>;

fn loudest_db(samples: &[f32]) -> f32 {
    samples
        .chunks((SAMPLE_RATE / 50) as usize)
        .map(|f| {
            let rms = (f.iter().map(|x| x * x).sum::<f32>() / f.len() as f32).sqrt();
            20.0 * rms.max(1e-9).log10()
        })
        .fold(f32::MIN, f32::max)
}

/// The language's word list plus English, which teachings in any language quote.
fn load_normalizer(glossary: &[String], wordlists: &Path, language: &str) -> Normalizer {
    let mut lists = Vec::new();
    for lang in ["en", language] {
        if let Ok(text) = std::fs::read_to_string(wordlists.join(format!("{lang}.txt"))) {
            lists.push(text);
        }
    }
    let refs: Vec<&str> = lists.iter().map(String::as_str).collect();
    Normalizer::new(glossary, dictionary_from_lists(&refs))
}
