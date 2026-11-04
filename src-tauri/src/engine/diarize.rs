//! Who speaks when: pyannote segmentation + speaker embeddings + clustering,
//! all through sherpa-onnx.

use std::path::Path;

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use sherpa_onnx::{
    FastClusteringConfig, OfflineSpeakerDiarization, OfflineSpeakerDiarizationConfig,
    OfflineSpeakerSegmentationModelConfig, OfflineSpeakerSegmentationPyannoteModelConfig,
    SpeakerEmbeddingExtractorConfig,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    pub start: f64,
    pub end: f64,
    pub speaker: u32,
}

/// `num_speakers`: the count when the user knows it, otherwise estimated.
pub fn diarize(
    samples: &[f32],
    segmentation_model: &Path,
    embedding_model: &Path,
    num_speakers: Option<u32>,
) -> Result<Vec<Turn>> {
    // Whisper runs meanwhile and also uses CPU threads: more than 4 here
    // slowed the whole job down (190 s → 271 s for 12 min of audio on an M1 Max).
    let threads = std::thread::available_parallelism().map(|n| (n.get() / 2).clamp(1, 4)).unwrap_or(2) as i32;
    let config = OfflineSpeakerDiarizationConfig {
        segmentation: OfflineSpeakerSegmentationModelConfig {
            pyannote: OfflineSpeakerSegmentationPyannoteModelConfig {
                model: Some(segmentation_model.to_string_lossy().into_owned()),
                ..Default::default()
            },
            num_threads: threads,
            ..Default::default()
        },
        embedding: SpeakerEmbeddingExtractorConfig {
            model: Some(embedding_model.to_string_lossy().into_owned()),
            num_threads: threads,
            ..Default::default()
        },
        clustering: FastClusteringConfig {
            num_clusters: num_speakers.map(|n| n as i32).unwrap_or(-1),
            threshold: CLUSTER_THRESHOLD,
            ..Default::default()
        },
        ..Default::default()
    };
    let sd = OfflineSpeakerDiarization::create(&config)
        .ok_or_else(|| anyhow!("could not load the speaker models"))?;
    let result = sd.process(samples).ok_or_else(|| anyhow!("speaker detection failed"))?;
    let turns: Vec<Turn> = result
        .sort_by_start_time()
        .into_iter()
        .map(|s| Turn { start: s.start as f64, end: s.end as f64, speaker: s.speaker.max(0) as u32 })
        .collect();
    Ok(if num_speakers.is_some() { turns } else { absorb_minor_speakers(turns) })
}

/// Larger values give fewer speakers. 0.5 (the sherpa-onnx default) split a
/// 12-minute Q&A into 31 voices; most real voices were kept at 0.75.
const CLUSTER_THRESHOLD: f32 = 0.75;
/// A "speaker" with less talk than this is clustering noise (a cough, a
/// chant, a laugh), not a person: give its turns to the nearest real speaker.
const MINOR_SPEAKER_S: f64 = 8.0;
const MINOR_SPEAKER_SHARE: f64 = 0.02;

fn absorb_minor_speakers(turns: Vec<Turn>) -> Vec<Turn> {
    let mut talk: std::collections::HashMap<u32, f64> = Default::default();
    for t in &turns {
        *talk.entry(t.speaker).or_default() += t.end - t.start;
    }
    let total: f64 = talk.values().sum();
    let floor = MINOR_SPEAKER_S.max(total * MINOR_SPEAKER_SHARE);
    let major = |s: u32| talk.get(&s).copied().unwrap_or(0.0) >= floor;
    if !turns.iter().any(|t| major(t.speaker)) {
        return turns;
    }
    let mut out: Vec<Turn> = Vec::with_capacity(turns.len());
    for (i, t) in turns.iter().enumerate() {
        let speaker = if major(t.speaker) {
            t.speaker
        } else {
            let gap = |o: &Turn| (o.start - t.end).max(t.start - o.end).max(0.0);
            let before = turns[..i].iter().rev().find(|o| major(o.speaker));
            let after = turns[i + 1..].iter().find(|o| major(o.speaker));
            match (before, after) {
                (Some(b), Some(a)) => if gap(b) <= gap(a) { b.speaker } else { a.speaker },
                (Some(o), None) | (None, Some(o)) => o.speaker,
                (None, None) => t.speaker,
            }
        };
        match out.last_mut() {
            Some(last) if last.speaker == speaker && t.start - last.end < 0.5 => last.end = last.end.max(t.end),
            _ => out.push(Turn { speaker, ..t.clone() }),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(start: f64, end: f64, speaker: u32) -> Turn {
        Turn { start, end, speaker }
    }

    #[test]
    fn should_give_a_brief_voice_to_the_nearest_real_speaker_when_estimating() {
        // Arrange: speakers 0 and 1 talk for minutes, speaker 7 for 2 s.
        let turns = vec![turn(0.0, 100.0, 0), turn(100.2, 102.0, 7), turn(110.0, 200.0, 1)];

        // Act
        let out = absorb_minor_speakers(turns);

        // Assert: the 2 s turn joins speaker 0, the closer one, and merges with it.
        assert_eq!(out, vec![turn(0.0, 102.0, 0), turn(110.0, 200.0, 1)]);
    }

    #[test]
    fn should_keep_every_speaker_when_all_talk_long_enough() {
        // Arrange
        let turns = vec![turn(0.0, 30.0, 0), turn(30.0, 60.0, 1), turn(60.0, 90.0, 2)];

        // Act
        let out = absorb_minor_speakers(turns.clone());

        // Assert
        assert_eq!(out, turns);
    }
}
