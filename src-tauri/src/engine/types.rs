use serde::{Deserialize, Serialize};

/// One recognised word with its time span in seconds.
///
/// `text` keeps the punctuation Whisper attached to the word ("Shantideva,").
/// `heard` is set when the glossary rewrote the word, and holds what Whisper
/// originally produced so the editor can show and undo the correction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
    pub prob: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heard: Option<String>,
}
