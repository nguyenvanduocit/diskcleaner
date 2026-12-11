//! The disk cleaner app: `cargo run --release`.
//!
//! `--root <dir>` sets where project artifacts are searched (the home folder by default).
//!
//! The installed app records every pointer event and drawn frame to `~/Library/Logs/diskcleaner/input.log`
//! (`GUI_RECORD_INPUT`, set by the bundle's `LSEnvironment`); `./events.py` reads it. That log stays on the machine.
//!
//! Telemetry is on (`shadcn::run`, D281): sessions, frame timings, incidents and input go to shadcn-rs's shared
//! Datadog (the `gui-telemetry` RUM application), to improve the toolkit. `GUI_TELEMETRY=off` switches it off.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use cleaner::ui::{State, app};
use shadcn::theme::ThemeSpec;
use shadcn::{Scheme, VEGA, install};

/// Earlier sessions' logs kept beside the current one.
const KEPT: usize = 5;

/// The recorder starts the file afresh: move the last session's log aside first.
fn keep_last_session(log: &Path) {
    let Some(dir) = log.parent() else {
        return;
    };
    std::fs::create_dir_all(dir).ok();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    std::fs::rename(log, dir.join(format!("input.{now}.log"))).ok();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut old: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("input.") && n != "input.log"))
        .collect();
    old.sort();
    for path in old.iter().rev().skip(KEPT) {
        std::fs::remove_file(path).ok();
    }
}

fn main() {
    if let Some(log) = std::env::var_os("GUI_RECORD_INPUT") {
        keep_last_session(Path::new(&log));
    }
    shadcn::run(
        gui::field::app!(),
        "Disk Scout",
        |_events| {
            install(ThemeSpec::default().theme().scheme(Scheme::Dark), VEGA);
            let state = State::from_preferences();
            state.scan();
            move || app(state)
        },
        gui::RunOptions::default(),
    )
}
