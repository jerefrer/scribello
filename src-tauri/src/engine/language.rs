//! Which language a piece of audio is in, or that Whisper cannot transcribe it.
//!
//! Whisper's language detector answers two questions, each at its own scale.
//!
//! Whether this is speech it can transcribe takes about 30 s: on such windows of
//! an interpreted teaching, Tibetan chanting scored 0.13–0.32 for whatever came
//! first (Chinese, Russian, Urdu…), against 0.82–0.99 for English and French
//! speech. Decoding such audio produces invented sentences ("In the name of the
//! Father…"), so it is left out and marked. On 10 s the answer is noise: a line
//! of chant can score English 0.96 and a real greeting 0.47.
//!
//! Which language it is takes about 10 s: a 30 s window sees one language (20 s
//! of English then 10 s of French scored French 0.87, and decoding it in French
//! translated the English), while 10 s tiles found each change within seconds.

use std::ops::Range;

use anyhow::Result;

use super::audio::SAMPLE_RATE;

/// Below this, a window is not taken for speech in an expected language.
const MIN_CONFIDENCE: f32 = 0.4;
/// From this, a tile overrules the language of its window.
const CLEAR: f32 = 0.75;
/// A window this sure of one language is not cut into tiles: each judgement
/// costs a full Whisper encoder pass, and single-language windows scored
/// 0.98–0.999 while a window of 20 s English then 10 s French scored 0.87.
const SURE: f32 = 0.95;
const MAX_WINDOW_S: usize = 30;
const MAX_TILE_S: usize = 15;

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Speech(String),
    Unrecognized,
}

/// `probs`: every language Whisper knows with its probability. `allowed`: the
/// languages the user expects, or empty for any. With a list, the evidence is
/// the probability of the audio being in one of them at all.
pub fn decide(probs: &[(String, f32)], allowed: &[String]) -> Verdict {
    let candidates = probs.iter().filter(|(l, _)| allowed.is_empty() || allowed.contains(l));
    let Some((best, best_p)) = candidates.clone().max_by(|a, b| a.1.total_cmp(&b.1)) else {
        return Verdict::Unrecognized;
    };
    let confidence = if allowed.is_empty() { *best_p } else { candidates.map(|(_, p)| p).sum() };
    if confidence < MIN_CONFIDENCE {
        Verdict::Unrecognized
    } else {
        Verdict::Speech(best.clone())
    }
}

/// The probability of the likeliest allowed language.
fn top(probs: &[(String, f32)], allowed: &[String]) -> f32 {
    probs
        .iter()
        .filter(|(l, _)| allowed.is_empty() || allowed.contains(l))
        .map(|(_, p)| *p)
        .fold(0.0, f32::max)
}

fn clear_language(probs: &[(String, f32)], allowed: &[String]) -> Option<String> {
    probs
        .iter()
        .find(|(l, p)| *p >= CLEAR && (allowed.is_empty() || allowed.contains(l)))
        .map(|(l, _)| l.clone())
}

fn cut(range: Range<usize>, max_s: usize, split: &impl Fn(Range<usize>) -> usize, out: &mut Vec<Range<usize>>) {
    if range.len() <= max_s * SAMPLE_RATE as usize {
        out.push(range);
        return;
    }
    let mid = split(range.clone()).clamp(range.start + 1, range.end - 1);
    cut(range.start..mid, max_s, split, out);
    cut(mid..range.end, max_s, split, out);
}

fn merge(spans: &mut Vec<(Range<usize>, Verdict)>) {
    spans.dedup_by(|b, a| {
        let same = a.1 == b.1;
        if same {
            a.0.end = b.0.end;
        }
        same
    });
}

/// A window scoring badly in the middle of speech is not worth a hole in the
/// text, and one tile does not make an interpreter's turn.
fn overruled(before: &Verdict, run: &(Range<usize>, Verdict), after: &Verdict) -> Option<Verdict> {
    let seconds = run.0.len() / SAMPLE_RATE as usize;
    match (before, &run.1, after) {
        (Verdict::Speech(_), Verdict::Unrecognized, Verdict::Speech(_)) if seconds <= MAX_WINDOW_S => Some(before.clone()),
        (Verdict::Speech(a), Verdict::Speech(_), Verdict::Speech(b)) if a == b && seconds <= MAX_TILE_S => Some(before.clone()),
        _ => None,
    }
}

/// Cut `range` into spans of one verdict each. `judge` gives the language
/// probabilities of up to 30 s of audio, `split` where to cut a range in two.
pub fn spans(
    range: Range<usize>,
    allowed: &[String],
    judge: &mut impl FnMut(Range<usize>) -> Result<Vec<(String, f32)>>,
    split: &impl Fn(Range<usize>) -> usize,
) -> Result<Vec<(Range<usize>, Verdict)>> {
    let mut windows = Vec::new();
    cut(range, MAX_WINDOW_S, split, &mut windows);
    let mut out = Vec::new();
    for window in windows {
        let probs = judge(window.clone())?;
        let Verdict::Speech(language) = decide(&probs, allowed) else {
            out.push((window, Verdict::Unrecognized));
            continue;
        };
        // Tiles only tell expected languages apart: with one, or with a
        // window already sure of its language, there is nothing to settle.
        if allowed.len() == 1 || top(&probs, allowed) >= SURE {
            out.push((window, Verdict::Speech(language)));
            continue;
        }
        let mut tiles = Vec::new();
        cut(window, MAX_TILE_S, split, &mut tiles);
        for tile in tiles {
            let clear = clear_language(&judge(tile.clone())?, allowed);
            out.push((tile, Verdict::Speech(clear.unwrap_or_else(|| language.clone()))));
        }
    }
    merge(&mut out);
    for i in 1..out.len().saturating_sub(1) {
        if let Some(verdict) = overruled(&out[i - 1].1, &out[i], &out[i + 1].1) {
            out[i].1 = verdict;
        }
    }
    merge(&mut out);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probs(pairs: &[(&str, f32)]) -> Vec<(String, f32)> {
        pairs.iter().map(|(l, p)| (l.to_string(), *p)).collect()
    }

    fn langs(codes: &[&str]) -> Vec<String> {
        codes.iter().map(|c| c.to_string()).collect()
    }

    #[test]
    fn should_pick_the_likeliest_allowed_language_when_speech_is_clear() {
        // Arrange
        let p = probs(&[("fr", 0.95), ("en", 0.03), ("it", 0.02)]);

        // Act
        let v = decide(&p, &langs(&["en", "fr"]));

        // Assert
        assert_eq!(v, Verdict::Speech("fr".into()));
    }

    #[test]
    fn should_mark_unrecognized_when_no_language_stands_out() {
        // Arrange: chanting, as measured (Chinese first at 0.26).
        let p = probs(&[("zh", 0.26), ("ru", 0.15), ("en", 0.12), ("fr", 0.05), ("bo", 0.04)]);

        // Act
        let any = decide(&p, &[]);
        let en_fr = decide(&p, &langs(&["en", "fr"]));

        // Assert
        assert_eq!(any, Verdict::Unrecognized);
        assert_eq!(en_fr, Verdict::Unrecognized);
    }

    #[test]
    fn should_count_all_allowed_languages_when_a_piece_mixes_them() {
        // Arrange: a window half English, half French.
        let p = probs(&[("en", 0.35), ("fr", 0.30), ("de", 0.10)]);

        // Act
        let v = decide(&p, &langs(&["en", "fr"]));

        // Assert
        assert_eq!(v, Verdict::Speech("en".into()));
    }

    #[test]
    fn should_mark_unrecognized_when_clear_speech_is_in_another_language() {
        // Arrange
        let p = probs(&[("es", 0.92), ("en", 0.03)]);

        // Act
        let v = decide(&p, &langs(&["en"]));

        // Assert
        assert_eq!(v, Verdict::Unrecognized);
    }

    const S: usize = SAMPLE_RATE as usize;

    /// A fake detector over a timeline of (end in seconds, language) segments,
    /// "chant" meaning no language: a tile scores each language by its share.
    fn judge_from(timeline: &'static [(usize, &'static str)]) -> impl FnMut(Range<usize>) -> Result<Vec<(String, f32)>> {
        move |r: Range<usize>| {
            let mut start = 0;
            let mut shares: Vec<(String, f32)> = Vec::new();
            for &(end, lang) in timeline {
                let end = end * S;
                let overlap = end.min(r.end).saturating_sub(start.max(r.start)) as f32 / r.len() as f32;
                start = end;
                if lang == "chant" {
                    shares.push(("zh".into(), overlap * 0.25));
                    shares.push(("ru".into(), overlap * 0.25));
                } else {
                    shares.push((lang.into(), overlap * 0.95));
                }
            }
            Ok(shares)
        }
    }

    fn halves(r: Range<usize>) -> usize {
        (r.start + r.end) / 2
    }

    fn run(timeline: &'static [(usize, &'static str)], seconds: usize) -> Vec<(Range<usize>, Verdict)> {
        spans(0..seconds * S, &langs(&["en", "fr"]), &mut judge_from(timeline), &halves).unwrap()
    }

    fn speech(lang: &str) -> Verdict {
        Verdict::Speech(lang.into())
    }

    #[test]
    fn should_keep_a_piece_whole_when_one_language_holds_it() {
        // Act
        let out = run(&[(60, "en")], 60);

        // Assert
        assert_eq!(out, vec![(0..60 * S, speech("en"))]);
    }

    #[test]
    fn should_split_at_the_change_when_an_interpreter_takes_over_inside_a_window() {
        // Act
        let out = run(&[(15, "en"), (30, "fr")], 30);

        // Assert
        assert_eq!(out, vec![(0..15 * S, speech("en")), (15 * S..30 * S, speech("fr"))]);
    }

    #[test]
    fn should_use_the_language_of_the_window_when_a_tile_is_unsure() {
        // Arrange: the first tile is half chant, too unsure to name a language.
        let timeline = &[(8, "chant"), (30, "en")];

        // Act
        let out = run(timeline, 30);

        // Assert
        assert_eq!(out, vec![(0..30 * S, speech("en"))]);
    }

    #[test]
    fn should_isolate_the_chant_when_speech_follows_it() {
        // Act
        let out = run(&[(30, "chant"), (60, "en")], 60);

        // Assert
        assert_eq!(out, vec![(0..30 * S, Verdict::Unrecognized), (30 * S..60 * S, speech("en"))]);
    }

    #[test]
    fn should_not_leave_a_hole_when_one_window_of_speech_scores_badly() {
        // Arrange: windows fall every 18–19 s; 56..75 is one of them.
        let timeline = &[(56, "en"), (75, "chant"), (150, "en")];

        // Act
        let out = run(timeline, 150);

        // Assert
        assert_eq!(out, vec![(0..150 * S, speech("en"))]);
    }

    #[test]
    fn should_ignore_a_lone_tile_of_another_language_when_both_sides_agree() {
        // Arrange: 65..75 is one tile.
        let timeline = &[(65, "en"), (75, "fr"), (150, "en")];

        // Act
        let out = run(timeline, 150);

        // Assert
        assert_eq!(out, vec![(0..150 * S, speech("en"))]);
    }

    #[test]
    fn should_not_cut_a_window_into_tiles_when_its_language_is_clear() {
        // Arrange: one language from start to end; the fake scores it 0.95.
        let mut calls = 0;
        let mut judge = judge_from(&[(60, "en")]);
        let mut counting = |r: Range<usize>| {
            calls += 1;
            judge(r)
        };

        // Act
        spans(0..60 * S, &langs(&["en", "fr"]), &mut counting, &halves).unwrap();

        // Assert: one judgement per 30 s window, none per tile.
        assert_eq!(calls, 2);
    }

    #[test]
    fn should_judge_whole_windows_only_when_one_language_is_expected() {
        // Arrange: English throughout, scored 0.855, below the bar that
        // spares a window its tiles, so only the single-language rule can.
        let mut calls = 0;
        let mut judge = judge_from(&[(60, "en")]);
        let mut counting = |r: Range<usize>| {
            calls += 1;
            judge(r).map(|v| v.into_iter().map(|(l, p)| (l, p * 0.9)).collect())
        };

        // Act
        let out = spans(0..60 * S, &langs(&["en"]), &mut counting, &halves).unwrap();

        // Assert: two windows, no tiles, and the language kept.
        assert_eq!((calls, out), (2, vec![(0..60 * S, speech("en"))]));
    }

    #[test]
    fn should_detect_any_language_when_none_is_chosen() {
        // Arrange
        let p = probs(&[("es", 0.92), ("en", 0.03)]);

        // Act
        let v = decide(&p, &[]);

        // Assert
        assert_eq!(v, Verdict::Speech("es".into()));
    }
}
