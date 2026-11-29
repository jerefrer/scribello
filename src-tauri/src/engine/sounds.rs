//! Where a recording holds no speech: music, jingles, chanting.
//!
//! Whisper's language detector cannot tell instrumental music from speech
//! (a real instrumental track scored 0.6–0.8 for English or French), and the
//! no-speech probability whisper.cpp reports stays at 0. Decoding such audio
//! makes Whisper write stock phrases ("Sous-titrage ST' 501"). An AudioSet
//! classifier (Zipformer, through sherpa-onnx) separates them cleanly on 5 s
//! windows: music, a jingle and Tibetan chanting scored "Speech" at 0.03 or
//! less, speech 0.72 or more, a faint question far from the microphone 0.29.
//! Silero's voice detector, tried first, took chanting for speech and scored
//! the same instrumental passage 0.0 in one file and 0.7 in another.

use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;

use anyhow::{anyhow, Result};
use sherpa_onnx::{AudioTagging, AudioTaggingConfig, AudioTaggingModelConfig, OfflineZipformerAudioTaggingModelConfig};

use super::audio::SAMPLE_RATE;

const SR: usize = SAMPLE_RATE as usize;
/// Length of the windows the classifier judges.
const WINDOW: usize = 5 * SR;
/// A window scoring "Speech" below this holds no speech.
const MIN_SPEECH: f32 = 0.1;
/// Shorter stretches without speech (a breath, a pause, a short stinger) are
/// left to Whisper: cutting them could clip the words around them.
const MIN_RUN: usize = 10 * SR;
/// A stretch is extended by this much where a window shifted by it still
/// holds no speech, since music rarely starts on a window boundary.
const SHIFT: usize = WINDOW / 2;
/// Left to Whisper on each side of a stretch: it drops the first word of a
/// piece that starts exactly on it.
const EDGE: usize = SR / 2;
/// Speech left between two stretches of music shorter than this is not
/// worth decoding on its own.
const MIN_SPEECH_PART: usize = SR;
/// Index of "Speech" in AudioSet's class list.
const SPEECH_CLASS: i32 = 0;
const CLASSES: i32 = 527;

/// The AudioSet classifier, loaded once per transcription.
pub struct Tagger(AudioTagging);

impl Tagger {
    /// `dir` holds `model.int8.onnx` and `class_labels_indices.csv`.
    pub fn load(dir: &Path) -> Result<Self> {
        let threads = std::thread::available_parallelism().map(|n| (n.get() / 4).clamp(1, 2)).unwrap_or(1) as i32;
        let config = AudioTaggingConfig {
            model: AudioTaggingModelConfig {
                zipformer: OfflineZipformerAudioTaggingModelConfig {
                    model: Some(dir.join("model.int8.onnx").to_string_lossy().into_owned()),
                },
                num_threads: threads,
                ..Default::default()
            },
            labels: Some(dir.join("class_labels_indices.csv").to_string_lossy().into_owned()),
            top_k: CLASSES,
        };
        AudioTagging::create(&config).map(Tagger).ok_or_else(|| anyhow!("could not load the sound classifier"))
    }

    /// Probability that `samples` (16 kHz mono) contain speech.
    pub fn speech(&self, samples: &[f32]) -> f32 {
        let stream = self.0.create_stream();
        stream.accept_waveform(SAMPLE_RATE as i32, samples);
        self.0.compute(&stream, CLASSES).iter().find(|e| e.index == SPEECH_CLASS).map(|e| e.prob).unwrap_or(0.0)
    }
}

/// Windows of 5 s covering `0..total`; a remainder shorter than half a window
/// joins the last one, since the classifier is unreliable on scraps.
fn windows(total: usize) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = (0..total).step_by(WINDOW).map(|s| s..(s + WINDOW).min(total)).collect();
    if out.len() > 1 && out.last().is_some_and(|w| w.len() < WINDOW / 2) {
        let tail = out.pop().map(|w| w.end).unwrap_or(total);
        if let Some(last) = out.last_mut() {
            last.end = tail;
        }
    }
    out
}

/// Which windows of a recording hold speech, judged on demand and remembered,
/// so pieces can be asked about one by one while a stretch of music that runs
/// across two pieces is still measured whole.
pub struct SpeechMap<F> {
    windows: Vec<Range<usize>>,
    speech: Vec<Option<bool>>,
    /// Stretches already measured, by first and last window, so every piece
    /// sees the same bounds.
    stretches: HashMap<(usize, usize), Range<usize>>,
    score: F,
}

impl<F: FnMut(Range<usize>) -> Result<f32>> SpeechMap<F> {
    /// `score` gives the probability of speech in a range of samples.
    pub fn new(total: usize, score: F) -> Self {
        let windows = windows(total);
        let speech = vec![None; windows.len()];
        Self { windows, speech, stretches: HashMap::new(), score }
    }

    fn is_speech(&mut self, i: usize) -> Result<bool> {
        if let Some(known) = self.speech[i] {
            return Ok(known);
        }
        let yes = (self.score)(self.windows[i].clone())? >= MIN_SPEECH;
        self.speech[i] = Some(yes);
        Ok(yes)
    }

    fn total(&self) -> usize {
        self.windows.last().map_or(0, |w| w.end)
    }

    /// The samples of the stretch from window `first` to `last`: reaching
    /// half a window further where that half holds no speech either, then
    /// leaving a margin beside the speech.
    fn stretch(&mut self, first: usize, last: usize) -> Result<Range<usize>> {
        if let Some(known) = self.stretches.get(&(first, last)) {
            return Ok(known.clone());
        }
        let total = self.total();
        let mut run = self.windows[first].start..self.windows[last].end;
        if run.start >= SHIFT && (self.score)(run.start - SHIFT..run.start + SHIFT)? < MIN_SPEECH {
            run.start -= SHIFT;
        }
        if run.end + SHIFT <= total && (self.score)(run.end - SHIFT..run.end + SHIFT)? < MIN_SPEECH {
            run.end += SHIFT;
        }
        if run.start > 0 {
            run.start += EDGE;
        }
        if run.end < total {
            run.end -= EDGE;
        }
        self.stretches.insert((first, last), run.clone());
        Ok(run)
    }

    fn index_of(&self, sample: usize) -> usize {
        self.windows.iter().position(|w| w.contains(&sample)).unwrap_or(self.windows.len().saturating_sub(1))
    }

    /// The parts of `range` inside a stretch of at least 10 s without speech.
    pub fn without_speech(&mut self, range: Range<usize>) -> Result<Vec<Range<usize>>> {
        let mut out = Vec::new();
        if range.is_empty() || self.windows.is_empty() {
            return Ok(out);
        }
        // One window beyond each end: a stretch can reach half a window back.
        let last = (self.index_of(range.end - 1) + 1).min(self.windows.len() - 1);
        let mut i = self.index_of(range.start).saturating_sub(1);
        while i <= last {
            if self.is_speech(i)? {
                i += 1;
                continue;
            }
            let mut start = i;
            while start > 0 && !self.is_speech(start - 1)? {
                start -= 1;
            }
            let mut end = i;
            while end + 1 < self.windows.len() && !self.is_speech(end + 1)? {
                end += 1;
            }
            if self.windows[end].end - self.windows[start].start >= MIN_RUN {
                let run = self.stretch(start, end)?;
                let part = run.start.max(range.start)..run.end.min(range.end);
                if !part.is_empty() {
                    out.push(part);
                }
            }
            i = end + 1;
        }
        Ok(out)
    }
}

/// Split `range` into speech (`true`) and stretches without it (`false`),
/// given those stretches in order. A scrap of speech shorter than a second
/// joins the stretch beside it.
pub fn partition(range: Range<usize>, without_speech: &[Range<usize>]) -> Vec<(Range<usize>, bool)> {
    let mut out: Vec<(Range<usize>, bool)> = Vec::new();
    let mut push = |part: Range<usize>, speech: bool| {
        if part.is_empty() {
            return;
        }
        let speech = speech && part.len() >= MIN_SPEECH_PART;
        match out.last_mut() {
            Some((last, s)) if *s == speech => last.end = part.end,
            _ => out.push((part, speech)),
        }
    };
    let mut cursor = range.start;
    for gap in without_speech {
        push(cursor..gap.start, true);
        push(gap.clone(), false);
        cursor = gap.end;
    }
    push(cursor..range.end, true);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake classifier over a timeline of (end in seconds, has speech): a
    /// range a third speech or more scores as speech, as the real one does.
    fn scorer(timeline: &'static [(f64, bool)]) -> impl FnMut(Range<usize>) -> Result<f32> {
        move |r: Range<usize>| {
            let mut start = 0;
            let mut speech = 0;
            for &(end, yes) in timeline {
                let end = at(end);
                let overlap = end.min(r.end).saturating_sub(start.max(r.start));
                if yes {
                    speech += overlap;
                }
                start = end;
            }
            Ok(if speech * 3 >= r.len() { 0.8 } else { 0.02 })
        }
    }

    fn at(seconds: f64) -> usize {
        (seconds * SR as f64) as usize
    }

    fn secs(r: &Range<usize>) -> (f64, f64) {
        (r.start as f64 / SR as f64, r.end as f64 / SR as f64)
    }

    #[test]
    fn should_join_a_short_remainder_to_the_last_window() {
        // Act
        let w = windows(12 * SR);

        // Assert: 0–5 and 5–12, not a 2 s scrap.
        assert_eq!(w.iter().map(secs).collect::<Vec<_>>(), vec![(0.0, 5.0), (5.0, 12.0)]);
    }

    #[test]
    fn should_find_the_music_when_it_opens_a_recording() {
        // Arrange
        let mut map = SpeechMap::new(60 * SR, scorer(&[(30.0, false), (60.0, true)]));

        // Act
        let gaps = map.without_speech(0..60 * SR).unwrap();

        // Assert: half a second is left before the speech, for Whisper to settle.
        assert_eq!(gaps.iter().map(secs).collect::<Vec<_>>(), vec![(0.0, 29.5)]);
    }

    #[test]
    fn should_leave_a_stretch_shorter_than_ten_seconds() {
        // Arrange: a 5 s stinger between two passages of speech.
        let mut map = SpeechMap::new(40 * SR, scorer(&[(15.0, true), (20.0, false), (40.0, true)]));

        // Act
        let gaps = map.without_speech(0..40 * SR).unwrap();

        // Assert
        assert!(gaps.is_empty());
    }

    #[test]
    fn should_measure_a_stretch_whole_when_it_crosses_two_pieces() {
        // Arrange: music from 50 to 65 s, pieces cut at 60 s.
        let mut map = SpeechMap::new(120 * SR, scorer(&[(50.0, true), (65.0, false), (120.0, true)]));

        // Act
        let first = map.without_speech(0..60 * SR).unwrap();
        let second = map.without_speech(60 * SR..120 * SR).unwrap();

        // Assert: about 10 s and 5 s on each side, 15 s in all.
        assert_eq!(first.iter().map(secs).collect::<Vec<_>>(), vec![(50.5, 60.0)]);
        assert_eq!(second.iter().map(secs).collect::<Vec<_>>(), vec![(60.0, 64.5)]);
    }

    #[test]
    fn should_reach_back_into_a_window_that_music_starts_halfway() {
        // Arrange: the window 50–55 s is half speech, so it counts as speech.
        let mut map = SpeechMap::new(120 * SR, scorer(&[(52.5, true), (80.0, false), (120.0, true)]));

        // Act
        let gaps = map.without_speech(0..120 * SR).unwrap();

        // Assert: from 52.5 s, plus the half-second margin on each side.
        assert_eq!(gaps.iter().map(secs).collect::<Vec<_>>(), vec![(53.0, 79.5)]);
    }

    #[test]
    fn should_give_a_piece_its_share_when_the_stretch_reaches_back_into_it() {
        // Arrange: the piece ends at 54 s, inside the window the stretch reaches back into.
        let mut map = SpeechMap::new(120 * SR, scorer(&[(52.5, true), (80.0, false), (120.0, true)]));

        // Act
        let gaps = map.without_speech(0..54 * SR).unwrap();

        // Assert
        assert_eq!(gaps.iter().map(secs).collect::<Vec<_>>(), vec![(53.0, 54.0)]);
    }

    #[test]
    fn should_judge_each_window_once_when_pieces_ask_again() {
        // Arrange
        let mut calls = 0;
        let mut map = SpeechMap::new(30 * SR, |_r: Range<usize>| {
            calls += 1;
            Ok(0.02)
        });

        // Act
        map.without_speech(0..15 * SR).unwrap();
        map.without_speech(15 * SR..30 * SR).unwrap();
        drop(map);

        // Assert
        assert_eq!(calls, 6);
    }

    #[test]
    fn should_alternate_speech_and_gaps_when_partitioning_a_piece() {
        // Act
        let gap = 10 * SR..25 * SR;
        let parts = partition(0..60 * SR, std::slice::from_ref(&gap));

        // Assert
        let shape: Vec<_> = parts.iter().map(|(r, s)| (secs(r), *s)).collect();
        assert_eq!(shape, vec![((0.0, 10.0), true), ((10.0, 25.0), false), ((25.0, 60.0), true)]);
    }

    #[test]
    fn should_fold_a_scrap_of_speech_into_the_gaps_around_it() {
        // Arrange: half a second left between two stretches of music.
        let gaps = [0..20 * SR, 20 * SR + SR / 2..40 * SR];

        // Act
        let parts = partition(0..40 * SR, &gaps);

        // Assert
        assert_eq!(parts, vec![(0..40 * SR, false)]);
    }
}
