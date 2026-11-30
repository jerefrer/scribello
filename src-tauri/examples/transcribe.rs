//! End-to-end check without the UI:
//! cargo run --release --example transcribe -- <audio> [fast] [speakers]
//! Models are read from $SCRIBELLO_MODELS (default: the app's data folder).
//! $SCRIBELLO_LANGUAGES lists the expected languages, e.g. "en,fr" (default: any).

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use scribello_lib::engine::models::{self, Quality, MODELS};
use scribello_lib::engine::pipeline::{Engine, Event, Options, Paths};

/// Engine log lines (timing, stretches left out) on stderr.
struct StderrLog;

impl log::Log for StderrLog {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info && m.target().starts_with("scribello")
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            eprintln!("[{:?}] {}", Instant::now(), r.args());
        }
    }
    fn flush(&self) {}
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    log::set_logger(&StderrLog).map(|()| log::set_max_level(log::LevelFilter::Info)).ok();
    let args: Vec<String> = std::env::args().collect();
    let audio = PathBuf::from(&args[1]);
    let quality = if args.get(2).map(String::as_str) == Some("fast") { Quality::Fast } else { Quality::Accurate };
    let speakers = args.get(3).and_then(|s| s.parse().ok());
    let models_dir = std::env::var("SCRIBELLO_MODELS").map(PathBuf::from).unwrap_or_else(|_| {
        dirs_home().join("Library/Application Support/me.frerejeremy.scribello/models")
    });
    for m in MODELS {
        if !models::is_installed(&models_dir, m.id) && (m.id == quality.model() || models::SPEAKER_MODELS.contains(&m.id)) {
            eprintln!("downloading {}", m.file);
            models::download(&models_dir, m.id, |_, _| {}, Arc::new(AtomicBool::new(false))).await?;
        }
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let glossary: Vec<String> = std::fs::read_to_string(root.join("resources/glossaries/buddhism.txt"))?
        .lines().filter(|l| !l.is_empty()).map(String::from).collect();
    let languages: Vec<String> = std::env::var("SCRIBELLO_LANGUAGES").map(|l| l.split(',').filter(|c| !c.is_empty()).map(String::from).collect()).unwrap_or_default();
    let opts = Options { languages, speakers, quality, glossary };
    let paths = Paths::new(models_dir, &root.join("resources"));
    let t = Instant::now();
    let transcript = tokio::task::spawn_blocking(move || {
        // Progress is printed each time it crosses a whole percent.
        let last = std::sync::atomic::AtomicU32::new(0);
        Engine::default().run(&audio, &opts, &paths, move |e| match e {
            Event::Words { .. } => {}
            Event::Progress { fraction } => {
                let pct = (fraction * 100.0) as u32;
                if pct > last.swap(pct, std::sync::atomic::Ordering::Relaxed) {
                    eprintln!("[{:?}] {pct}%", Instant::now());
                }
            }
            other => eprintln!("[{:?}] {:?}", Instant::now(), other),
        }, Arc::new(AtomicBool::new(false)))
    }).await??;
    eprintln!("done in {:.0}s for {:.0}s of audio, {} speakers", t.elapsed().as_secs_f64(), transcript.duration, transcript.speakers);
    for p in &transcript.paragraphs {
        if let Some(end) = p.skipped_until {
            println!("\n[{}:{:02}] [not transcribed until {}:{:02}]", (p.start / 60.0) as u32, (p.start % 60.0) as u32, (end / 60.0) as u32, (end % 60.0) as u32);
            continue;
        }
        let text: Vec<String> = p.words.iter().map(|w| match &w.heard {
            Some(h) => format!("{}[{}]", w.text, h),
            None => w.text.clone(),
        }).collect();
        println!("\n[{}:{:02}] Speaker {}: {}", (p.start / 60.0) as u32, (p.start % 60.0) as u32, p.speaker + 1, text.join(" "));
    }
    println!("\nFIRST WORDS: {:?}", transcript.paragraphs.first().map(|p| p.words.iter().take(8).map(|w| (w.text.clone(), w.start, w.end)).collect::<Vec<_>>()));
    Ok(())
}

fn dirs_home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").expect("HOME"))
}
