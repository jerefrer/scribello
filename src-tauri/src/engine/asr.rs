//! Speech recognition with whisper.cpp, producing timed words.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use anyhow::{anyhow, Context, Result};
use whisper_rs::{
    DtwMode, DtwModelPreset, DtwParameters, FullParams, SamplingStrategy, WhisperContext,
    WhisperContextParameters, WhisperState,
};

use super::audio::SAMPLE_RATE;
use super::types::Word;

pub struct Recognizer {
    ctx: WhisperContext,
    state: WhisperState,
}

/// How one piece of audio should be decoded.
pub struct Request<'a> {
    pub samples: &'a [f32],
    /// Offset of `samples` in the whole recording, in seconds.
    pub offset: f64,
    /// ISO 639-1 code.
    pub language: &'a str,
    pub prompt: &'a str,
    /// Second attempt after a repetition loop: no prompt influence, sampling.
    pub retry: bool,
}

pub struct Output {
    pub words: Vec<Word>,
    pub language: String,
}

impl Recognizer {
    pub fn load(model: &Path, dtw: DtwModelPreset) -> Result<Self> {
        let mut params = WhisperContextParameters::default();
        params.use_gpu(true);
        // Flash attention disables DTW, which gives the word times click-to-seek relies on.
        params.flash_attn(false);
        params.dtw_parameters(DtwParameters {
            mode: DtwMode::ModelPreset { model_preset: dtw },
            ..Default::default()
        });
        let path = model.to_str().ok_or_else(|| anyhow!("model path is not valid UTF-8"))?;
        let ctx = WhisperContext::new_with_params(path, params).context("could not load the speech model")?;
        let state = ctx.create_state().context("could not prepare the speech model")?;
        Ok(Self { ctx, state })
    }

    /// Number of tokens `text` takes, for fitting the glossary prompt.
    pub fn count_tokens(&self, text: &str) -> usize {
        self.ctx.tokenize(text, 1024).map(|t| t.len()).unwrap_or(usize::MAX)
    }

    /// Probability of each language Whisper knows, for up to 30 s of audio.
    pub fn language_probs(&mut self, samples: &[f32]) -> Result<Vec<(String, f32)>> {
        let threads = std::thread::available_parallelism().map(|n| n.get().min(8)).unwrap_or(4);
        self.state.pcm_to_mel(samples, threads).context("language detection failed")?;
        let (_, probs) = self.state.lang_detect(0, threads).context("language detection failed")?;
        Ok(probs
            .into_iter()
            .enumerate()
            .filter_map(|(i, p)| whisper_rs::get_lang_str(i as i32).map(|l| (l.to_string(), p)))
            .collect())
    }

    pub fn transcribe(
        &mut self,
        req: &Request,
        mut on_progress: impl FnMut(f32) + 'static,
        cancel: Arc<AtomicBool>,
    ) -> Result<Output> {
        let mut params = if req.retry {
            FullParams::new(SamplingStrategy::Greedy { best_of: 5 })
        } else {
            FullParams::new(SamplingStrategy::BeamSearch { beam_size: 5, patience: -1.0 })
        };
        params.set_language(Some(req.language));
        params.set_n_threads(std::thread::available_parallelism().map(|n| n.get().min(8)).unwrap_or(4) as i32);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_special(false);
        params.set_print_timestamps(false);
        params.set_token_timestamps(true);
        params.set_suppress_nst(true);
        if req.retry {
            params.set_temperature(0.4);
            params.set_no_context(true);
        } else if !req.prompt.is_empty() {
            // Our vendored whisper.cpp carries this prompt into every 30 s window
            // (`carry_initial_prompt` defaults to true there; whisper-rs has no
            // setter). Without it, the window after the first keeps only the last
            // 224 tokens of prompt + text, which drops the glossary's first terms.
            params.set_initial_prompt(req.prompt);
        }
        params.set_progress_callback_safe(move |p: i32| on_progress(p as f32 / 100.0));
        // whisper-rs 0.16 casts the abort callback's user data back to `F`
        // after storing a `Box<dyn FnMut>`; passing an already boxed closure
        // makes `F` that very type. A bare closure reads garbage and aborts
        // encoding at random ("failed to encode", error -6).
        let abort: Box<dyn FnMut() -> bool> = Box::new(move || cancel.load(Ordering::Relaxed));
        params.set_abort_callback_safe(abort);

        self.state.full(params, req.samples).context("speech recognition failed")?;
        let lang_id = self.state.full_lang_id_from_state();
        let language = whisper_rs::get_lang_str(lang_id).unwrap_or("en").to_string();
        let words = self.collect_words(req.offset, req.samples.len() as f64 / SAMPLE_RATE as f64)?;
        Ok(Output { words, language })
    }

    /// Merge tokens into words: a token starting with a space opens a word, any
    /// other token (subword, punctuation) extends the current one. Bytes are
    /// gathered before decoding because a token can end mid-character.
    fn collect_words(&self, offset: f64, duration: f64) -> Result<Vec<Word>> {
        struct Pending {
            bytes: Vec<u8>,
            start: f64,
            end: f64,
            prob: f32,
        }
        let eot = self.ctx.token_eot();
        let mut pending: Vec<Pending> = Vec::new();
        for seg in self.state.as_iter() {
            for i in 0..seg.n_tokens() {
                let Some(tok) = seg.get_token(i) else { continue };
                if tok.token_id() >= eot {
                    continue; // special and timestamp tokens
                }
                let data = tok.token_data();
                let bytes = tok.to_bytes().unwrap_or_default();
                if bytes.is_empty() {
                    continue;
                }
                // DTW gives the moment the token is spoken; fall back to the coarser t0/t1.
                let at = if data.t_dtw >= 0 { data.t_dtw } else { data.t0 } as f64 / 100.0;
                let end = (data.t1 as f64 / 100.0).max(at);
                let opens = bytes[0] == b' ' || pending.is_empty();
                if opens {
                    pending.push(Pending { bytes: bytes.to_vec(), start: at, end, prob: data.p });
                } else {
                    let w = pending.last_mut().unwrap();
                    w.bytes.extend_from_slice(bytes);
                    w.end = w.end.max(end);
                    w.prob = w.prob.min(data.p);
                }
            }
        }
        let mut words: Vec<Word> = pending
            .into_iter()
            .filter_map(|p| {
                let text = String::from_utf8_lossy(&p.bytes).trim().to_string();
                (!text.is_empty()).then(|| Word {
                    text,
                    start: offset + p.start.clamp(0.0, duration),
                    end: offset + p.end.clamp(0.0, duration),
                    prob: p.prob,
                    heard: None,
                })
            })
            .collect();
        // A word lasts until the next one starts, unless a pause separates them.
        for i in 0..words.len() {
            let next = words.get(i + 1).map(|n| n.start);
            let w = &mut words[i];
            if let Some(next) = next {
                if w.end > next || next - w.start < 1.0 {
                    w.end = next;
                }
            }
            if w.end < w.start {
                w.end = w.start;
            }
        }
        Ok(words)
    }
}
