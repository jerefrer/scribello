//! Transcription engine: audio file in, speaker-labelled paragraphs of timed words out.

pub mod asr;
pub mod assemble;
pub mod audio;
pub mod chunk;
pub mod diarize;
pub mod glossary;
pub mod language;
pub mod models;
pub mod pipeline;
pub mod repeat;
pub mod sounds;
pub mod translate;
pub mod types;

/// Error message used for user cancellation, so callers can tell it from failures.
pub const CANCELLED: &str = "cancelled";
