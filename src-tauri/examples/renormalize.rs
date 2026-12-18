//! Re-run glossary normalisation on a transcript printed by the `transcribe`
//! example, without decoding the audio again: each corrected word carries what
//! Whisper heard in brackets ("Mahāyāna,[Mahayana]"), which restores the raw text.
//! cargo run --release --example renormalize -- <glossary.txt> <transcript.txt> [language]

use std::path::PathBuf;

use scribello_lib::engine::glossary::{dictionary_from_lists, Normalizer};
use scribello_lib::engine::types::Word;

/// Tokens of a printed line: a bracketed heard form may contain spaces.
fn tokens(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_brackets = false;
    for c in line.chars() {
        match c {
            '[' => {
                in_brackets = true;
                current.push(c);
            }
            ']' => {
                in_brackets = false;
                current.push(c);
            }
            c if c.is_whitespace() && !in_brackets => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// The words Whisper produced for one printed token.
fn raw_words(token: &str) -> Vec<String> {
    let Some(open) = token.find('[').filter(|_| token.ends_with(']')) else {
        return vec![token.to_string()];
    };
    let text = &token[..open];
    let heard = &token[open + 1..token.len() - 1];
    let edge = |c: char| !c.is_alphanumeric();
    let prefix: String = text.chars().take_while(|c| edge(*c)).collect();
    let mut suffix: String = {
        let rev: String = text.chars().rev().take_while(|c| edge(*c)).collect();
        rev.chars().rev().collect()
    };
    // A possessive is kept outside the heard core ("Candrakīrti's[Chandrakirti]").
    let before_suffix = &text[..text.len() - suffix.len()];
    for possessive in ["'s", "’s", "'S", "’S"] {
        if before_suffix.ends_with(possessive) {
            suffix = format!("{possessive}{suffix}");
            break;
        }
    }
    let mut words: Vec<String> = heard.split_whitespace().map(String::from).collect();
    if let Some(first) = words.first_mut() {
        *first = format!("{prefix}{first}");
    }
    if let Some(last) = words.last_mut() {
        last.push_str(&suffix);
    }
    words
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let glossary: Vec<String> =
        std::fs::read_to_string(&args[1])?.lines().filter(|l| !l.trim().is_empty()).map(String::from).collect();
    let language = args.get(3).map(String::as_str).unwrap_or("en");
    let lists_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/wordlists");
    let mut lists = Vec::new();
    for lang in ["en", language] {
        if let Ok(text) = std::fs::read_to_string(lists_dir.join(format!("{lang}.txt"))) {
            lists.push(text);
        }
    }
    let refs: Vec<&str> = lists.iter().map(String::as_str).collect();
    let norm = Normalizer::new(&glossary, dictionary_from_lists(&refs));

    for line in std::fs::read_to_string(&args[2])?.lines() {
        let Some((head, body)) = line.split_once(": ").filter(|(h, _)| h.starts_with('[') && h.contains("] Speaker")) else {
            println!("{line}");
            continue;
        };
        let words: Vec<Word> = tokens(body)
            .iter()
            .flat_map(|t| raw_words(t))
            .map(|text| Word { text, start: 0.0, end: 0.0, prob: 1.0, heard: None })
            .collect();
        let text: Vec<String> = norm
            .normalize_words(words)
            .into_iter()
            .map(|w| match w.heard {
                Some(h) => format!("{}[{}]", w.text, h),
                None => w.text,
            })
            .collect();
        println!("{head}: {}", text.join(" "));
    }
    Ok(())
}
