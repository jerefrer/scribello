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
    on_progress: impl FnMut(u64, u64),
    cancel: Arc<AtomicBool>,
) -> Result<()> {
    let s = spec(id);
    tokio::fs::create_dir_all(dir).await?;
    let part = dir.join(format!("{}.part", s.file));
    fetch(s.url, s.size, &part, on_progress, cancel).await?;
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

/// Download `url` (`size` bytes) to `part`, resuming what is already there.
async fn fetch(
    url: &str,
    size: u64,
    part: &Path,
    mut on_progress: impl FnMut(u64, u64),
    cancel: Arc<AtomicBool>,
) -> Result<()> {
    let mut have = tokio::fs::metadata(part).await.map(|m| m.len()).unwrap_or(0);
    if have > size {
        tokio::fs::remove_file(part).await?;
        have = 0;
    }
    if have < size {
        let client = reqwest::Client::builder().user_agent("Scribello").build()?;
        let mut req = client.get(url);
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
            .open(part)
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
            on_progress(have, size);
        }
        file.flush().await?;
    }
    if have != size {
        bail!("the download is incomplete ({have} of {size} bytes)");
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

/// A translation model: one English-to-`code` Opus-MT pair, converted for
/// Scribello (see `scripts/convert-translation-model.py`).
pub struct TranslationSpec {
    pub code: &'static str,
    /// English name, for listings; the interface localises it.
    pub name: &'static str,
    /// The tar asset in the `models-translation-v1` release.
    pub file: &'static str,
    /// Download size in bytes.
    pub size: u64,
}

/// The files at the root of every translation tar.
pub const TRANSLATION_FILES: [&str; 4] =
    ["model.safetensors", "config.json", "tokenizer-source.json", "tokenizer-target.json"];

const TRANSLATION_URL: &str = "https://github.com/jerefrer/scribello/releases/download/models-translation-v1";

/// Only the pairs that reached 26/30 in `scripts/translation-check.md`.
pub const TRANSLATIONS: &[TranslationSpec] = &[
    TranslationSpec { code: "fr", name: "French", file: "opus-mt-en-fr.tar", size: 156_866_560 },
    TranslationSpec { code: "es", name: "Spanish", file: "opus-mt-en-es.tar", size: 163_082_240 },
    TranslationSpec { code: "de", name: "German", file: "opus-mt-en-de.tar", size: 155_258_880 },
    TranslationSpec { code: "it", name: "Italian", file: "opus-mt-en-it.tar", size: 179_957_760 },
    TranslationSpec { code: "pt", name: "Portuguese", file: "opus-mt-en-pt.tar", size: 163_031_040 },
    TranslationSpec { code: "nl", name: "Dutch", file: "opus-mt-en-nl.tar", size: 165_335_040 },
    TranslationSpec { code: "ru", name: "Russian", file: "opus-mt-en-ru.tar", size: 160_542_720 },
];

pub fn translation_spec(code: &str) -> Option<&'static TranslationSpec> {
    TRANSLATIONS.iter().find(|t| t.code == code)
}

/// Where the English-to-`code` model lives once installed.
pub fn translation_dir(dir: &Path, code: &str) -> PathBuf {
    dir.join("translation").join(format!("en-{code}"))
}

pub fn translation_installed(dir: &Path, code: &str) -> bool {
    let model = translation_dir(dir, code);
    TRANSLATION_FILES.iter().all(|f| model.join(f).is_file())
}

/// One line of the target-language picker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TranslationTarget {
    pub code: &'static str,
    pub name: &'static str,
    pub installed: bool,
    pub size: u64,
}

pub fn translation_targets(dir: &Path) -> Vec<TranslationTarget> {
    TRANSLATIONS
        .iter()
        .map(|t| TranslationTarget {
            code: t.code,
            name: t.name,
            installed: translation_installed(dir, t.code),
            size: t.size,
        })
        .collect()
}

/// Download the English-to-`code` model into `dir` and unpack it.
pub async fn download_translation(
    dir: &Path,
    code: &str,
    on_progress: impl FnMut(u64, u64),
    cancel: Arc<AtomicBool>,
) -> Result<()> {
    let t = translation_spec(code).ok_or_else(|| anyhow!("no translation model for {code}"))?;
    let root = dir.join("translation");
    tokio::fs::create_dir_all(&root).await?;
    let part = root.join(format!("{}.part", t.file));
    fetch(&format!("{TRANSLATION_URL}/{}", t.file), t.size, &part, on_progress, cancel).await?;
    install_translation(part, translation_dir(dir, code)).await
}

/// Unpack a downloaded translation tar into `dest` and remove the tar.
async fn install_translation(part: PathBuf, dest: PathBuf) -> Result<()> {
    let src = part.clone();
    let unpacked = tokio::task::spawn_blocking(move || extract_all(&src, &dest)).await?;
    // Complete but unusable (corrupt, unsafe): drop it, or every retry would
    // find a full .part, skip the download and fail the same way.
    tokio::fs::remove_file(&part).await.ok();
    unpacked
}

pub fn delete_translation(dir: &Path, code: &str) -> Result<()> {
    if translation_spec(code).is_none() {
        bail!("no translation model for {code}");
    }
    if let Some(t) = translation_spec(code) {
        std::fs::remove_file(dir.join("translation").join(format!("{}.part", t.file))).ok();
    }
    match std::fs::remove_dir_all(translation_dir(dir, code)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// Unpack a plain tar into `dest`, which only appears once it is complete.
/// Entries must be regular files or folders below the root: a tar from the
/// network never writes outside `dest`.
fn extract_all(archive: &Path, dest: &Path) -> Result<()> {
    let tmp = dest.with_extension("tmp");
    if let Err(e) = unpack_safely(archive, &tmp) {
        std::fs::remove_dir_all(&tmp).ok();
        return Err(e);
    }
    std::fs::remove_dir_all(dest).ok();
    std::fs::rename(&tmp, dest)?;
    Ok(())
}

fn unpack_safely(archive: &Path, into: &Path) -> Result<()> {
    std::fs::remove_dir_all(into).ok();
    std::fs::create_dir_all(into)?;
    let mut tar = tar::Archive::new(std::fs::File::open(archive)?);
    for entry in tar.entries()? {
        let mut entry = entry?;
        let kind = entry.header().entry_type();
        if !(kind.is_file() || kind.is_dir()) {
            bail!("the downloaded archive holds an unexpected entry type");
        }
        let name = entry.path()?.into_owned();
        if name.components().any(|c| !matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir)) {
            bail!("the downloaded archive holds an unsafe path: {}", name.display());
        }
        entry.unpack_in(into)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("scribello-models-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn file_entry(tar: &mut tar::Builder<Vec<u8>>, name: &str, body: &[u8]) {
        let mut header = tar::Header::new_gnu();
        header.set_size(body.len() as u64);
        header.set_mode(0o644);
        // Written raw: `set_path` itself refuses "..".
        header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
        header.set_cksum();
        tar.append(&header, body).unwrap();
    }

    fn write_tar(dir: &Path, names: &[&str]) -> PathBuf {
        let mut tar = tar::Builder::new(Vec::new());
        for name in names {
            file_entry(&mut tar, name, name.as_bytes());
        }
        let path = dir.join("pair.tar");
        std::fs::write(&path, tar.into_inner().unwrap()).unwrap();
        path
    }

    #[test]
    fn should_unpack_every_file_of_a_translation_tar_into_its_folder() {
        // Arrange
        let dir = scratch("valid");
        let archive = write_tar(&dir, &TRANSLATION_FILES);
        let dest = translation_dir(&dir, "fr");
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();

        // Act
        extract_all(&archive, &dest).unwrap();

        // Assert
        assert!(translation_installed(&dir, "fr"));
        assert_eq!(std::fs::read_to_string(dest.join("config.json")).unwrap(), "config.json");
        assert!(!dest.with_extension("tmp").exists());
    }

    #[test]
    fn should_reject_a_tar_entry_that_climbs_out_of_the_folder() {
        // Arrange
        let dir = scratch("traversal");
        let archive = write_tar(&dir, &["config.json", "../escaped.txt"]);
        let dest = dir.join("translation").join("en-fr");
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();

        // Act
        let result = extract_all(&archive, &dest);

        // Assert
        assert!(result.is_err());
        assert!(!dir.join("translation").join("escaped.txt").exists());
        assert!(!dest.exists(), "a rejected archive leaves nothing installed");
    }

    #[test]
    fn should_reject_a_tar_entry_with_an_absolute_path() {
        // Arrange
        let dir = scratch("absolute");
        let archive = write_tar(&dir, &["/tmp/scribello-absolute.txt"]);
        let dest = dir.join("out");

        // Act
        let result = extract_all(&archive, &dest);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn should_list_each_target_as_installed_only_when_all_four_files_are_there() {
        // Arrange
        let dir = scratch("targets");
        let fr = translation_dir(&dir, "fr");
        std::fs::create_dir_all(&fr).unwrap();
        for f in TRANSLATION_FILES {
            std::fs::write(fr.join(f), "x").unwrap();
        }
        let es = translation_dir(&dir, "es");
        std::fs::create_dir_all(&es).unwrap();
        std::fs::write(es.join("config.json"), "x").unwrap();

        // Act
        let targets = translation_targets(&dir);

        // Assert
        let installed: Vec<(&str, bool)> = targets.iter().map(|t| (t.code, t.installed)).collect();
        assert_eq!(installed[0], ("fr", true));
        assert_eq!(installed[1], ("es", false));
        assert_eq!(targets.len(), 7);
        assert!(targets.iter().all(|t| t.size > 0 && !t.name.is_empty()));
    }

    #[test]
    fn should_delete_an_installed_translation_model_and_accept_a_missing_one() {
        // Arrange
        let dir = scratch("delete");
        let de = translation_dir(&dir, "de");
        std::fs::create_dir_all(&de).unwrap();
        std::fs::write(de.join("config.json"), "x").unwrap();

        // Act
        delete_translation(&dir, "de").unwrap();
        let again = delete_translation(&dir, "de");
        let unknown = delete_translation(&dir, "../models");

        // Assert
        assert!(!de.exists());
        assert!(again.is_ok());
        assert!(unknown.is_err());
    }

    #[test]
    fn should_remove_the_download_and_leave_nothing_installed_when_unpacking_fails() {
        // Arrange
        let dir = scratch("corrupt");
        let part = dir.join("opus-mt-en-fr.tar.part");
        std::fs::write(&part, vec![7u8; 2048]).unwrap();
        let dest = translation_dir(&dir, "fr");
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();

        // Act
        let result = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(install_translation(part.clone(), dest.clone()));

        // Assert
        assert!(result.is_err());
        assert!(!part.exists(), "a retry would reuse the corrupt download");
        assert!(!dest.exists() && !dest.with_extension("tmp").exists());
    }

    #[test]
    fn should_delete_a_stale_partial_download_with_the_model() {
        // Arrange
        let dir = scratch("stale-part");
        let part = dir.join("translation").join("opus-mt-en-es.tar.part");
        std::fs::create_dir_all(part.parent().unwrap()).unwrap();
        std::fs::write(&part, "x").unwrap();

        // Act
        delete_translation(&dir, "es").unwrap();

        // Assert
        assert!(!part.exists());
    }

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
