mod activity;
pub mod call;
pub mod engine;
mod jobs;
mod media;
mod search;
mod store;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use call::capture::MicInfo;
use call::session::{CallOptions, CallSession};
use engine::models::{self, ModelId, Quality};
use jobs::{JobOptions, Jobs};
use store::{Glossary, Meta, Settings, Store};

pub struct AppState {
    store: Arc<Store>,
    jobs: Jobs,
    download_cancel: Mutex<Option<Arc<AtomicBool>>>,
    /// The call being recorded, if any.
    call: Mutex<Option<CallSession>>,
    /// A sample glossary (Buddhist vocabulary) the user can load to see how it works.
    example_glossary: String,
}

/// Commands return errors as plain messages the UI can show.
type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    installed: HashMap<&'static str, bool>,
    settings: Settings,
    /// The system language, e.g. "fr-FR". The webview reports the app's own
    /// localization instead, which is English when the bundle declares no other.
    locale: Option<String>,
}

#[tauri::command]
fn app_info(state: State<AppState>) -> AppInfo {
    let dir = state.store.models_dir();
    let speakers = models::SPEAKER_MODELS.iter().all(|m| models::is_installed(&dir, *m));
    let installed = HashMap::from([
        ("accurate", models::is_installed(&dir, ModelId::WhisperLargeV3)),
        ("fast", models::is_installed(&dir, ModelId::WhisperLargeV3Turbo)),
        ("speakers", speakers),
    ]);
    AppInfo { installed, settings: state.store.settings(), locale: sys_locale::get_locale() }
}

#[tauri::command]
fn list_transcripts(state: State<AppState>) -> CmdResult<Vec<Meta>> {
    state.store.list().map_err(err)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TranscriptData {
    meta: Meta,
    result: Option<engine::pipeline::Transcript>,
    doc: Option<serde_json::Value>,
    audio_exists: bool,
}

#[tauri::command]
fn get_transcript(state: State<AppState>, id: String) -> CmdResult<TranscriptData> {
    let meta = state.store.meta(&id).map_err(err)?;
    Ok(TranscriptData {
        audio_exists: meta.audio_path.exists(),
        result: state.store.result(&id).map_err(err)?,
        doc: state.store.doc(&id).map_err(err)?,
        meta,
    })
}

#[tauri::command]
fn start_transcription(state: State<AppState>, path: PathBuf, options: JobOptions) -> CmdResult<Meta> {
    state.jobs.submit(path, options).map_err(err)
}

#[tauri::command]
fn cancel_transcription(state: State<AppState>, id: String) -> CmdResult<()> {
    state.jobs.cancel(&id).map_err(err)
}

#[tauri::command]
fn retry_transcription(state: State<AppState>, id: String) -> CmdResult<Meta> {
    state.jobs.retry(&id).map_err(err)
}

#[tauri::command]
fn delete_transcript(state: State<AppState>, id: String) -> CmdResult<()> {
    if state.call.lock().map_err(err)?.as_ref().is_some_and(|c| c.id() == id) {
        return Err("This call is still being recorded. Stop it before deleting it.".into());
    }
    state.jobs.cancel(&id).ok();
    state.store.delete(&id).map_err(err)
}

#[tauri::command]
fn update_meta(
    state: State<AppState>,
    id: String,
    title: Option<String>,
    speaker_names: Option<Vec<String>>,
    audio_path: Option<PathBuf>,
) -> CmdResult<Meta> {
    let mut meta = state.store.meta(&id).map_err(err)?;
    if let Some(t) = title {
        meta.title = t;
    }
    if let Some(n) = speaker_names {
        meta.speaker_names = n;
    }
    if let Some(p) = audio_path {
        meta.audio_path = p;
    }
    state.store.save_meta(&meta).map_err(err)?;
    Ok(meta)
}

/// Transcripts whose text contains `query`, newest first, with the first match in context.
/// Async so a large library is scanned off the main thread.
#[tauri::command]
async fn search_transcripts(state: State<'_, AppState>, query: String) -> CmdResult<Vec<search::Hit>> {
    let mut hits = Vec::new();
    for meta in state.store.list().map_err(err)? {
        let text = match state.store.doc(&meta.id) {
            Ok(Some(doc)) => search::doc_text(&doc),
            _ => match state.store.result(&meta.id) {
                Ok(Some(t)) => search::transcript_text(&t),
                _ => continue,
            },
        };
        hits.extend(search::find(&meta.id, &text, &query));
    }
    Ok(hits)
}

#[tauri::command]
fn save_doc(state: State<AppState>, id: String, doc: serde_json::Value) -> CmdResult<()> {
    state.store.save_doc(&id, &doc).map_err(err)
}

#[tauri::command]
fn get_draft(state: State<AppState>, id: String) -> CmdResult<Option<engine::pipeline::Transcript>> {
    state.store.draft(&id).map_err(err)
}

#[tauri::command]
fn get_glossary(state: State<AppState>) -> Glossary {
    state.store.glossary()
}

#[tauri::command]
fn set_glossary(state: State<AppState>, terms: Vec<String>) -> CmdResult<Glossary> {
    let mut g = state.store.glossary();
    g.terms = terms.into_iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
    state.store.save_glossary(&g).map_err(err)?;
    Ok(g)
}

#[tauri::command]
fn example_glossary(state: State<AppState>) -> Vec<String> {
    state.example_glossary.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()
}

#[tauri::command]
fn set_settings(state: State<AppState>, settings: Settings) -> CmdResult<()> {
    state.store.save_settings(&settings).map_err(err)
}

#[tauri::command]
fn call_support() -> call::Support {
    call::support()
}

#[tauri::command]
fn call_microphones() -> CmdResult<Vec<MicInfo>> {
    call::capture::microphones().map_err(err)
}

/// Async so waiting for a cancelled transcription stays off the main thread.
#[tauri::command]
async fn start_call(app: AppHandle, state: State<'_, AppState>, options: CallOptions) -> CmdResult<Meta> {
    let mut call = state.call.lock().map_err(err)?;
    if call.is_some() {
        return Err("A call is already being recorded.".into());
    }
    let (session, meta) = CallSession::start(&app, &state.store, &state.jobs, options).map_err(|e| format!("{e:#}"))?;
    *call = Some(session);
    Ok(meta)
}

#[tauri::command]
async fn stop_call(state: State<'_, AppState>) -> CmdResult<Meta> {
    let session = state.call.lock().map_err(err)?.take().ok_or("No call is being recorded.")?;
    session.stop().map_err(|e| format!("{e:#}"))
}

/// "Save the audio as…": a copy, the entry keeps its own.
#[tauri::command]
fn save_call_audio(state: State<AppState>, id: String, to: PathBuf) -> CmdResult<()> {
    let meta = state.store.meta(&id).map_err(err)?;
    std::fs::copy(&meta.audio_path, to).map(|_| ()).map_err(err)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadProgress {
    received: u64,
    total: u64,
}

/// Download whatever `quality` needs that is missing, reporting combined progress.
#[tauri::command]
async fn download_models(app: AppHandle, state: State<'_, AppState>, quality: Quality) -> CmdResult<()> {
    let dir = state.store.models_dir();
    let needed: Vec<ModelId> = std::iter::once(quality.model())
        .chain(models::SPEAKER_MODELS)
        .filter(|m| !models::is_installed(&dir, *m))
        .collect();
    let total: u64 = needed.iter().map(|m| models::spec(*m).size).sum();
    let cancel = Arc::new(AtomicBool::new(false));
    *state.download_cancel.lock().unwrap() = Some(cancel.clone());
    let mut done = 0;
    for id in needed {
        let base = done;
        let app2 = app.clone();
        models::download(
            &dir,
            id,
            move |received, _| {
                app2.emit("download", DownloadProgress { received: base + received, total }).ok();
            },
            cancel.clone(),
        )
        .await
        .map_err(err)?;
        done += models::spec(id).size;
    }
    Ok(())
}

#[tauri::command]
fn translation_targets(state: State<AppState>) -> Vec<models::TranslationTarget> {
    models::translation_targets(&state.store.models_dir())
}

/// Download the English-to-`code` translation model, reporting progress like `download_models`.
#[tauri::command]
async fn download_translation(app: AppHandle, state: State<'_, AppState>, code: String) -> CmdResult<()> {
    let dir = state.store.models_dir();
    let cancel = Arc::new(AtomicBool::new(false));
    *state.download_cancel.lock().unwrap() = Some(cancel.clone());
    models::download_translation(
        &dir,
        &code,
        move |received, total| {
            app.emit("download", DownloadProgress { received, total }).ok();
        },
        cancel,
    )
    .await
    .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
fn delete_translation(state: State<AppState>, code: String) -> CmdResult<()> {
    models::delete_translation(&state.store.models_dir(), &code).map_err(err)
}

#[tauri::command]
fn cancel_download(state: State<AppState>) {
    if let Some(c) = state.download_cancel.lock().unwrap().as_ref() {
        c.store(true, Ordering::Relaxed);
    }
}

/// Audio files passed on the command line ("Open with" on Windows and Linux).
#[tauri::command]
fn initial_files() -> Vec<PathBuf> {
    std::env::args_os().skip(1).map(PathBuf::from).filter(|p| p.is_file()).collect()
}

#[tauri::command]
fn write_file(path: PathBuf, bytes: Vec<u8>) -> CmdResult<()> {
    std::fs::write(path, bytes).map_err(err)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            // ~/Library/Logs/me.frerejeremy.scribello/Scribello.log on macOS:
            // job stages and timings, what the interface received, errors.
            tauri_plugin_log::Builder::new()
                .clear_targets()
                .target(tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir { file_name: None }))
                .target(tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout))
                .level(log::LevelFilter::Info)
                .max_file_size(2_000_000)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepOne)
                .build(),
        )
        // Recordings for the player, served in pieces (see media.rs).
        .register_asynchronous_uri_scheme_protocol("media", |_ctx, request, responder| {
            let path = media::path_from_uri(request.uri().path());
            let range = request.headers().get("range").and_then(|v| v.to_str().ok()).map(String::from);
            std::thread::spawn(move || responder.respond(media::serve(&path, range.as_deref())));
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            log::info!("Scribello {} started on {}", app.package_info().version, std::env::consts::OS);
            let data = app.path().app_data_dir()?;
            if let Err(e) = store::migrate_legacy_data(&data) {
                eprintln!("could not migrate data from the former app folder: {e}");
            }
            let resources = app.path().resource_dir()?.join("resources");
            let store = Arc::new(Store::new(data));
            let example_glossary = std::fs::read_to_string(resources.join("glossaries/buddhism.txt")).unwrap_or_default();
            call::session::recover_interrupted(&store);
            let jobs = Jobs::start(app.handle().clone(), store.clone(), resources.clone());
            app.manage(AppState { store, jobs, download_cancel: Mutex::new(None), call: Mutex::new(None), example_glossary });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            list_transcripts,
            get_transcript,
            start_transcription,
            cancel_transcription,
            retry_transcription,
            delete_transcript,
            update_meta,
            save_doc,
            get_draft,
            search_transcripts,
            get_glossary,
            set_glossary,
            example_glossary,
            set_settings,
            download_models,
            cancel_download,
            translation_targets,
            download_translation,
            delete_translation,
            write_file,
            initial_files,
            call_support,
            call_microphones,
            start_call,
            stop_call,
            save_call_audio,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = app.try_state::<AppState>() {
                    // Finishes call.wav before the queue and the model go.
                    let session = state.call.lock().ok().and_then(|mut c| c.take());
                    if let Some(session) = session {
                        if let Err(e) = session.stop() {
                            log::error!("could not stop the call at exit: {e:#}");
                        }
                    }
                    state.jobs.shutdown();
                }
            }
        });
}
