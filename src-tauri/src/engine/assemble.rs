//! Turn a flat word list and speaker turns into paragraphs.

use serde::{Deserialize, Serialize};

use super::diarize::Turn;
use super::types::Word;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Paragraph {
    pub speaker: u32,
    pub start: f64,
    pub words: Vec<Word>,
}

/// A pause this long after a sentence starts a new paragraph.
const PAUSE_BREAK_S: f64 = 1.5;
/// A paragraph this long breaks at the next sentence end even without a pause.
const LONG_PARAGRAPH: usize = 120;
/// Speakers change only between sentences; a sentence without punctuation
/// is cut after this many words or at a pause this long.
const MAX_SENTENCE_WORDS: usize = 30;
const SENTENCE_PAUSE_S: f64 = 1.0;

/// One speaker per sentence: the one whose turns overlap the sentence's
/// words the longest. Diarization boundaries are imprecise by a few hundred
/// milliseconds, and per-word assignment cut sentences between two voices.
pub fn speakers_for(words: &[Word], turns: &[Turn]) -> Vec<u32> {
    if turns.is_empty() {
        return vec![0; words.len()];
    }
    let mut out: Vec<u32> = Vec::with_capacity(words.len());
    for range in sentences(words) {
        let mut tally: Vec<(u32, f64)> = Vec::new();
        let mut add = |speaker: u32, weight: f64| match tally.iter_mut().find(|(s, _)| *s == speaker) {
            Some(entry) => entry.1 += weight,
            None => tally.push((speaker, weight)),
        };
        for w in &words[range.clone()] {
            let (a, b) = (w.start, w.end.max(w.start + 0.01));
            let mut overlapped = false;
            for t in turns {
                let overlap = t.end.min(b) - t.start.max(a);
                if overlap > 0.0 {
                    add(t.speaker, overlap);
                    overlapped = true;
                }
            }
            if !overlapped {
                // In a gap between turns: a light vote for the nearest turn within a second.
                if let Some(t) = turns
                    .iter()
                    .map(|t| ((t.start - b).max(a - t.end), t))
                    .filter(|(d, _)| *d < 1.0)
                    .min_by(|x, y| x.0.total_cmp(&y.0))
                    .map(|(_, t)| t)
                {
                    add(t.speaker, 0.01);
                }
            }
        }
        let speaker = tally
            .iter()
            .max_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(s, _)| *s)
            .or_else(|| out.last().copied())
            .unwrap_or(turns[0].speaker);
        out.extend(std::iter::repeat_n(speaker, range.len()));
    }
    out
}

fn sentences(words: &[Word]) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut start = 0;
    for i in 0..words.len() {
        let last = i + 1 == words.len();
        let pause = !last && words[i + 1].start - words[i].end >= SENTENCE_PAUSE_S;
        if last || ends_sentence(&words[i].text) || pause || i + 1 - start >= MAX_SENTENCE_WORDS {
            out.push(start..i + 1);
            start = i + 1;
        }
    }
    out
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end_matches(['"', '\'', ')', '»', '”', '’']).ends_with(['.', '?', '!', '…'])
}

pub fn paragraphs(words: Vec<Word>, turns: &[Turn]) -> Vec<Paragraph> {
    let speakers = speakers_for(&words, turns);
    let mut out: Vec<Paragraph> = Vec::new();
    let mut prev: Option<(f64, bool)> = None; // (end time, ended a sentence)
    for (w, speaker) in words.into_iter().zip(speakers) {
        let new_paragraph = match (out.last(), prev) {
            (None, _) | (_, None) => true,
            (Some(p), Some((prev_end, sentence))) => {
                p.speaker != speaker
                    || (sentence && (w.start - prev_end >= PAUSE_BREAK_S || p.words.len() >= LONG_PARAGRAPH))
            }
        };
        prev = Some((w.end, ends_sentence(&w.text)));
        if new_paragraph {
            out.push(Paragraph { speaker, start: w.start, words: vec![w] });
        } else {
            out.last_mut().unwrap().words.push(w);
        }
    }
    renumber(&mut out);
    out
}

/// Speakers numbered by first appearance: the first voice heard is speaker 0.
fn renumber(paragraphs: &mut [Paragraph]) {
    let mut order: Vec<u32> = Vec::new();
    for p in paragraphs.iter() {
        if !order.contains(&p.speaker) {
            order.push(p.speaker);
        }
    }
    for p in paragraphs.iter_mut() {
        p.speaker = order.iter().position(|s| *s == p.speaker).unwrap() as u32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, start: f64) -> Word {
        Word { text: text.into(), start, end: start + 0.4, prob: 1.0, heard: None }
    }

    fn turn(start: f64, end: f64, speaker: u32) -> Turn {
        Turn { start, end, speaker }
    }

    #[test]
    fn should_split_paragraphs_when_the_speaker_changes() {
        // Arrange
        let words = vec![word("Hello.", 0.0), word("Yes", 1.0), word("indeed.", 1.5)];
        let turns = vec![turn(0.0, 0.8, 5), turn(0.9, 2.0, 2)];

        // Act
        let ps = paragraphs(words, &turns);

        // Assert: two paragraphs, speakers renumbered by first appearance.
        assert_eq!(ps.len(), 2);
        assert_eq!((ps[0].speaker, ps[1].speaker), (0, 1));
        assert_eq!(ps[1].words.len(), 2);
    }

    #[test]
    fn should_give_a_whole_sentence_to_its_main_speaker_when_a_turn_ends_inside_it() {
        // Arrange: the turn boundary falls on the sentence's last word.
        let words = vec![word("This", 0.0), word("is", 0.5), word("one", 1.0), word("sentence.", 1.5), word("Next.", 2.0)];
        let turns = vec![turn(0.0, 1.6, 0), turn(1.6, 3.0, 1)];

        // Act
        let speakers = speakers_for(&words, &turns);

        // Assert
        assert_eq!(speakers, vec![0, 0, 0, 0, 1]);
    }

    #[test]
    fn should_break_after_a_sentence_followed_by_a_long_pause() {
        // Arrange
        let words = vec![word("One.", 0.0), word("Two", 3.0), word("three", 3.5), word("four", 6.0)];

        // Act
        let ps = paragraphs(words, &[]);

        // Assert: the pause after "One." breaks; the pause after "three" (no full stop) does not.
        assert_eq!(ps.iter().map(|p| p.words.len()).collect::<Vec<_>>(), vec![1, 3]);
    }

    #[test]
    fn should_use_the_nearest_turn_when_a_word_falls_in_a_gap() {
        // Arrange
        let words = vec![word("a.", 0.0), word("b", 5.1)];
        let turns = vec![turn(0.0, 0.5, 0), turn(5.8, 9.0, 1)];

        // Act
        let speakers = speakers_for(&words, &turns);

        // Assert
        assert_eq!(speakers, vec![0, 1]);
    }
}
