//! English captions translated on the fly with an Opus-MT (Marian) model.
//!
//! The Helsinki-NLP models are converted once, outside the app, by
//! `scripts/convert-translation-model.py`: float16 safetensors (half the
//! download), a trimmed `config.json`, and one `tokenizers` file per side.
//! Decoding is greedy, on the CPU: on an M-series Mac the median sentence
//! takes 140–200 ms depending on the pair (`scripts/translation-check.md`).
//! Metal was 2.6 times faster in isolation but would share the GPU with the
//! live Whisper model and costs about 5 s to load, so it is left off.

use std::path::Path;

use anyhow::{anyhow, Context, Result};
use candle_core::{DType, Device, Tensor, D};
use candle_nn::VarBuilder;
use candle_transformers::models::marian::{Config, MTModel};
use serde::Deserialize;
use tokenizers::Tokenizer;

/// Longest translation produced, in target tokens.
const MAX_TOKENS: usize = 256;

/// What `config.json` holds besides candle's `Config`.
#[derive(Deserialize)]
struct Extra {
    /// Target-language token a multi-target model needs before the text
    /// (`>>pt<<` for `opus-mt-en-ROMANCE`).
    #[serde(default)]
    source_prefix: Option<String>,
}

/// One loaded language pair (English to the model's target).
pub struct Translator {
    model: MTModel,
    config: Config,
    prefix: Option<String>,
    source: Tokenizer,
    target: Tokenizer,
    device: Device,
}

impl Translator {
    /// `dir` holds `model.safetensors`, `config.json`, `tokenizer-source.json`
    /// and `tokenizer-target.json`.
    pub fn load(dir: &Path) -> Result<Self> {
        let device = Device::Cpu;
        let json = std::fs::read(dir.join("config.json")).context("could not read the translation model's config")?;
        let config: Config = serde_json::from_slice(&json).context("the translation model's config is invalid")?;
        let extra: Extra = serde_json::from_slice(&json).context("the translation model's config is invalid")?;
        let weights =
            std::fs::read(dir.join("model.safetensors")).context("could not read the translation model")?;
        let vb = VarBuilder::from_buffered_safetensors(weights, DType::F32, &device)?;
        let model = MTModel::new(&config, vb).context("could not load the translation model")?;
        let tokenizer = |name: &str| {
            Tokenizer::from_file(dir.join(name)).map_err(|e| anyhow!("could not load the translation tokenizer: {e}"))
        };
        Ok(Self {
            model,
            source: tokenizer("tokenizer-source.json")?,
            target: tokenizer("tokenizer-target.json")?,
            config,
            prefix: extra.source_prefix,
            device,
        })
    }

    /// Translate one sentence or caption, greedily, up to `MAX_TOKENS` tokens.
    pub fn translate(&mut self, text: &str) -> Result<String> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(String::new());
        }
        let text = match &self.prefix {
            Some(prefix) => format!("{prefix} {text}"),
            None => text.to_string(),
        };
        let mut ids = self.source.encode(text, false).map_err(|e| anyhow!("could not tokenize: {e}"))?.get_ids().to_vec();
        // Positions past the model's table do not exist; a caption that long
        // is cut rather than refused.
        ids.truncate(self.config.max_position_embeddings.saturating_sub(1));
        ids.push(self.config.eos_token_id);

        self.model.reset_kv_cache();
        let input = Tensor::new(ids.as_slice(), &self.device)?.unsqueeze(0)?;
        let encoded = self.model.encoder().forward(&input, 0)?;

        // The decoder starts from the pad token and must never emit it again
        // (`bad_words_ids` in the Hugging Face config).
        let vocab = self.config.decoder_vocab_size.unwrap_or(self.config.vocab_size);
        let mut ban = vec![0f32; vocab];
        if let Some(pad) = ban.get_mut(self.config.pad_token_id as usize) {
            *pad = f32::NEG_INFINITY;
        }
        let ban = Tensor::from_vec(ban, vocab, &self.device)?;

        let mut out = vec![self.config.decoder_start_token_id];
        for step in 0..MAX_TOKENS {
            // With the key/value cache, only the newest token is fed after the first step.
            let start = if step == 0 { 0 } else { out.len() - 1 };
            let input = Tensor::new(&out[start..], &self.device)?.unsqueeze(0)?;
            let logits = self.model.decode(&input, &encoded, start)?.squeeze(0)?;
            let last = logits.get(logits.dim(0)? - 1)?.broadcast_add(&ban)?;
            let token = last.argmax(D::Minus1)?.to_scalar::<u32>()?;
            if token == self.config.eos_token_id || token == self.config.forced_eos_token_id {
                break;
            }
            out.push(token);
        }
        let text = self.target.decode(&out[1..], true).map_err(|e| anyhow!("could not detokenize: {e}"))?;
        Ok(text.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a converted model:
    /// `SCRIBELLO_TEST_TRANSLATION_DIR=/path/to/en-fr` (see `scripts/convert-translation-model.py`).
    #[test]
    #[ignore]
    fn translates_simple_sentence_to_french() {
        // Arrange
        let dir = std::env::var("SCRIBELLO_TEST_TRANSLATION_DIR").unwrap();
        let mut translator = Translator::load(Path::new(&dir)).unwrap();

        // Act
        let french = translator.translate("Good morning, everyone.").unwrap();

        // Assert
        assert!(french.contains("Bonjour"), "{french}");
    }
}
