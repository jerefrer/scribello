//! Full-text search across the library. Transcripts are small (a two-hour
//! talk is about 150 KB of text), so a linear scan is instant for hundreds of
//! them and needs no index to keep in sync.

use serde::Serialize;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

use crate::engine::pipeline::Transcript;

/// Characters of context kept on each side of a match.
const CONTEXT: usize = 48;

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub id: String,
    pub before: String,
    pub matched: String,
    pub after: String,
}

/// Lowercase and strip diacritics, so "santideva" finds "Śāntideva".
/// Returns the folded text and, for each folded char, the index of the
/// original char it came from.
fn fold(text: &str) -> (Vec<char>, Vec<usize>) {
    let mut out = Vec::with_capacity(text.len());
    let mut origin = Vec::with_capacity(text.len());
    for (i, ch) in text.chars().enumerate() {
        for c in ch.to_string().nfd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase) {
            out.push(c);
            origin.push(i);
        }
    }
    (out, origin)
}

/// The text of an edited document (TipTap JSON), one line per paragraph.
pub fn doc_text(doc: &serde_json::Value) -> String {
    fn walk(node: &serde_json::Value, out: &mut String) {
        if let Some(t) = node.get("text").and_then(|t| t.as_str()) {
            out.push_str(t);
        }
        if let Some(children) = node.get("content").and_then(|c| c.as_array()) {
            for c in children {
                walk(c, out);
            }
            if node.get("type").and_then(|t| t.as_str()) == Some("paragraph") {
                out.push('\n');
            }
        }
    }
    let mut out = String::new();
    walk(doc, &mut out);
    out
}

/// The text of a transcript as the engine produced it, one line per paragraph.
pub fn transcript_text(t: &Transcript) -> String {
    t.paragraphs
        .iter()
        .map(|p| p.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The first occurrence of `query` in `text`, with some context around it.
pub fn find(id: &str, text: &str, query: &str) -> Option<Hit> {
    let (needle, _) = fold(query.trim());
    if needle.is_empty() {
        return None;
    }
    let (hay, origin) = fold(text);
    let at = hay.windows(needle.len()).position(|w| w == needle.as_slice())?;
    let chars: Vec<char> = text.chars().map(|c| if c == '\n' { ' ' } else { c }).collect();
    let start = origin[at];
    let end = origin[at + needle.len() - 1] + 1;

    // Widen to whole words so the snippet does not begin mid-word.
    let mut from = start.saturating_sub(CONTEXT);
    while from > 0 && !chars[from - 1].is_whitespace() {
        from -= 1;
    }
    let mut to = (end + CONTEXT).min(chars.len());
    while to < chars.len() && !chars[to].is_whitespace() {
        to += 1;
    }
    let s = |a: usize, b: usize| chars[a..b].iter().collect::<String>();
    let ellipsis = |cut: bool| if cut { "…" } else { "" };
    Some(Hit {
        id: id.to_string(),
        before: format!("{}{}", ellipsis(from > 0), s(from, start).trim_start()),
        matched: s(start, end),
        after: format!("{}{}", s(end, to).trim_end(), ellipsis(to < chars.len())),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_match_ignoring_case_and_diacritics() {
        // Act
        let hit = find("a", "Then Śāntideva wrote", "santideva").unwrap();

        // Assert
        assert_eq!(hit.matched, "Śāntideva");
        assert_eq!(hit.before, "Then ");
        assert_eq!(hit.after, " wrote");
    }

    #[test]
    fn should_return_nothing_when_the_query_is_absent_or_blank() {
        // Assert
        assert!(find("a", "the ninth chapter", "wisdom").is_none());
        assert!(find("a", "the ninth chapter", "  ").is_none());
    }

    #[test]
    fn should_cut_the_context_at_word_boundaries_with_an_ellipsis() {
        // Arrange
        let text = format!("{} emptiness {}", "word ".repeat(30), "after ".repeat(30));

        // Act
        let hit = find("a", &text, "emptiness").unwrap();

        // Assert
        assert!(hit.before.starts_with("…word"));
        assert!(hit.after.ends_with("after…"));
    }

    #[test]
    fn should_read_paragraph_text_from_an_edited_document() {
        // Arrange
        let doc = serde_json::json!({"type": "doc", "content": [
            {"type": "paragraph", "content": [{"type": "text", "text": "Hello "}, {"type": "text", "text": "there."}]},
            {"type": "paragraph", "content": [{"type": "text", "text": "Yes."}]}
        ]});

        // Act
        let text = doc_text(&doc);

        // Assert
        assert_eq!(text, "Hello there.\nYes.\n");
    }
}
