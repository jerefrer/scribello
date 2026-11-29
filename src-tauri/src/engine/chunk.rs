//! Cut a recording into ~60 s pieces at pauses.
//!
//! Each piece is transcribed separately with the glossary prompt, so the prompt
//! guides every minute of audio and a repetition loop cannot outlive its piece.
//! Mirrors `benchmark/cut_chunks.py` (ffmpeg silencedetect at -35 dB, 0.4 s,
//! nearest pause within ±20 s of each mark), with a fallback to the quietest
//! moment when a noisy recording never drops below the threshold.

use std::ops::Range;

use super::audio::SAMPLE_RATE;

const FRAME: usize = (SAMPLE_RATE / 50) as usize; // 20 ms
const TARGET_S: f64 = 60.0;
const SLACK_S: f64 = 20.0;
const SILENCE_DB: f32 = -35.0;
const MIN_SILENCE_FRAMES: usize = 20; // 0.4 s

/// Sample ranges covering `samples` end to end.
pub fn plan(samples: &[f32]) -> Vec<Range<usize>> {
    let db = frame_levels(samples);
    let silences = silences(&db);
    let n_frames = db.len();
    let target = (TARGET_S * 50.0) as usize;
    let slack = (SLACK_S * 50.0) as usize;

    let mut cuts = vec![0usize];
    loop {
        let last = *cuts.last().unwrap();
        // The remainder is short enough to be one piece.
        if n_frames - last <= target + slack {
            break;
        }
        let mark = last + target;
        let (lo, hi) = (mark - slack, (mark + slack).min(n_frames));
        let cut = silences
            .iter()
            .map(|s| (s.start + s.end) / 2)
            .filter(|mid| (lo..hi).contains(mid))
            .min_by_key(|mid| mid.abs_diff(mark))
            .unwrap_or_else(|| quietest(&db, lo, hi));
        cuts.push(cut);
    }
    cuts.push(n_frames);
    cuts.windows(2)
        .map(|w| (w[0] * FRAME)..(w[1] * FRAME).min(samples.len()))
        .filter(|r| !r.is_empty())
        .collect()
}

/// Where to split a piece in two: the quietest moment of its middle third,
/// as a sample offset.
pub fn split_point(samples: &[f32]) -> usize {
    let db = frame_levels(samples);
    let (lo, hi) = (db.len() / 3, db.len() * 2 / 3);
    if hi <= lo {
        return samples.len() / 2;
    }
    (quietest(&db, lo, hi) * FRAME).min(samples.len())
}

fn frame_levels(samples: &[f32]) -> Vec<f32> {
    samples
        .chunks(FRAME)
        .map(|f| {
            let rms = (f.iter().map(|x| x * x).sum::<f32>() / f.len() as f32).sqrt();
            20.0 * rms.max(1e-9).log10()
        })
        .collect()
}

fn silences(db: &[f32]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, &level) in db.iter().chain(std::iter::once(&0.0)).enumerate() {
        match (level < SILENCE_DB, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if i - s >= MIN_SILENCE_FRAMES {
                    out.push(s..i);
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// Centre of the quietest 0.4 s window in `lo..hi`.
fn quietest(db: &[f32], lo: usize, hi: usize) -> usize {
    let w = MIN_SILENCE_FRAMES.min(hi - lo).max(1);
    (lo..=hi - w)
        .min_by(|&a, &b| {
            let sa: f32 = db[a..a + w].iter().sum();
            let sb: f32 = db[b..b + w].iter().sum();
            sa.total_cmp(&sb)
        })
        .map(|s| s + w / 2)
        .unwrap_or(lo)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: usize = SAMPLE_RATE as usize;

    fn tone(seconds: f64) -> Vec<f32> {
        (0..(seconds * SR as f64) as usize).map(|i| 0.3 * (i as f32 * 0.07).sin()).collect()
    }

    #[test]
    fn should_return_one_piece_when_recording_is_short() {
        // Arrange
        let samples = tone(70.0);

        // Act
        let pieces = plan(&samples);

        // Assert
        assert_eq!(pieces, vec![0..samples.len()]);
    }

    #[test]
    fn should_cut_in_the_pause_nearest_the_minute_when_pauses_exist() {
        // Arrange: speech, a 1 s pause at 52–53 s, speech, a pause at 66–67 s, speech.
        let mut samples = tone(52.0);
        samples.extend(vec![0.0; SR]);
        samples.extend(tone(13.0));
        samples.extend(vec![0.0; SR]);
        samples.extend(tone(70.0));

        // Act
        let pieces = plan(&samples);

        // Assert: the cut falls in the 66–67 s pause (6 s from the mark, vs 7.5 s).
        let cut_s = pieces[0].end as f64 / SR as f64;
        assert!((66.0..67.0).contains(&cut_s), "cut at {cut_s}");
        assert_eq!(pieces.last().unwrap().end, samples.len());
    }

    #[test]
    fn should_cut_at_the_quietest_moment_when_there_is_no_silence() {
        // Arrange: continuous tone, slightly softer around 75 s.
        let mut samples = tone(150.0);
        for s in &mut samples[75 * SR..(75 * SR + SR / 2)] {
            *s *= 0.5;
        }

        // Act
        let pieces = plan(&samples);

        // Assert
        let cut_s = pieces[0].end as f64 / SR as f64;
        assert!((74.9..75.6).contains(&cut_s), "cut at {cut_s}");
    }

    #[test]
    fn should_cover_every_sample_exactly_once_when_recording_is_long() {
        // Arrange
        let samples = tone(600.0);

        // Act
        let pieces = plan(&samples);

        // Assert
        assert_eq!(pieces[0].start, 0);
        assert!(pieces.windows(2).all(|w| w[0].end == w[1].start));
        assert_eq!(pieces.last().unwrap().end, samples.len());
        assert!(pieces.iter().all(|p| p.len() <= 80 * SR));
    }

    #[test]
    fn should_split_in_the_pause_when_the_middle_third_has_one() {
        // Arrange: 30 s of sound with a quiet half second at 12 s.
        let mut samples = tone(30.0);
        for s in &mut samples[12 * SR..12 * SR + SR / 2] {
            *s = 0.0;
        }

        // Act
        let at = split_point(&samples) as f64 / SR as f64;

        // Assert
        assert!((12.0..12.5).contains(&at), "split at {at}");
    }
}
