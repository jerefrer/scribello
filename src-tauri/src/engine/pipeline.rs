//! One transcription from start to finish. See docs/design.md, "Transcription pipeline".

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
use super::models::{self, ModelId, Quality};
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
    /// ISO 639-1 code, or `None` to detect.
    pub language: Option<String>,
    /// `None` estimates the number of speakers; `Some(1)` skips speaker detection.
    pub speakers: Option<u32>,
    pub quality: Quality,
    /// Glossary terms, most important first.
    pub glossary: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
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
    Language { language: String },
    /// Newly transcribed words, for the live preview.
    Words { words: Vec<Word> },
}

pub struct Paths {
    pub models: PathBuf,
    pub wordlists: PathBuf,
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
        let samples = {
            let emit = emit.clone();
            let c = cancel.clone();
            audio::load_mono_16k(
                audio_path,
                move |f| emit(Event::Progress { fraction: f * DECODE_SHARE }),
                move || c.load(Ordering::Relaxed),
            )?
        };
        let samples = Arc::new(samples);
        let duration = samples.len() as f64 / SAMPLE_RATE as f64;
        emit(Event::Duration { seconds: duration });

        // Speakers are found on the CPU while Whisper runs on the GPU.
        let speakers = opts.speakers;
        let diarization = (speakers != Some(1)).then(|| {
            let samples = samples.clone();
            let seg = models::path(&paths.models, ModelId::Segmentation);
            let emb = models::path(&paths.models, ModelId::SpeakerEmbedding);
            std::thread::spawn(move || diarize(&samples, &seg, &emb, speakers))
        });

        emit(Event::Stage { stage: Stage::Transcribing });
        let prompt = build_prompt(&opts.glossary, PROMPT_BUDGET, |t| recognizer.count_tokens(t));
        let pieces = chunk::plan(&samples);
        let language = match &opts.language {
            Some(l) => l.clone(),
            None => {
                let l = recognizer.detect_language(&samples, |s| loudest_db(s) >= SPEECH_FLOOR_DB)?;
                emit(Event::Language { language: l.clone() });
                l
            }
        };
        let mut normalizer: Option<Normalizer> = None;
        let mut words: Vec<Word> = Vec::new();
        let total = samples.len() as f32;

        for piece in pieces {
            check(&cancel)?;
            let slice = &samples[piece.clone()];
            if loudest_db(slice) < SPEECH_FLOOR_DB {
                continue;
            }
            let base = DECODE_SHARE + (1.0 - DECODE_SHARE - SPEAKER_SHARE) * piece.start as f32 / total;
            let span = (1.0 - DECODE_SHARE - SPEAKER_SHARE) * slice.len() as f32 / total;
            let progress = {
                let emit = emit.clone();
                move |f: f32| emit(Event::Progress { fraction: base + span * f })
            };
            let mut req = Request {
                samples: slice,
                offset: piece.start as f64 / SAMPLE_RATE as f64,
                language: Some(&language),
                prompt: &prompt,
                retry: false,
            };
            let first = recognizer.transcribe(&req, progress.clone(), cancel.clone())?;
            let mut piece_words = first.words;
            if repeat::loop_words(&piece_words) > 0 {
                check(&cancel)?;
                req.retry = true;
                let second = recognizer.transcribe(&req, progress, cancel.clone())?;
                if repeat::loop_words(&second.words) < repeat::loop_words(&piece_words) {
                    piece_words = second.words;
                }
                piece_words = repeat::collapse(piece_words);
            }
            let norm = normalizer.get_or_insert_with(|| load_normalizer(&opts.glossary, &paths.wordlists, &language));
            let piece_words = norm.normalize_words(piece_words);
            emit(Event::Words { words: piece_words.clone() });
            words.extend(piece_words);
            emit(Event::Progress { fraction: base + span });
        }

        emit(Event::Stage { stage: Stage::FindingSpeakers });
        let turns: Vec<Turn> = match diarization {
            None => Vec::new(),
            Some(handle) => handle.join().map_err(|_| anyhow!("speaker detection crashed"))??,
        };
        check(&cancel)?;
        let paragraphs = paragraphs(words, &turns);
        let speakers = paragraphs.iter().map(|p| p.speaker + 1).max().unwrap_or(0);
        emit(Event::Progress { fraction: 1.0 });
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
