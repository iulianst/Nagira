//! Live-preview spike app: `cargo run -p live-preview-spike -- <file.md>` shows the file as an
//! editable field with its Markdown syntax hidden. `-- --snap out.png` renders one frame headless.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::sync::OnceLock;

use live_preview_spike::{State, view};
use rune::{App, AppSpec};

static STATE: OnceLock<State> = OnceLock::new();

fn init() -> State {
    STATE.get().cloned().unwrap_or_else(|| State::new(""))
}

fn main() {
    let path = rune::extra_args()
        .iter()
        .find(|arg| !arg.starts_with('-'))
        .map_or_else(default_fixture, PathBuf::from);
    let source = match std::fs::read_to_string(&path) {
        Ok(source) => source,
        Err(err) => {
            eprintln!("live-preview: {}: {err}", path.display());
            std::process::exit(1);
        }
    };
    let source = source.strip_prefix('\u{feff}').unwrap_or(&source);
    let _ = STATE.set(State::new(source));
    App::new(AppSpec::new(
        "Nagira live preview spike",
        (900.0, 700.0),
        init,
        view,
    ))
    .run();
}

fn default_fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/markdown/sample.md")
}
