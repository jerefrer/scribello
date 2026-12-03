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
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use call::capture::MicInfo;
use call::session::{CallOptions, CallSession, CallWindow};
use call::Peek;
use engine::models::{self, ModelId, Quality};
use jobs::{JobOptions, Jobs};
use store::{CallSettings, CaptionShape, Glossary, Meta, Settings, Store, WindowRect};

pub struct AppState {
    store: Arc<Store>,
    jobs: Jobs,
    download_cancel: Mutex<Option<Arc<AtomicBool>>>,
    /// The call being recorded or starting, if any.
    call: call::Slot<CallSession>,
    /// Calls taken out of `call` whose recording is still being finished.
    stopping: call::Stopping,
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

/// The full transcription of a recorded call, in its own entry.
#[tauri::command]
fn transcribe_entry(state: State<AppState>, id: String, options: JobOptions) -> CmdResult<Meta> {
    if is_recording(&state, &id)? {
        return Err("This call is still being recorded. Stop it before transcribing it.".into());
    }
    state.jobs.transcribe(&id, options).map_err(err)
}

fn is_recording(state: &AppState, id: &str) -> CmdResult<bool> {
    Ok(match state.call.peek(|c| c.id() == id) {
        Peek::Free => false,
        Peek::Taken(same) => same,
        // The starting call's entry is saved as recording before it is in
        // the slot; read once the slot's lock is released.
        Peek::Starting => state.store.meta(id).is_ok_and(|m| m.status == store::Status::Recording),
    })
}

#[tauri::command]
fn retry_transcription(state: State<AppState>, id: String) -> CmdResult<Meta> {
    state.jobs.retry(&id).map_err(err)
}

#[tauri::command]
fn delete_transcript(state: State<AppState>, id: String) -> CmdResult<()> {
    if is_recording(&state, &id)? {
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

/// Saves every setting but the call settings, which only change through
/// `set_call_settings`: the copy the main window sends may predate a change
/// made in the captions window.
#[tauri::command]
fn set_settings(state: State<AppState>, settings: Settings) -> CmdResult<()> {
    state.store.save_settings_keeping_calls(settings).map_err(err)
}

/// Changes only the call settings `patch` names; every window is told the
/// result with the `call-settings` event.
#[tauri::command]
fn set_call_settings(app: AppHandle, state: State<AppState>, patch: serde_json::Value) -> CmdResult<CallSettings> {
    let calls = state.store.patch_call_settings(patch).map_err(|e| format!("{e:#}"))?;
    app.emit("call-settings", &calls).ok();
    Ok(calls)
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
///
/// The slot is only reserved while the call starts, never locked: Quit and
/// closing the main window read it on the main thread, and opening the
/// window below waits for the main thread.
#[tauri::command]
async fn start_call(app: AppHandle, state: State<'_, AppState>, options: CallOptions) -> CmdResult<Meta> {
    let reservation = state.call.reserve().ok_or("A call is already being recorded.")?;
    // A failure drops the reservation, which frees the slot.
    let (session, meta) = CallSession::start(&app, &state.store, &state.jobs, options).map_err(|e| format!("{e:#}"))?;
    let window = session.window();
    reservation.fill(session);
    // The call goes on without the window; its captions are still saved.
    if let Err(e) = open_captions_window(&app, &state.store.settings().calls, window) {
        log::warn!("could not open the call's window: {e}");
    }
    // A Stop that came while the window opened found no window to close.
    // A new call recording reuses the window it found open, and one still
    // starting opens its own.
    if matches!(state.call.peek(|_| ()), Peek::Free) {
        close_captions_window(&app);
    }
    Ok(meta)
}

/// How long stopping waits for a call still starting (cancelling the
/// running transcription can take seconds).
const START_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

#[tauri::command]
async fn stop_call(state: State<'_, AppState>) -> CmdResult<Meta> {
    // Marked as stopping before the session leaves `call`, so quitting
    // meanwhile always sees one or the other and waits (see `run`).
    let stop_in_progress = state.stopping.begin();
    let session = state.call.take(START_WAIT).ok_or("No call is being recorded.")?;
    let stopped = session.stop().map_err(|e| format!("{e:#}"));
    drop(stop_in_progress);
    stopped
}

/// How long quitting waits for a stop in progress: past the captions drain
/// (15 s) plus the translation drain (10 s).
const EXIT_STOP_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// Label of the live captions window (captions.html).
const CAPTIONS_WINDOW: &str = "captions";

/// Opens the call's floating window: the live captions where they were last
/// left (or where their shape opens by default on the main screen), or the
/// small recording indicator when there are no captions. Called once the
/// call is stored, never while holding the app state's locks: it waits for
/// the main thread.
pub(crate) fn open_captions_window(app: &AppHandle, calls: &CallSettings, mode: CallWindow) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(CAPTIONS_WINDOW) {
        return window.show();
    }
    let monitors: Vec<WindowRect> = app.available_monitors()?.iter().map(logical_work_area).collect();
    let main = app.primary_monitor()?.map(|m| logical_work_area(&m)).or_else(|| monitors.first().copied());
    let spec = call_window_spec(mode, calls, main, &monitors);
    let window = WebviewWindowBuilder::new(app, CAPTIONS_WINDOW, WebviewUrl::App(spec.url.into()))
        .title("Scribello")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .resizable(spec.resizable)
        // Opening must not take the keyboard away from the call.
        .focused(false)
        .accept_first_mouse(true)
        .min_inner_size(spec.min_size.0, spec.min_size.1)
        .inner_size(spec.rect.width, spec.rect.height)
        .position(spec.rect.x, spec.rect.y)
        .build()?;
    #[cfg(target_os = "macos")]
    {
        let floating = window.clone();
        window.run_on_main_thread(move || float_over_full_screen(&floating))?;
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
    Ok(())
}

/// Closes the live captions window, if open. Called by the call session.
pub(crate) fn close_captions_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(CAPTIONS_WINDOW) {
        if let Err(e) = window.destroy() {
            log::warn!("could not close the captions window: {e}");
        }
    }
}

/// How the call's window opens.
#[derive(Debug, PartialEq)]
struct CallWindowSpec {
    /// The page, with the mode CaptionsApp reads (src/captions/main.tsx).
    url: &'static str,
    rect: WindowRect,
    resizable: bool,
    min_size: (f64, f64),
}

/// Size of the recording indicator, in logical pixels.
const INDICATOR_SIZE: (f64, f64) = (260.0, 48.0);

fn call_window_spec(mode: CallWindow, calls: &CallSettings, main: Option<WindowRect>, monitors: &[WindowRect]) -> CallWindowSpec {
    match mode {
        CallWindow::Captions => CallWindowSpec {
            url: "captions.html",
            rect: captions_rect(calls, main, monitors),
            resizable: true,
            min_size: (240.0, 90.0),
        },
        // Not where the captions were left: that place has their size.
        CallWindow::Indicator => CallWindowSpec {
            url: "captions.html?mode=indicator",
            rect: indicator_rect(main.unwrap_or(FALLBACK_WORK_AREA)),
            resizable: false,
            min_size: INDICATOR_SIZE,
        },
    }
}

/// No screen reported at all: a plausible laptop work area.
const FALLBACK_WORK_AREA: WindowRect = WindowRect { x: 0.0, y: 25.0, width: 1440.0, height: 875.0 };

/// The recording indicator: at the top right of the work area, where the
/// captions panel opens.
fn indicator_rect(area: WindowRect) -> WindowRect {
    const MARGIN: f64 = 24.0;
    let (width, height) = INDICATOR_SIZE;
    WindowRect { x: area.x + area.width - width - MARGIN, y: area.y + MARGIN, width, height }
}

/// A monitor's work area (without menu bar and Dock), in logical pixels.
fn logical_work_area(monitor: &tauri::Monitor) -> WindowRect {
    let (area, scale) = (monitor.work_area(), monitor.scale_factor());
    WindowRect {
        x: f64::from(area.position.x) / scale,
        y: f64::from(area.position.y) / scale,
        width: f64::from(area.size.width) / scale,
        height: f64::from(area.size.height) / scale,
    }
}

/// Where the captions window opens: where it was left if that is still on a
/// screen (a monitor may have been unplugged), else the shape's default place.
fn captions_rect(calls: &CallSettings, main: Option<WindowRect>, monitors: &[WindowRect]) -> WindowRect {
    if let Some(saved) = calls.window.filter(|w| monitors.iter().any(|m| overlaps(w, m))) {
        return saved;
    }
    let area = main.unwrap_or(FALLBACK_WORK_AREA);
    default_captions_rect(calls.shape, area)
}

fn overlaps(a: &WindowRect, b: &WindowRect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

/// Each shape's default place on a work area, in logical pixels. Mirrors
/// `defaultRect` in src/captions/captionsState.ts, which the window uses when
/// its shape is switched.
fn default_captions_rect(shape: CaptionShape, area: WindowRect) -> WindowRect {
    const MARGIN: f64 = 24.0;
    match shape {
        CaptionShape::Panel => {
            let (width, height) = (340.0, 420.0);
            WindowRect { x: area.x + area.width - width - MARGIN, y: area.y + MARGIN, width, height }
        }
        CaptionShape::Bar => {
            let (width, height, above_bottom) = (f64::min(900.0, area.width - 2.0 * MARGIN), 140.0, 120.0);
            WindowRect { x: area.x + (area.width - width) / 2.0, y: area.y + area.height - above_bottom - height, width, height }
        }
    }
}

/// Lets the captions window show over another app's full-screen space (a
/// full-screen Zoom) and above that app's own floating windows.
///
/// tao's `visible_on_all_workspaces` only adds `CanJoinAllSpaces`; a window
/// also needs `FullScreenAuxiliary` to be allowed into a full-screen space,
/// and neither Tauri nor tao exposes it. Must run on the main thread.
#[cfg(target_os = "macos")]
fn float_over_full_screen(window: &tauri::WebviewWindow) {
    use objc2_app_kit::{NSStatusWindowLevel, NSWindow, NSWindowCollectionBehavior};
    let ptr = match window.ns_window() {
        Ok(ptr) if !ptr.is_null() => ptr,
        Ok(_) => return,
        Err(e) => {
            log::warn!("captions window: no native window: {e}");
            return;
        }
    };
    // SAFETY: `ns_window` returns the window's live `NSWindow` (checked non-null
    // above). We are on the main thread (callers go through
    // `run_on_main_thread`), where AppKit requires these calls, and where the
    // window is also destroyed, so it cannot be freed while this runs. The
    // reference does not outlive this function.
    let ns_window: &NSWindow = unsafe { &*ptr.cast::<NSWindow>() };
    let behavior = ns_window.collectionBehavior()
        | NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::FullScreenAuxiliary;
    ns_window.setCollectionBehavior(behavior);
    // Status level: above the call app's floating windows (Zoom's meeting
    // controls float), still below menus and system alerts.
    ns_window.setLevel(NSStatusWindowLevel);
}

/// Id of the app menu's own Quit item, which replaces the predefined one.
const QUIT_MENU_ID: &str = "quit";

/// The default menu, with a Quit that asks first while a call is recorded:
/// the predefined Quit exits at once.
#[cfg(target_os = "macos")]
fn menu_with_safe_quit(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem, MenuItemKind};
    let menu = Menu::default(app)?;
    if let Some(MenuItemKind::Submenu(app_menu)) = menu.items()?.into_iter().next() {
        // The default app menu ends with the predefined Quit.
        if let Some(MenuItemKind::Predefined(_)) = app_menu.items()?.last() {
            app_menu.remove_at(app_menu.items()?.len() - 1)?;
        }
        let label = format!("Quit {}", app.package_info().name);
        app_menu.append(&MenuItem::with_id(app, QUIT_MENU_ID, label, true, Some("CmdOrCtrl+Q"))?)?;
    }
    Ok(menu)
}

/// Whether a call is recording or starting. Runs on the main thread: only
/// ever holds the slot's lock for a moment (see `start_call`).
fn call_running(app: &AppHandle) -> bool {
    app.try_state::<AppState>().is_some_and(|s| s.call.is_busy())
}

/// Quits at once, unless a call is being recorded: then the main window asks
/// first (`quit-requested`), and stops the call and exits if confirmed.
fn request_quit(app: &AppHandle) {
    if !call_running(app) {
        app.exit(0);
        return;
    }
    if let Some(main) = app.get_webview_window("main") {
        main.unminimize().ok();
        main.show().ok();
        main.set_focus().ok();
    }
    app.emit_to("main", "quit-requested", ()).ok();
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
        .on_menu_event(|app, event| {
            if event.id() == QUIT_MENU_ID {
                request_quit(app);
            }
        })
        // Closing the main window while a call is recorded asks first, as Quit does.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" && call_running(window.app_handle()) {
                    api.prevent_close();
                    window.app_handle().emit_to("main", "quit-requested", ()).ok();
                }
            }
        })
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_menu(menu_with_safe_quit(app.handle())?)?;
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
            app.manage(AppState {
                store,
                jobs,
                download_cancel: Mutex::new(None),
                call: call::Slot::default(),
                stopping: call::Stopping::default(),
                example_glossary,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            list_transcripts,
            get_transcript,
            start_transcription,
            transcribe_entry,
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
            set_call_settings,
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
                    // Finishes call.wav before the queue and the model go. A
                    // call still starting does not need the main thread.
                    if let Some(session) = state.call.take(EXIT_STOP_WAIT) {
                        if let Err(e) = session.stop() {
                            log::error!("could not stop the call at exit: {e:#}");
                        }
                    }
                    // A Stop pressed just before quitting is still finishing call.wav.
                    if !state.stopping.wait(EXIT_STOP_WAIT) {
                        log::error!("quitting before the call recording was finished ({EXIT_STOP_WAIT:?} waited)");
                    }
                    state.jobs.shutdown();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAPTOP: WindowRect = WindowRect { x: 0.0, y: 25.0, width: 1440.0, height: 875.0 };

    #[test]
    fn should_centre_the_bar_120_px_above_the_bottom_of_the_main_screen() {
        let rect = default_captions_rect(CaptionShape::Bar, LAPTOP);
        assert_eq!(rect, WindowRect { x: 270.0, y: 25.0 + 875.0 - 120.0 - 140.0, width: 900.0, height: 140.0 });
    }

    #[test]
    fn should_put_the_panel_at_the_top_right_of_the_main_screen() {
        let rect = default_captions_rect(CaptionShape::Panel, LAPTOP);
        assert_eq!(rect, WindowRect { x: 1440.0 - 340.0 - 24.0, y: 49.0, width: 340.0, height: 420.0 });
    }

    #[test]
    fn should_reopen_the_captions_where_they_were_left() {
        // Arrange
        let saved = WindowRect { x: 100.0, y: 600.0, width: 700.0, height: 120.0 };
        let calls = CallSettings { window: Some(saved), ..CallSettings::default() };

        // Act + Assert
        assert_eq!(captions_rect(&calls, Some(LAPTOP), &[LAPTOP]), saved);
    }

    #[test]
    fn should_place_the_captions_by_default_when_their_screen_is_gone() {
        // Arrange: left on an external screen to the right, now unplugged
        let saved = WindowRect { x: 2000.0, y: 600.0, width: 700.0, height: 120.0 };
        let calls = CallSettings { window: Some(saved), shape: CaptionShape::Panel, ..CallSettings::default() };

        // Act
        let rect = captions_rect(&calls, Some(LAPTOP), &[LAPTOP]);

        // Assert
        assert_eq!(rect, default_captions_rect(CaptionShape::Panel, LAPTOP));
    }

    #[test]
    fn should_open_the_captions_page_where_the_captions_were_left() {
        // Arrange
        let saved = WindowRect { x: 100.0, y: 600.0, width: 700.0, height: 120.0 };
        let calls = CallSettings { window: Some(saved), ..CallSettings::default() };

        // Act
        let spec = call_window_spec(CallWindow::Captions, &calls, Some(LAPTOP), &[LAPTOP]);

        // Assert
        assert_eq!((spec.url, spec.rect, spec.resizable), ("captions.html", saved, true));
    }

    #[test]
    fn should_open_a_small_indicator_at_the_top_right_without_captions() {
        // Arrange: the captions' own place must not size the indicator
        let saved = WindowRect { x: 100.0, y: 600.0, width: 700.0, height: 120.0 };
        let calls = CallSettings { window: Some(saved), ..CallSettings::default() };

        // Act
        let spec = call_window_spec(CallWindow::Indicator, &calls, Some(LAPTOP), &[LAPTOP]);

        // Assert
        assert_eq!(spec.url, "captions.html?mode=indicator");
        assert_eq!(spec.rect, WindowRect { x: 1440.0 - 260.0 - 24.0, y: 49.0, width: 260.0, height: 48.0 });
        assert!(!spec.resizable);
        assert_eq!(spec.min_size, (260.0, 48.0));
    }

    #[test]
    fn should_open_the_indicator_on_a_plausible_screen_when_none_is_reported() {
        // Act
        let spec = call_window_spec(CallWindow::Indicator, &CallSettings::default(), None, &[]);

        // Assert
        assert_eq!(spec.rect, indicator_rect(FALLBACK_WORK_AREA));
    }
}
