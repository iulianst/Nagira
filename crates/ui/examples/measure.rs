//! Headless timings of the viewer on one document, defaulting to the stress document. Run in release:
//! `cargo run --release -p nagira-ui --example measure --features measure -- <file.md>`. With `--edit` after
//! the file it times Edit mode.

use std::error::Error;
use std::path::PathBuf;

use nagira_ui::measure;

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args().nth(1).map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/stress/stress-20k.md")
        },
        PathBuf::from,
    );
    let label = path.display().to_string();
    let load = || {
        let state = nagira_ui::startup(Some(&path), None, None);
        // Timing an empty window would pass for a result.
        if state.shown_path().is_none() {
            return Err(format!("cannot open {}", path.display()));
        }
        Ok(state)
    };
    if std::env::args().nth(2).as_deref() == Some("--edit") {
        measure::run_edit(&label, load)?;
    } else {
        measure::run(&label, load)?;
    }
    Ok(())
}
