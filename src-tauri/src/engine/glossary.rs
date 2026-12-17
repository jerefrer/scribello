//! Glossary-driven spelling correction, ported from the benchmark (`benchmark/terms.py`,
//! `normalize.py`, `build_glossary.py`).
//!
//! A word (or a run of up to three words, for terms Whisper split) is replaced when its
//! transliteration-tolerant key is close enough to a glossary term's key. Dictionary words
//! are never rewritten on a fuzzy match, and a multi-word run must contain a non-dictionary
//! word, so ordinary text is left alone. The thresholds were validated by the benchmark.

use std::collections::{HashMap, HashSet};

use strsim::normalized_levenshtein;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

use super::types::Word;

/// NFD-decompose and drop combining marks.
fn strip(t: &str) -> String {
    t.nfd().filter(|c| !is_combining_mark(*c)).collect()
}

/// Transliteration-tolerant identity: Śāntideva == Shantideva, Cittamātra == Chittamatra.
pub fn key(t: &str) -> String {
    let k = strip(t).to_lowercase().replace("sh", "s").replace("ch", "c");
    // Equivalent of re.sub(r"(.)\1", r"\1", k): non-overlapping pairs, left to right.
    let chars: Vec<char> = k.chars().collect();
    let mut out = String::with_capacity(k.len());
    let mut i = 0;
    while i < chars.len() {
        out.push(chars[i]);
        if i + 1 < chars.len() && chars[i] == chars[i + 1] {
            i += 2;
        } else {
            i += 1;
        }
    }
    if out.ends_with('s') {
        out.pop();
    }
    out
}

/// Plain-ASCII spelling of a diacritic term (what Whisper is prompted with).
pub fn ascii_form(t: &str) -> String {
    if t.is_ascii() {
        return t.to_string();
    }
    let nfd: Vec<char> = t.nfd().collect();
    let mut out = String::with_capacity(t.len());
    for (i, &ch) in nfd.iter().enumerate() {
        if is_combining_mark(ch) {
            continue;
        }
        let next = nfd.get(i + 1).copied();
        let lower_is = |c: char, want: char| c.to_lowercase().next() == Some(want);
        if lower_is(ch, 's') && matches!(next, Some('\u{0301}') | Some('\u{0323}')) {
            out.push_str(if ch.is_uppercase() { "Sh" } else { "sh" });
        } else if lower_is(ch, 'c') && !next.is_some_and(|n| lower_is(n, 'h')) {
            out.push_str(if ch.is_uppercase() { "Ch" } else { "ch" });
        } else {
            out.push(ch);
        }
    }
    out
}

/// Lowercase word set used to protect ordinary words from rewrites.
#[derive(Clone, Debug, Default)]
pub struct Dictionary {
    words: HashSet<String>,
}

impl Dictionary {
    pub fn from_words<I: IntoIterator<Item = S>, S: AsRef<str>>(words: I) -> Self {
        Self {
            words: words
                .into_iter()
                .map(|w| w.as_ref().trim().to_lowercase())
                .filter(|w| !w.is_empty())
                .collect(),
        }
    }

    /// Python `in_dict`: the word, or the word minus trailing "s" characters, or minus "es".
    pub fn contains(&self, w: &str) -> bool {
        let w = w.to_lowercase();
        if self.words.contains(&w) || self.words.contains(w.trim_end_matches('s')) {
            return true;
        }
        w.strip_suffix("es").is_some_and(|stem| self.words.contains(stem))
    }
}

/// Build a dictionary from the contents of word-list files (one word per line).
pub fn dictionary_from_lists(lists: &[&str]) -> Dictionary {
    Dictionary::from_words(lists.iter().flat_map(|l| l.lines()))
}

/// Python `\w`: Unicode alphanumeric or underscore.
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Split a token into (prefix, core, suffix) around its non-word edges. A possessive
/// "'s" goes to the suffix, so "Mahayana's" has the core "Mahayana".
fn split_affix(t: &str) -> (&str, &str, &str) {
    let core_start = t.find(is_word_char).unwrap_or(t.len());
    let mut core_end = t.rfind(is_word_char).map_or(core_start, |p| {
        p + t[p..].chars().next().map_or(0, char::len_utf8)
    });
    for possessive in ["'s", "’s", "'S", "’S"] {
        if t[core_start..core_end].ends_with(possessive) && core_end - possessive.len() > core_start {
            core_end -= possessive.len();
            break;
        }
    }
    (&t[..core_start], &t[core_start..core_end], &t[core_end..])
}

fn is_alpha(s: &str) -> bool {
    !s.is_empty() && s.chars().all(char::is_alphabetic)
}

/// Carry the heard word's plural and sentence capital onto the canonical form.
pub fn inflect(term: &str, heard: &str) -> String {
    let mut term = term.to_string();
    let heard_lower = heard.to_lowercase();
    let plural_heard = heard_lower.ends_with('s') && !heard_lower.ends_with("ss");
    if plural_heard && !term.ends_with('s') {
        term.push('s');
    }
    if !plural_heard && term.ends_with('s') && !key(heard).ends_with('s') {
        term.pop();
    }
    let heard_cap = heard.chars().next().is_some_and(char::is_uppercase);
    if heard_cap {
        if let Some(first) = term.chars().next() {
            if first.is_lowercase() {
                let upper: String = first.to_uppercase().collect();
                term = format!("{upper}{}", &term[first.len_utf8()..]);
            }
        }
    }
    term
}

pub struct Normalizer {
    terms: HashMap<String, String>,
    dictionary: Dictionary,
}

impl Normalizer {
    /// Empty lines are ignored; a later term with the same key overwrites an earlier one.
    pub fn new(terms: &[String], dictionary: Dictionary) -> Self {
        let mut map = HashMap::new();
        for t in terms {
            let t = t.trim();
            if !t.is_empty() {
                map.insert(key(t), t.to_string());
            }
        }
        Self { terms: map, dictionary }
    }

    /// Glossary term whose key matches `k`, if close enough for its length.
    pub fn best_term(&self, k: &str) -> Option<&str> {
        if let Some(t) = self.terms.get(k) {
            return Some(t);
        }
        let len = k.chars().count();
        if len < 6 {
            return None; // short words: exact key only
        }
        let floor = if len < 9 { 0.88 } else { 0.82 };
        // Highest score; ties go to the larger key, like Python's max over (score, key).
        let mut best: Option<(f64, &String)> = None;
        for t in self.terms.keys() {
            let score = normalized_levenshtein(k, t);
            let better = match best {
                None => true,
                Some((bs, bk)) => score > bs || (score == bs && t > bk),
            };
            if better {
                best = Some((score, t));
            }
        }
        match best {
            Some((score, t)) if score >= floor => self.terms.get(t).map(String::as_str),
            _ => None,
        }
    }

    /// Normalise a transcript, word-list version of the benchmark's `normalize_text`.
    pub fn normalize_words(&self, words: Vec<Word>) -> Vec<Word> {
        let mut out = Vec::with_capacity(words.len());
        let mut i = 0;
        while i < words.len() {
            match self.try_run(&words[i..]) {
                Some((word, n)) => {
                    out.push(word);
                    i += n;
                }
                None => {
                    out.push(self.try_compound(&words[i]).unwrap_or_else(|| words[i].clone()));
                    i += 1;
                }
            }
        }
        out
    }

    /// A hyphenated compound ("Mahayana-based", "non-Hinayana") has each piece
    /// checked as a word of its own.
    fn try_compound(&self, word: &Word) -> Option<Word> {
        let (prefix, core, suffix) = split_affix(&word.text);
        if !core.contains('-') {
            return None;
        }
        let mut changed = false;
        let pieces: Vec<String> = core
            .split('-')
            .map(|piece| match self.single(piece) {
                Some(new) => {
                    changed = true;
                    new
                }
                None => piece.to_string(),
            })
            .collect();
        changed.then(|| Word {
            text: format!("{prefix}{}{suffix}", pieces.join("-")),
            heard: word.heard.clone().or_else(|| Some(core.to_string())),
            ..word.clone()
        })
    }

    /// Canonical spelling of one word, or `None` when it is not a glossary term or
    /// is already spelled canonically. Same rules as a one-word run in `try_run`.
    fn single(&self, core: &str) -> Option<String> {
        if !is_alpha(core) || (self.dictionary.contains(core) && !self.terms.contains_key(&key(core))) {
            return None;
        }
        let new = inflect(self.best_term(&key(core))?, core);
        (new != core).then_some(new)
    }

    /// Try runs of 3, 2, then 1 words at the head of `rest`.
    fn try_run(&self, rest: &[Word]) -> Option<(Word, usize)> {
        for n in [3usize, 2, 1] {
            if rest.len() < n {
                continue;
            }
            let run = &rest[..n];
            let parts: Vec<(&str, &str, &str)> = run.iter().map(|w| split_affix(&w.text)).collect();
            if !parts.iter().all(|p| is_alpha(p.1)) {
                continue;
            }
            let cores: Vec<&str> = parts.iter().map(|p| p.1).collect();
            // Dictionary words are rewritten only on an exact key match: English
            // dictionaries carry samsara, nirvana, Mahayana in plain spelling.
            if n == 1 && self.dictionary.contains(cores[0]) && !self.terms.contains_key(&key(cores[0])) {
                continue;
            }
            // A split term is rejoined only from substantial pieces: letting a run
            // take in "of" or "is" would delete the neighbouring word.
            if n > 1
                && (cores.iter().all(|c| self.dictionary.contains(c))
                    || cores.iter().any(|c| c.chars().count() < 4))
            {
                continue;
            }
            // Punctuation inside the run (after a non-last word, before a non-first one) blocks it.
            if n > 1 && parts.iter().enumerate().any(|(j, p)| (j > 0 && !p.0.is_empty()) || (j < n - 1 && !p.2.is_empty())) {
                continue;
            }
            let Some(term) = self.best_term(&key(&cores.concat())) else {
                continue;
            };
            let heard_word = if n > 1 { cores[n - 1] } else { cores[0] };
            let new = inflect(term, heard_word);
            let original = cores.join(" ");
            if n == 1 && new == original {
                return Some((run[0].clone(), 1));
            }
            let first = &run[0];
            let last = &run[n - 1];
            let word = Word {
                text: format!("{}{}{}", parts[0].0, new, parts[n - 1].2),
                start: first.start,
                end: last.end,
                prob: run.iter().map(|w| w.prob).fold(f32::INFINITY, f32::min),
                heard: first.heard.clone().or(Some(original)),
            };
            return Some((word, n));
        }
        None
    }
}

/// build_glossary.fill: keep terms in order (skipping any whose key equals an already kept
/// term's key), each converted by `ascii_form`, joined with ", ", while
/// `count_tokens(" " + joined) <= budget`. Stops at the first term that overflows.
pub fn build_prompt(
    terms_in_priority_order: &[String],
    budget: usize,
    count_tokens: impl Fn(&str) -> usize,
) -> String {
    let mut seen: HashSet<String> = HashSet::new();
    let mut joined = String::new();
    for term in terms_in_priority_order {
        let k = key(term);
        if seen.contains(&k) {
            continue;
        }
        let ascii = ascii_form(term);
        let trial = if joined.is_empty() { ascii } else { format!("{joined}, {ascii}") };
        if count_tokens(&format!(" {trial}")) > budget {
            break;
        }
        seen.insert(k);
        joined = trial;
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(text: &str, start: f64, end: f64) -> Word {
        Word { text: text.into(), start, end, prob: 0.9, heard: None }
    }

    fn norm(terms: &[&str], dict: &[&str]) -> Normalizer {
        let terms: Vec<String> = terms.iter().map(|s| s.to_string()).collect();
        Normalizer::new(&terms, Dictionary::from_words(dict.iter()))
    }

    fn texts(words: &[Word]) -> Vec<&str> {
        words.iter().map(|w| w.text.as_str()).collect()
    }

    #[test]
    fn should_convert_diacritics_to_ascii_when_term_is_not_ascii() {
        assert_eq!(ascii_form("Śāntideva"), "Shantideva");
        assert_eq!(ascii_form("Cittamātra"), "Chittamatra");
        assert_eq!(ascii_form("Prajñāpāramitā"), "Prajnaparamita");
        assert_eq!(ascii_form("puruṣa"), "purusha");
        assert_eq!(ascii_form("Rinpoche"), "Rinpoche");
    }

    #[test]
    fn should_give_same_key_when_spellings_differ_by_transliteration() {
        assert_eq!(key("Śāntideva"), key("Shantideva"));
        assert_eq!(key("Cittamātrins"), key("Chittamatrin"));
    }

    #[test]
    fn should_collapse_only_pairs_when_a_letter_repeats_three_times() {
        assert_eq!(key("aaa"), "aa");
        assert_eq!(key("aaaa"), "aa");
    }

    #[test]
    fn should_rewrite_dictionary_word_when_key_matches_exactly() {
        let n = norm(&["saṃsāra"], &["samsara"]);
        let out = n.normalize_words(vec![w("samsara", 0.0, 1.0)]);
        assert_eq!(out[0].text, "saṃsāra");
        assert_eq!(out[0].heard.as_deref(), Some("samsara"));
    }

    #[test]
    fn should_not_rewrite_dictionary_word_when_match_is_only_fuzzy() {
        // "sutras" -> key "sutra" differs from "sutrah"; fuzzy but dictionary word.
        let n = norm(&["Madhyamaka"], &["madhyamak"]);
        let out = n.normalize_words(vec![w("madhyamak", 0.0, 1.0)]);
        assert_eq!(out[0].text, "madhyamak");
        assert!(out[0].heard.is_none());
    }

    #[test]
    fn should_require_exact_key_when_word_is_short() {
        let n = norm(&["Dorje"], &[]);
        // key("dorje") has 5 chars; one substitution would score 0.8 anyway but is refused.
        assert!(n.best_term("dorge").is_none());
        assert_eq!(n.best_term("dorje"), Some("Dorje"));
    }

    #[test]
    fn should_accept_fuzzy_match_when_score_is_at_or_above_floor() {
        // 8-char key, 1 edit: 1 - 1/8 = 0.875 < 0.88 -> rejected.
        let n8 = norm(&["Bodhicit"], &[]);
        assert_eq!(key("Bodhicit").chars().count(), 8);
        assert!(n8.best_term("bodhicix").is_none());
        // 7-char key, 1 edit: 0.857 -> rejected; 9-char key uses the 0.82 floor instead.
        // 9-char key, 1 edit: 1 - 1/9 = 0.889 -> accepted.
        let n9 = norm(&["Bodhicitta"], &[]); // key "bodhicita" -> 9 chars
        assert_eq!(key("Bodhicitta").chars().count(), 9);
        assert_eq!(n9.best_term("bodhicitx"), Some("Bodhicitta"));
    }

    #[test]
    fn should_use_lower_floor_when_key_has_nine_or_more_chars() {
        // 11-char key, 2 edits: 1 - 2/11 = 0.818 < 0.82 -> rejected; 1 edit: 0.909 -> accepted.
        let n = norm(&["Avalokiteshvara"], &[]);
        let k = key("Avalokiteshvara");
        assert!(k.chars().count() >= 11);
        let one_edit = format!("{}x", &k[..k.len() - 1]);
        assert_eq!(n.best_term(&one_edit), Some("Avalokiteshvara"));
        // Many edits: far below the floor.
        assert!(n.best_term("avalonxxxxxx").is_none());
    }

    #[test]
    fn should_rejoin_split_term_when_pieces_are_substantial() {
        let n = norm(&["Śāntideva"], &[]);
        let out = n.normalize_words(vec![w("Shanti", 1.0, 1.5), w("Deva,", 1.5, 2.0)]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].text, "Śāntideva,");
        assert_eq!(out[0].start, 1.0);
        assert_eq!(out[0].end, 2.0);
        assert_eq!(out[0].heard.as_deref(), Some("Shanti Deva"));
    }

    #[test]
    fn should_not_take_short_piece_when_building_a_run() {
        let n = norm(&["Śāntideva"], &[]);
        let out = n.normalize_words(vec![w("of", 0.0, 0.2), w("Shanti", 0.2, 0.6), w("Deva", 0.6, 1.0)]);
        assert_eq!(texts(&out), vec!["of", "Śāntideva"]);
    }

    #[test]
    fn should_not_join_when_punctuation_sits_inside_the_run() {
        let n = norm(&["Śāntideva"], &[]);
        let out = n.normalize_words(vec![w("Shanti,", 0.0, 0.5), w("deva", 0.5, 1.0)]);
        assert_eq!(texts(&out), vec!["Shanti,", "deva"]);
    }

    #[test]
    fn should_carry_plural_when_heard_word_is_plural() {
        let n = norm(&["sūtra"], &[]);
        let out = n.normalize_words(vec![w("sutras", 0.0, 1.0)]);
        assert_eq!(out[0].text, "sūtras");
        assert_eq!(inflect("sūtra", "sutras"), "sūtras");
    }

    #[test]
    fn should_carry_capital_when_heard_word_is_capitalised() {
        let n = norm(&["sūtra"], &[]);
        let out = n.normalize_words(vec![w("Sutra.", 0.0, 1.0)]);
        assert_eq!(out[0].text, "Sūtra.");
    }

    #[test]
    fn should_keep_earliest_heard_form_when_normalising_twice() {
        let n = norm(&["saṃsāra"], &["samsara"]);
        let mut first = w("samsara", 0.0, 1.0);
        first.heard = Some("sam sara".into());
        let out = n.normalize_words(vec![first]);
        assert_eq!(out[0].text, "saṃsāra");
        assert_eq!(out[0].heard.as_deref(), Some("sam sara"));
    }

    #[test]
    fn should_leave_word_unchanged_when_already_canonical() {
        let n = norm(&["saṃsāra"], &[]);
        let out = n.normalize_words(vec![w("saṃsāra,", 0.0, 1.0)]);
        assert_eq!(out[0].text, "saṃsāra,");
        assert!(out[0].heard.is_none());
    }

    #[test]
    fn should_rewrite_term_when_followed_by_possessive() {
        let n = norm(&["Mahāyāna"], &["mahayana"]);
        let out = n.normalize_words(vec![w("Mahayana's", 0.0, 1.0), w("Mahayana’s,", 1.0, 2.0)]);
        assert_eq!(texts(&out), vec!["Mahāyāna's", "Mahāyāna’s,"]);
        assert_eq!(out[0].heard.as_deref(), Some("Mahayana"));
    }

    #[test]
    fn should_rewrite_term_when_part_of_hyphenated_compound() {
        let n = norm(&["Mahāyāna", "Hīnayāna"], &["mahayana", "based", "non"]);
        let out = n.normalize_words(vec![w("Mahayana-based", 0.0, 1.0), w("non-Hinayana.", 1.0, 2.0)]);
        assert_eq!(texts(&out), vec!["Mahāyāna-based", "non-Hīnayāna."]);
        assert_eq!(out[0].heard.as_deref(), Some("Mahayana-based"));
    }

    #[test]
    fn should_leave_hyphenated_word_alone_when_no_piece_is_a_term() {
        let n = norm(&["Mahāyāna"], &["well", "known"]);
        let out = n.normalize_words(vec![w("well-known", 0.0, 1.0)]);
        assert_eq!(out[0].text, "well-known");
        assert!(out[0].heard.is_none());
    }

    #[test]
    fn should_use_minimum_probability_when_run_is_merged() {
        let n = norm(&["Śāntideva"], &[]);
        let mut a = w("Shanti", 0.0, 0.5);
        a.prob = 0.4;
        let out = n.normalize_words(vec![a, w("Deva", 0.5, 1.0)]);
        assert_eq!(out[0].prob, 0.4);
    }

    #[test]
    fn should_match_dictionary_plurals_when_word_ends_in_s_or_es() {
        let d = Dictionary::from_words(["box", "cat"]);
        assert!(d.contains("Cats"));
        assert!(d.contains("boxes"));
        assert!(!d.contains("dog"));
    }

    #[test]
    fn should_load_dictionary_when_given_list_contents() {
        let d = dictionary_from_lists(&["hello\nworld\n", "bonjour\n"]);
        assert!(d.contains("world") && d.contains("bonjour"));
    }

    #[test]
    fn should_dedupe_convert_and_stop_at_budget_when_building_prompt() {
        let terms: Vec<String> = ["Śāntideva", "Shantideva", "Cittamātra", "Rinpoche", "Prajñāpāramitā"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let count = |s: &str| s.chars().count() / 4;
        let full = build_prompt(&terms, 1000, count);
        assert_eq!(full, "Shantideva, Chittamatra, Rinpoche, Prajnaparamita");
        // " Shantideva, Chittamatra" = 24 chars -> 6 tokens; adding ", Rinpoche" -> 34 -> 8.
        let cut = build_prompt(&terms, 7, count);
        assert_eq!(cut, "Shantideva, Chittamatra");
    }
}
