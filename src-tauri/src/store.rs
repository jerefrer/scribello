//! Files in the app data folder.
//!
//! ```text
//! transcripts/<id>/meta.json     what the library lists
//! transcripts/<id>/result.json   the engine's output, never modified
//! transcripts/<id>/doc.json      the edited document (written by the editor)
//! transcripts/<id>/draft.json    a call's live captions, until it is transcribed
//! transcripts/<id>/call.wav      a call's recording, owned by the entry
//! glossary.json, settings.json
//! models/
//! ```

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{anyhow, bail, Context, Result};
use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize};

use crate::engine::models::Quality;
use crate::engine::pipeline::Transcript;
use crate::jobs::JobOptions;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Queued,
    Running,
    /// A call being recorded; it becomes `Done` (recorded, not transcribed) at stop.
    Recording,
    Done,
    Failed,
    Cancelled,
}

/// Where an entry's audio comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// A file the user picked; the entry only points to it.
    #[default]
    File,
    /// A recorded call; the audio is `call.wav` in the entry's folder.
    Call,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    pub id: String,
    pub title: String,
    pub audio_path: PathBuf,
    /// Milliseconds since the Unix epoch.
    pub created_at: u64,
    pub status: Status,
    #[serde(default)]
    pub error: Option<String>,
    pub options: JobOptions,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub speaker_names: Vec<String>,
    #[serde(default)]
    pub source: Source,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Glossary {
    pub terms: Vec<String>,
    /// How often each term appeared in finished transcripts; frequent terms
    /// go first in the recognition prompt.
    #[serde(default)]
    pub usage: std::collections::HashMap<String, u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub quality: Quality,
    /// Languages spoken in the recordings; empty means any.
    #[serde(alias = "language", deserialize_with = "one_or_many")]
    pub languages: Vec<String>,
    /// People speaking, as last chosen for a transcription; `None` estimates it.
    pub speakers: Option<u32>,
    pub skip_seconds: f64,
    pub shortcut_play_pause: String,
    pub shortcut_back: String,
    pub shortcut_forward: String,
    pub click_to_seek: bool,
    pub ui_language: Option<String>,
    /// Check GitHub for new versions in the background. Manual checks always work.
    pub auto_update: bool,
    #[serde(default)]
    pub calls: CallSettings,
}

/// The choices of the "record a call" sheet and the captions window, as last made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CallSettings {
    pub record_mic: bool,
    /// The cpal id of the chosen microphone; `None` uses the default one.
    pub mic_id: Option<String>,
    pub captions: bool,
    /// Language the captions are translated into; `None` turns translation off.
    pub translate_to: Option<String>,
    pub shape: CaptionShape,
    /// Caption text size, in points.
    pub text_size: u8,
    pub show_translation: bool,
    /// Where the captions window was last left; `None` places it by default.
    pub window: Option<WindowRect>,
}

impl Default for CallSettings {
    fn default() -> Self {
        Self {
            record_mic: true,
            mic_id: None,
            captions: true,
            translate_to: Some("fr".into()),
            shape: CaptionShape::Bar,
            text_size: 20,
            show_translation: true,
            window: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaptionShape {
    /// A wide subtitle bar at the bottom of the screen.
    #[default]
    Bar,
    Panel,
}

/// A window's position and size, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            quality: Quality::Accurate,
            languages: Vec::new(),
            speakers: None,
            skip_seconds: 3.0,
            shortcut_play_pause: "CommandOrControl+Alt+Space".into(),
            shortcut_back: "Control+Alt+Left".into(),
            shortcut_forward: "Control+Alt+Right".into(),
            click_to_seek: true,
            ui_language: None,
            auto_update: true,
            calls: CallSettings::default(),
        }
    }
}

pub struct Store {
    root: PathBuf,
    /// Serialises the read-modify-write of settings.json: the main window and
    /// the captions window save it independently.
    settings_lock: Mutex<()>,
}

impl Store {
    pub fn new(root: PathBuf) -> Self {
        Self { root, settings_lock: Mutex::new(()) }
    }

    pub fn models_dir(&self) -> PathBuf {
        self.root.join("models")
    }

    /// The entry's own folder: its JSON files and, for a call, its recording.
    pub fn entry_dir(&self, id: &str) -> PathBuf {
        self.root.join("transcripts").join(id)
    }

    pub fn list(&self) -> Result<Vec<Meta>> {
        let dir = self.root.join("transcripts");
        let mut out = Vec::new();
        let Ok(entries) = std::fs::read_dir(&dir) else { return Ok(out) };
        for e in entries.flatten() {
            if let Ok(meta) = read_json::<Meta>(&e.path().join("meta.json")) {
                out.push(meta);
            }
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(out)
    }

    pub fn meta(&self, id: &str) -> Result<Meta> {
        read_json(&self.entry_dir(id).join("meta.json"))
    }

    pub fn save_meta(&self, meta: &Meta) -> Result<()> {
        write_json(&self.entry_dir(&meta.id).join("meta.json"), meta)
    }

    pub fn result(&self, id: &str) -> Result<Option<Transcript>> {
        let p = self.entry_dir(id).join("result.json");
        if p.exists() { read_json(&p).map(Some) } else { Ok(None) }
    }

    pub fn save_result(&self, id: &str, t: &Transcript) -> Result<()> {
        write_json(&self.entry_dir(id).join("result.json"), t)
    }

    pub fn doc(&self, id: &str) -> Result<Option<serde_json::Value>> {
        let p = self.entry_dir(id).join("doc.json");
        if p.exists() { read_json(&p).map(Some) } else { Ok(None) }
    }

    pub fn save_doc(&self, id: &str, doc: &serde_json::Value) -> Result<()> {
        write_json(&self.entry_dir(id).join("doc.json"), doc)
    }

    /// The live captions of a call, kept until a full transcription replaces them.
    pub fn draft(&self, id: &str) -> Result<Option<Transcript>> {
        let p = self.entry_dir(id).join("draft.json");
        if p.exists() { read_json(&p).map(Some) } else { Ok(None) }
    }

    pub fn save_draft(&self, id: &str, t: &Transcript) -> Result<()> {
        write_json(&self.entry_dir(id).join("draft.json"), t)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        std::fs::remove_dir_all(self.entry_dir(id)).context("could not delete the transcript")
    }

    /// Empty until the user adds terms: the app is not tied to any field.
    pub fn glossary(&self) -> Glossary {
        read_json(&self.root.join("glossary.json")).unwrap_or_default()
    }

    pub fn save_glossary(&self, g: &Glossary) -> Result<()> {
        write_json(&self.root.join("glossary.json"), g)
    }

    pub fn settings(&self) -> Settings {
        read_json(&self.root.join("settings.json")).unwrap_or_default()
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        write_json(&self.root.join("settings.json"), s)
    }

    /// Saves `settings` but keeps the stored call settings: the main window
    /// sends its whole copy, whose call settings the captions window may have
    /// changed since. Call settings change through [`Store::patch_call_settings`].
    pub fn save_settings_keeping_calls(&self, mut settings: Settings) -> Result<()> {
        let _guard = self.settings_lock.lock().map_err(|_| anyhow!("the settings lock is poisoned"))?;
        settings.calls = self.settings().calls;
        self.save_settings(&settings)
    }

    /// Changes only the call settings named in `patch` (camelCase, as the
    /// interface sends them) and returns the call settings as saved.
    pub fn patch_call_settings(&self, patch: serde_json::Value) -> Result<CallSettings> {
        let _guard = self.settings_lock.lock().map_err(|_| anyhow!("the settings lock is poisoned"))?;
        let mut settings = self.settings();
        settings.calls = merge_call_settings(&settings.calls, patch)?;
        self.save_settings(&settings)?;
        Ok(settings.calls)
    }
}

/// `calls` with the fields of `patch` replaced.
fn merge_call_settings(calls: &CallSettings, patch: serde_json::Value) -> Result<CallSettings> {
    let mut merged = serde_json::to_value(calls)?;
    let (serde_json::Value::Object(base), serde_json::Value::Object(fields)) = (&mut merged, patch) else {
        bail!("call settings must be sent as an object");
    };
    base.extend(fields);
    serde_json::from_value(merged).context("invalid call settings")
}

/// The language choice in both shapes: a list (since 0.2), or the single code
/// or null that 0.1 stored under "language".
pub fn one_or_many<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Shape {
        Many(Vec<String>),
        One(Option<String>),
    }
    Ok(match Shape::deserialize(d)? {
        Shape::Many(v) => v,
        Shape::One(o) => o.into_iter().collect(),
    })
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("cannot parse {}", path.display()))
}

/// Write through a temporary file so a crash never leaves half a file.
fn write_json<T: Serialize + ?Sized>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(value)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Moves data left by the app's former identifier (me.frerejeremy.verba) to `data`,
/// so renaming the app keeps transcripts, glossary, settings and models.
pub fn migrate_legacy_data(data: &Path) -> std::io::Result<bool> {
    let legacy = data.with_file_name("me.frerejeremy.verba");
    if !data.exists() && legacy.is_dir() {
        std::fs::rename(&legacy, data)?;
        return Ok(true);
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_enable_automatic_updates_when_settings_predate_the_option() {
        // Arrange: settings saved by a version without the field
        let json = r#"{"quality":"fast","skipSeconds":5}"#;

        // Act
        let s: Settings = serde_json::from_str(json).unwrap();

        // Assert
        assert!(s.auto_update);
        assert_eq!(s.skip_seconds, 5.0);
    }

    #[test]
    fn should_remember_the_number_of_speakers_and_default_to_automatic() {
        // Arrange
        let before = r#"{"quality":"fast"}"#;
        let chosen = r#"{"speakers":2}"#;

        // Act
        let before: Settings = serde_json::from_str(before).unwrap();
        let chosen: Settings = serde_json::from_str(chosen).unwrap();

        // Assert
        assert_eq!((before.speakers, chosen.speakers), (None, Some(2)));
    }

    #[test]
    fn should_read_the_single_language_when_settings_come_from_0_1() {
        // Arrange
        let one = r#"{"language":"fr"}"#;
        let auto = r#"{"language":null}"#;

        // Act
        let one: Settings = serde_json::from_str(one).unwrap();
        let auto: Settings = serde_json::from_str(auto).unwrap();

        // Assert
        assert_eq!(one.languages, vec!["fr"]);
        assert!(auto.languages.is_empty());
    }

    #[test]
    fn should_read_the_language_list_when_options_name_several() {
        // Arrange
        let json = r#"{"languages":["en","fr"],"speakers":null,"quality":"accurate","useGlossary":true}"#;

        // Act
        let o: JobOptions = serde_json::from_str(json).unwrap();

        // Assert
        assert_eq!(o.languages, vec!["en", "fr"]);
    }

    #[test]
    fn should_read_the_single_language_when_options_come_from_0_1() {
        // Arrange
        let json = r#"{"language":"en","speakers":null,"quality":"accurate","useGlossary":true}"#;

        // Act
        let o: JobOptions = serde_json::from_str(json).unwrap();

        // Assert
        assert_eq!(o.languages, vec!["en"]);
    }
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    /// A fresh, empty parent directory unique to one test.
    fn unique_parent() -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("scribello-store-test-{}-{}", std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn meta_without_source_loads_as_file() {
        // Arrange: an entry saved before call recording existed
        let json = r#"{"id":"a","title":"t","audioPath":"/x.mp3","createdAt":1,"status":"done",
            "options":{"languages":[],"speakers":null,"quality":"fast","useGlossary":true}}"#;

        // Act
        let meta: Meta = serde_json::from_str(json).unwrap();

        // Assert
        assert_eq!(meta.source, Source::File);
    }

    #[test]
    fn should_serialise_the_call_source_and_the_recording_status_in_lowercase() {
        // Act
        let json = serde_json::to_string(&(Source::Call, Status::Recording)).unwrap();

        // Assert
        assert_eq!(json, r#"["call","recording"]"#);
    }

    #[test]
    fn settings_without_calls_get_defaults() {
        // Arrange
        let json = r#"{"quality":"fast"}"#;

        // Act
        let s: Settings = serde_json::from_str(json).unwrap();

        // Assert
        assert_eq!(s.calls.translate_to.as_deref(), Some("fr"));
        assert_eq!(s.calls.shape, CaptionShape::Bar);
        assert!(s.calls.record_mic && s.calls.captions && s.calls.show_translation);
        assert_eq!(s.calls.text_size, 20);
        assert!(s.calls.window.is_none());
    }

    #[test]
    fn should_keep_call_defaults_for_fields_missing_from_saved_call_settings() {
        // Arrange
        let json = r#"{"calls":{"shape":"panel","window":{"x":1,"y":2,"width":300,"height":80}}}"#;

        // Act
        let s: Settings = serde_json::from_str(json).unwrap();

        // Assert
        assert_eq!(s.calls.shape, CaptionShape::Panel);
        assert_eq!(s.calls.window, Some(WindowRect { x: 1.0, y: 2.0, width: 300.0, height: 80.0 }));
        assert_eq!(s.calls.translate_to.as_deref(), Some("fr"));
    }

    #[test]
    fn should_keep_the_stored_call_settings_when_the_whole_settings_are_saved() {
        // Arrange: the captions window made the text larger after the main window read the settings
        let store = Store::new(unique_parent());
        let stale = store.settings();
        store.patch_call_settings(serde_json::json!({ "textSize": 28 })).unwrap();

        // Act: the main window saves its stale copy with another change
        store.save_settings_keeping_calls(Settings { skip_seconds: 10.0, ..stale }).unwrap();

        // Assert
        let saved = store.settings();
        assert_eq!(saved.calls.text_size, 28);
        assert_eq!(saved.skip_seconds, 10.0);
    }

    #[test]
    fn should_change_only_the_call_settings_named_in_a_patch() {
        // Arrange
        let store = Store::new(unique_parent());
        store.patch_call_settings(serde_json::json!({ "shape": "panel" })).unwrap();

        // Act
        let calls = store
            .patch_call_settings(serde_json::json!({ "translateTo": null, "window": { "x": 1, "y": 2, "width": 300, "height": 80 } }))
            .unwrap();

        // Assert
        assert_eq!(calls.shape, CaptionShape::Panel);
        assert_eq!(calls.translate_to, None);
        assert_eq!(calls.window, Some(WindowRect { x: 1.0, y: 2.0, width: 300.0, height: 80.0 }));
        assert_eq!(store.settings().calls, calls);
    }

    #[test]
    fn should_refuse_a_call_settings_patch_of_the_wrong_type() {
        // Arrange
        let store = Store::new(unique_parent());

        // Act
        let wrong_shape = store.patch_call_settings(serde_json::json!([1, 2]));
        let wrong_field = store.patch_call_settings(serde_json::json!({ "textSize": "big" }));

        // Assert
        assert!(wrong_shape.is_err() && wrong_field.is_err());
        assert_eq!(store.settings().calls, CallSettings::default());
    }

    #[test]
    fn draft_roundtrip() {
        // Arrange
        let store = Store::new(unique_parent());
        let draft = Transcript { language: "en".into(), duration: 2.0, speakers: 1, paragraphs: Vec::new() };

        // Act
        let before = store.draft("a").unwrap();
        store.save_draft("a", &draft).unwrap();
        let after = store.draft("a").unwrap();

        // Assert
        assert!(before.is_none());
        assert_eq!(after.map(|t| (t.language, t.duration)), Some(("en".to_string(), 2.0)));
        assert!(store.entry_dir("a").join("draft.json").is_file());
    }

    #[test]
    fn should_move_legacy_data_when_new_dir_is_missing() {
        // Arrange
        let parent = unique_parent();
        let legacy = parent.join("me.frerejeremy.verba");
        let data = parent.join("me.frerejeremy.scribello");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("settings.json"), "{}").unwrap();

        // Act
        let moved = migrate_legacy_data(&data).unwrap();

        // Assert
        assert!(moved);
        assert!(data.join("settings.json").is_file());
        assert!(!legacy.exists());
        std::fs::remove_dir_all(&parent).unwrap();
    }

    #[test]
    fn should_leave_legacy_data_when_new_dir_exists() {
        // Arrange
        let parent = unique_parent();
        let legacy = parent.join("me.frerejeremy.verba");
        let data = parent.join("me.frerejeremy.scribello");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::create_dir_all(&data).unwrap();

        // Act
        let moved = migrate_legacy_data(&data).unwrap();

        // Assert
        assert!(!moved);
        assert!(legacy.is_dir());
        std::fs::remove_dir_all(&parent).unwrap();
    }

    #[test]
    fn should_do_nothing_when_no_legacy_data() {
        // Arrange
        let parent = unique_parent();
        let data = parent.join("me.frerejeremy.scribello");

        // Act
        let moved = migrate_legacy_data(&data).unwrap();

        // Assert
        assert!(!moved);
        assert!(!data.exists());
        std::fs::remove_dir_all(&parent).unwrap();
    }
}
