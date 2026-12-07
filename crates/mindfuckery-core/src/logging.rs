//! One tracing setup for every binary.
//!
//! Filter with `MINDFUCKERY_LOG` (falls back to `RUST_LOG`), e.g.
//! `MINDFUCKERY_LOG=mindfuckery_loader=trace,info`. A plain release build logs info
//! and above whatever the filter asks for; a build with the `diagnostics`
//! feature can log every level and by default logs the layer's own debug
//! lines too.
//!
//! # Levels
//!
//! - `error`: something failed and has consequences the layer cannot
//!   cover (the device is removed, a call with no fallback fails).
//! - `warn`: something went wrong or is not supported and the layer fell
//!   back in a way that may show (a feature refused, a file missing, a view
//!   left null). Once per kind, with a count if it repeats; never for an
//!   expected event.
//! - `info`, what a release build shows: what is running (build, console,
//!   title, device, the settings and switches in effect, the upscaler),
//!   milestones (the world is running, the title exited), and the periodic
//!   frame line with the presents' timing. A few dozen lines at the start,
//!   then a few lines each report.
//! - `debug`, what a diagnostics build shows: the periodic reports of
//!   counters, once-per-kind notes, the debugging switches' states, and
//!   events that come at most a few hundred times a run.
//! - `trace`: one line per object, call or frame beyond that; shown only
//!   when `MINDFUCKERY_LOG` asks for it.
//!
//! # Form
//!
//! - A message starts with its subject and a colon (`copy queue: ...`,
//!   `pipelines: ...`): the thing it is about, in plain words, not the
//!   module, which the target already names.
//! - Then what happened, in plain words. A report says what it counts and
//!   over what (`per frame`, `since the last line`).
//! - Every number has a label and a unit (`sent 12.3 MB/frame`,
//!   `waited 0.4 ms`); identifiers are fields (`hash=...`).
//! - No history and no commentary: no "as before", run names, or why the
//!   code is as it is. That is for comments.
//! - A count that shows a wrong premise when it is not 0 says `expected 0`.
//! - A long report continues on lines indented two spaces; no line much
//!   past 200 characters.

use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// The most verbose level this build can log.
const CAP: LevelFilter = if cfg!(feature = "diagnostics") {
    LevelFilter::TRACE
} else {
    LevelFilter::INFO
};

/// The filter without `MINDFUCKERY_LOG`: info, and in a diagnostics build the
/// debug lines of the layer's own crates (every target starting `mindfuckery`).
const DEFAULT: &str = if cfg!(feature = "diagnostics") {
    "info,mindfuckery=debug"
} else {
    "info"
};

/// The file half of [`init`]'s second layer: `play.log` in the layer's data
/// folder (`%LOCALAPPDATA%\mindfuckery`), so a run started by the launcher —
/// which has no console — still leaves its log. `MINDFUCKERY_NO_FILE_LOG`
/// turns it off; a file that cannot be opened is skipped, never fatal.
#[derive(Clone)]
struct Sink(std::sync::Arc<std::sync::Mutex<std::fs::File>>);

impl std::io::Write for Sink {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).flush()
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Sink {
    type Writer = Sink;
    fn make_writer(&'a self) -> Sink {
        self.clone()
    }
}

fn log_file() -> Option<Sink> {
    if std::env::var_os("MINDFUCKERY_NO_FILE_LOG").is_some() {
        return None;
    }
    let dir = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let dir = dir.join("mindfuckery");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("play.log");
    // One file per run would pile up; a big one is cut down.
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 64 * 1024 * 1024) {
        let _ = std::fs::remove_file(&path);
    }
    let file = std::fs::OpenOptions::new().create(true).append(true).open(&path).ok()?;
    Some(Sink(std::sync::Arc::new(std::sync::Mutex::new(file))))
}

pub fn init() {
    let filter = std::env::var("MINDFUCKERY_LOG")
        .or_else(|_| std::env::var("RUST_LOG"))
        .ok()
        .and_then(|v| EnvFilter::try_new(v).ok())
        .unwrap_or_else(|| EnvFilter::new(DEFAULT));
    let file = log_file().map(|sink| {
        tracing_subscriber::fmt::layer()
            .with_target(true)
            .with_ansi(false)
            .with_timer(tracing_subscriber::fmt::time::SystemTime)
            .with_writer(sink)
    });
    let _ = tracing_subscriber::registry()
        .with(CAP)
        .with(filter)
        .with(
            tracing_subscriber::fmt::layer()
                .with_target(true)
                .with_writer(std::io::stderr),
        )
        .with(file)
        .try_init();
}
