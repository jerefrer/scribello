//! Detect Whisper's repetition loops ("and then, and then, and then, …").
//!
//! A loop is a phrase repeated back to back: a short phrase (under 8 words)
//! at least three times and over at least 12 words in total, or a longer one
//! at least twice. Genuine speech ("very, very, very good") stays under that
//! bar; people do not repeat a whole sentence verbatim twice in a row.

use std::ops::Range;

use super::types::Word;

const MAX_PHRASE: usize = 60;
const LONG_PHRASE: usize = 8;
const MIN_REPEATS: usize = 3;
const MIN_LOOP_WORDS: usize = 12;

fn is_loop(n: usize, reps: usize) -> bool {
    if n >= LONG_PHRASE { reps >= 2 } else { reps >= MIN_REPEATS && reps * n >= MIN_LOOP_WORDS }
}

fn norm(w: &Word) -> String {
    w.text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Ranges of words that only repeat what precedes them (the first occurrence
/// of each looping phrase is not included). Ranges are disjoint and ordered.
pub fn find_loops(words: &[Word]) -> Vec<Range<usize>> {
    let keys: Vec<String> = words.iter().map(norm).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < keys.len() {
        let mut found = None;
        for n in 1..=MAX_PHRASE {
            if i + n * 2 > keys.len() {
                break;
            }
            let mut reps = 1;
            while i + (reps + 1) * n <= keys.len() && keys[i + reps * n..i + (reps + 1) * n] == keys[i..i + n] {
                reps += 1;
            }
            if is_loop(n, reps) {
                found = Some((n, reps));
                break;
            }
        }
        match found {
            Some((n, reps)) => {
                out.push(i + n..i + reps * n);
                i += reps * n;
            }
            None => i += 1,
        }
    }
    out
}

/// Number of words caught in loops; 0 means the text is clean.
pub fn loop_words(words: &[Word]) -> usize {
    find_loops(words).iter().map(|r| r.len()).sum()
}

/// Keep one occurrence of each looping phrase. Used only when a retry still loops.
pub fn collapse(words: Vec<Word>) -> Vec<Word> {
    let loops = find_loops(&words);
    if loops.is_empty() {
        return words;
    }
    words
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !loops.iter().any(|r| r.contains(i)))
        .map(|(_, w)| w)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<Word> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, t)| Word { text: t.into(), start: i as f64, end: i as f64 + 0.5, prob: 1.0, heard: None })
            .collect()
    }

    #[test]
    fn should_find_nothing_when_speech_repeats_a_word_for_emphasis() {
        // Arrange
        let w = words("this is very, very, very important for us");

        // Act
        let loops = find_loops(&w);

        // Assert
        assert!(loops.is_empty());
    }

    #[test]
    fn should_find_the_loop_when_a_phrase_repeats_many_times() {
        // Arrange
        let w = words("so we say and then we go. And then we go. and then we go and then we go and then we go, fine");

        // Act
        let loops = find_loops(&w);

        // Assert: the first "and then we go" is kept, the four repeats are flagged.
        assert_eq!(loops, vec![7..23]);
    }

    #[test]
    fn should_find_the_loop_when_a_long_sentence_repeats_twice() {
        // Arrange
        let sentence = "so I would like to ask how can this be refuted from that point of view.";
        let w = words(&format!("Well {sentence} {sentence} Thank you"));

        // Act
        let loops = find_loops(&w);

        // Assert: 16-word sentence, the second copy is flagged.
        assert_eq!(loops, vec![17..33]);
    }

    #[test]
    fn should_find_nothing_when_a_short_phrase_repeats_twice() {
        // Arrange
        let w = words("thank you, thank you everyone");

        // Act
        let loops = find_loops(&w);

        // Assert
        assert!(loops.is_empty());
    }

    #[test]
    fn should_keep_one_occurrence_when_collapsing() {
        // Arrange
        let w = words("start the the the the the the the the the the the the the end");

        // Act
        let out = collapse(w);

        // Assert
        let text: Vec<_> = out.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(text, vec!["start", "the", "end"]);
    }
}
