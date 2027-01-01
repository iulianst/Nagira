//! Headless timings of the viewer on one document, defaulting to the stress document. Run in release:
//! `cargo run --release -p nagira-ui --example measure --features measure -- <file.md>`. With `--edit` after
//! the file it times Edit mode, with `--diagrams` the diagrams, and with
//! `--flowchart` letters typed in the flowchart at its start. `--worst` followed by `links`, `labels` or
//! `branches` times one of the slowest diagrams known, and `--links` a page with many links. These need no file.

use std::error::Error;
use std::path::{Path, PathBuf};

use nagira_markdown::parse;
use nagira_ui::{State, measure};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        [] => {
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/stress/stress-20k.md");
            measure::run(&path.display().to_string(), || open(&path))?;
        }
        ["--links"] => measure::run_links(),
        ["--worst", name] => {
            let code = worst(name).ok_or("--worst needs links, labels or branches")?;
            measure::run_diagrams(name, || Ok::<_, String>(page_of(&code)))?;
        }
        [path] => measure::run(path, || open(Path::new(path)))?,
        [path, "--edit"] => measure::run_edit(path, || open(Path::new(path)))?,
        [path, "--diagrams"] => measure::run_diagrams(path, || open(Path::new(path)))?,
        [path, "--flowchart"] => measure::run_flowchart(path, || open(Path::new(path)))?,
        _ => {
            return Err(
                "expected a file, then --edit, --diagrams or --flowchart or nothing".into(),
            );
        }
    }
    Ok(())
}

fn open(path: &Path) -> Result<State, String> {
    let state = nagira_ui::startup(Some(path), None, None);
    // Timing an empty window would pass for a result.
    if state.shown_path().is_none() {
        return Err(format!("cannot open {}", path.display()));
    }
    Ok(state)
}

/// A page with the diagram `code`, and enough text below it to scroll it out of view.
fn page_of(code: &str) -> State {
    let below = "A paragraph below the diagram.\n\n".repeat(60);
    let markdown = format!("```mermaid\n{code}\n```\n\n{below}");
    State::new(nagira_render::items(&parse(&markdown)))
}

/// The code of the diagram that is the worst within the limits for the time of the engine (`links`), for the lines of
/// text (`labels`) or for the size of the drawing (`branches`).
fn worst(name: &str) -> Option<String> {
    let lines: Vec<String> = match name {
        // 19 boxes that each link to 19 others.
        "links" => {
            let boxes = |side: &str| numbered(0..19, side).join(" & ");
            let links = format!("{} ----->|w| {}", boxes("a"), boxes("b"));
            vec!["flowchart TD".to_owned(), links]
        }
        // 40 boxes with 50 lines each, all different, so that no line is measured or shaped only once for many.
        "labels" => {
            let lines = |of: usize| numbered(of * 50..(of + 1) * 50, "line ").join("<br>");
            let boxes = (0..40).map(|of| format!("n{of}[{}]", lines(of)));
            std::iter::once("flowchart TD".to_owned())
                .chain(boxes)
                .collect()
        }
        // Each branch has a lane, a dashed line as long as the drawing.
        "branches" => {
            let branch = |i| format!("branch b{i}\ncommit\ncheckout main\nmerge b{i}");
            std::iter::once("gitGraph\ncommit".to_owned())
                .chain((0..BRANCHES).map(branch))
                .collect()
        }
        _ => return None,
    };
    Some(lines.join("\n"))
}

/// The most branches whose drawing is still below the limit of 4 MB.
const BRANCHES: usize = 53;

/// `name` with each of `numbers` behind it.
fn numbered(numbers: std::ops::Range<usize>, name: &str) -> Vec<String> {
    numbers.map(|i| format!("{name}{i}")).collect()
}
