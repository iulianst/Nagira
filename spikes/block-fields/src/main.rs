//! Block-fields spike app: `cargo run -p block-fields-spike -- <file.md>` shows the file with one
//! editable field per block. `-- --measure <file.md>` times the first frame and scrolling, headless,
//! for this layout and for the single field of spike 2.

#![forbid(unsafe_code)]

mod measure;

use std::path::PathBuf;
use std::sync::OnceLock;

use block_fields_spike::{Doc, view};
use rune::{App, AppSpec};

static STATE: OnceLock<Doc> = OnceLock::new();

fn init() -> Doc {
    STATE.get().cloned().unwrap_or_else(|| Doc::new(""))
}

fn main() {
    let args = rune::extra_args();
    let path = args
        .iter()
        .find(|arg| !arg.starts_with('-'))
        .map_or_else(default_fixture, PathBuf::from);
    let source = match std::fs::read_to_string(&path) {
        Ok(source) => source,
        Err(err) => {
            eprintln!("block-fields: {}: {err}", path.display());
            std::process::exit(1);
        }
    };
    let source = source.strip_prefix('\u{feff}').unwrap_or(&source);
    if args.iter().any(|arg| arg == "--measure") {
        measure::run(source);
        return;
    }
    let _ = STATE.set(Doc::new(source));
    App::new(AppSpec::new(
        "Nagira block fields spike",
        (900.0, 700.0),
        init,
        view,
    ))
    .run();
}

fn default_fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/markdown/sample.md")
}
