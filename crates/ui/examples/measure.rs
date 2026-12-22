//! Headless timings of the viewer on one document, defaulting to the stress document. Run in release:
//! `cargo run --release -p nagira-ui --example measure --features measure -- <file.md>`.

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
    measure::run(&path.display().to_string(), || {
        Ok::<_, std::convert::Infallible>(nagira_ui::startup(Some(&path), None, None))
    })?;
    Ok(())
}
