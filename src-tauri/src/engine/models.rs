//! The models Scribello needs, where they live, and how to fetch them.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use anyhow::{anyhow, bail, Context, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use whisper_rs::DtwModelPreset;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Quality {
    /// Whisper large-v3: best spelling of glossary terms (benchmark: 89% vs 42%).
    Accurate,
    /// Whisper large-v3-turbo: about twice as fast.
    Fast,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelId {
    WhisperLargeV3,
    WhisperLargeV3Turbo,
    Segmentation,
    SpeakerEmbedding,
}

pub struct ModelSpec {
    pub id: ModelId,
    pub file: &'static str,
    pub url: &'static str,
    /// Download size in bytes; also the installed size unless `archive_member` is set.
    pub size: u64,
    /// For archives: the member to extract as `file`.
    pub archive_member: Option<&'static str>,
}

/// The speaker models come from our own `models-speaker-v1` release, an
/// unmodified mirror of sherpa-onnx's: upstream replaced one by a re-export a
/// byte longer, which failed every new install against the pinned size.
pub const MODELS: &[ModelSpec] = &[
    ModelSpec {
        id: ModelId::WhisperLargeV3,
        file: "ggml-large-v3.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3.bin",
        size: 3_095_033_483,
        archive_member: None,
    },
    ModelSpec {
        id: ModelId::WhisperLargeV3Turbo,
        file: "ggml-large-v3-turbo.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin",
        size: 1_624_555_275,
        archive_member: None,
    },
    ModelSpec {
        id: ModelId::Segmentation,
        file: "pyannote-segmentation-3-0.onnx",
        url: "https://github.com/jerefrer/scribello/releases/download/models-speaker-v1/sherpa-onnx-pyannote-segmentation-3-0.tar.bz2",
        size: 6_958_444,
        archive_member: Some("model.onnx"),
    },
    ModelSpec {
        id: ModelId::SpeakerEmbedding,
        file: "3dspeaker-eres2net-base-16k.onnx",
        url: "https://github.com/jerefrer/scribello/releases/download/models-speaker-v1/3dspeaker_speech_eres2net_base_sv_zh-cn_3dspeaker_16k.onnx",
        size: 39_593_761,
        archive_member: None,
    },
];

pub fn spec(id: ModelId) -> &'static ModelSpec {
    MODELS.iter().find(|m| m.id == id).expect("every ModelId has a spec")
}

impl Quality {
    pub fn model(self) -> ModelId {
        match self {
            Quality::Accurate => ModelId::WhisperLargeV3,
            Quality::Fast => ModelId::WhisperLargeV3Turbo,
        }
    }
    pub fn dtw(self) -> DtwModelPreset {
        match self {
            Quality::Accurate => DtwModelPreset::LargeV3,
            Quality::Fast => DtwModelPreset::LargeV3Turbo,
        }
    }
}

/// Models every transcription needs besides the Whisper model.
pub const SPEAKER_MODELS: [ModelId; 2] = [ModelId::Segmentation, ModelId::SpeakerEmbedding];

pub fn path(dir: &Path, id: ModelId) -> PathBuf {
    dir.join(spec(id).file)
}

pub fn is_installed(dir: &Path, id: ModelId) -> bool {
    let s = spec(id);
    match std::fs::metadata(path(dir, id)) {
        Ok(m) => s.archive_member.is_some() || m.len() == s.size,
        Err(_) => false,
    }
}

/// Download `id` into `dir`, resuming a previous partial download.
/// `on_progress(received, total)` is called as bytes arrive.
pub async fn download(
    dir: &Path,
    id: ModelId,
    mut on_progress: impl FnMut(u64, u64),
    cancel: Arc<AtomicBool>,
) -> Result<()> {
    let s = spec(id);
    tokio::fs::create_dir_all(dir).await?;
    let part = dir.join(format!("{}.part", s.file));
    let mut have = tokio::fs::metadata(&part).await.map(|m| m.len()).unwrap_or(0);
    if have > s.size {
        tokio::fs::remove_file(&part).await?;
        have = 0;
    }
    if have < s.size {
        let client = reqwest::Client::builder().user_agent("Scribello").build()?;
        let mut req = client.get(s.url);
        if have > 0 {
            req = req.header(reqwest::header::RANGE, format!("bytes={have}-"));
        }
        let resp = req.send().await.context("could not reach the download server")?;
        if !resp.status().is_success() {
            bail!("download failed: HTTP {}", resp.status());
        }
        let resumed = resp.status() == reqwest::StatusCode::PARTIAL_CONTENT;
        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .append(resumed)
            .write(true)
            .truncate(!resumed)
            .open(&part)
            .await?;
        if !resumed {
            have = 0;
        }
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            if cancel.load(Ordering::Relaxed) {
                file.flush().await?;
                bail!(super::CANCELLED);
            }
            let chunk = chunk.context("the download was interrupted")?;
            file.write_all(&chunk).await?;
            have += chunk.len() as u64;
            on_progress(have, s.size);
        }
        file.flush().await?;
    }
    if have != s.size {
        bail!("the download is incomplete ({have} of {} bytes)", s.size);
    }
    let dest = path(dir, id);
    match s.archive_member {
        None => tokio::fs::rename(&part, &dest).await?,
        Some(member) => {
            let (src, out) = (part.clone(), dest.clone());
            tokio::task::spawn_blocking(move || extract_member(&src, member, &out)).await??;
            tokio::fs::remove_file(&part).await?;
        }
    }
    Ok(())
}

fn extract_member(archive: &Path, member: &str, dest: &Path) -> Result<()> {
    let file = std::fs::File::open(archive)?;
    let mut tar = tar::Archive::new(bzip2::read::BzDecoder::new(file));
    for entry in tar.entries()? {
        let mut entry = entry?;
        if entry.path()?.file_name().and_then(|n| n.to_str()) == Some(member) {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            let tmp = dest.with_extension("tmp");
            std::fs::write(&tmp, bytes)?;
            std::fs::rename(tmp, dest)?;
            return Ok(());
        }
    }
    Err(anyhow!("{member} not found in the downloaded archive"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Network check, run before each release with `cargo test -- --ignored`:
    /// a file replaced at its URL (even by one byte) makes every new install
    /// fail with "the download is incomplete", as from 2026-11-19 to v0.2.5.
    #[tokio::test]
    #[ignore = "needs the network"]
    async fn should_serve_every_model_at_the_size_the_app_expects() {
        // Arrange
        let client = reqwest::Client::builder().user_agent("Scribello").build().unwrap();

        // Act
        let mut served = Vec::new();
        for m in MODELS {
            let resp = client.head(m.url).send().await.unwrap();
            let length = resp
                .headers()
                .get(reqwest::header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
            served.push((m.file, resp.status().as_u16(), length));
        }

        // Assert
        let expected: Vec<_> = MODELS.iter().map(|m| (m.file, 200, Some(m.size))).collect();
        assert_eq!(served, expected);
    }

    /// A first launch, minus Whisper: what failed for every new user of v0.2.4.
    #[tokio::test]
    #[ignore = "needs the network"]
    async fn should_install_the_speaker_models_into_an_empty_folder() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("scribello-fresh-install-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        // Act
        for id in SPEAKER_MODELS {
            download(&dir, id, |_, _| {}, Arc::new(AtomicBool::new(false))).await.unwrap();
        }

        // Assert
        assert!(SPEAKER_MODELS.iter().all(|id| is_installed(&dir, *id)));
        std::fs::remove_dir_all(&dir).ok();
    }
}
