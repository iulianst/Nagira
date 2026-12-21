//! The golden corpus renders without a panic: malformed input may look odd, but it never stops the
//! viewer. The files are the ones in `crates/core/tests/roundtrip.rs`.

use std::fs;
use std::path::{Path, PathBuf};

use nagira_core::Source;
use nagira_markdown::parse;
use nagira_render::items;

/// The corpus holds at least this many files; see `crates/core/tests/roundtrip.rs`.
const CORPUS_FILES: usize = 38;

fn corpus() -> Vec<PathBuf> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let mut files = Vec::new();
    for folder in ["roundtrip", "stress"] {
        collect(&fixtures.join(folder), &mut files);
    }
    files.sort();
    files
}

fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("the corpus folder exists") {
        let path = entry.expect("the folder lists").path();
        if path.is_dir() {
            collect(&path, files);
        } else {
            files.push(path);
        }
    }
}

#[test]
fn every_corpus_file_renders_without_a_panic() {
    let files = corpus();
    assert!(
        files.len() >= CORPUS_FILES,
        "{} corpus files found",
        files.len()
    );
    for path in files {
        let source = Source::load(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        let _ = items(&parse(source.text()));
    }
}
