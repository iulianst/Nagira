//! The golden corpus of [round-trip fidelity](../../../docs/round-trip-fidelity.md): every file in
//! `tests/fixtures/roundtrip` and the stress document opens and saves back to its own bytes.

use std::fs;
use std::path::{Path, PathBuf};

use nagira_core::{CoreError, Source, save};

/// The corpus holds at least this many files, so an emptied or moved folder cannot pass unnoticed.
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

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nagira-roundtrip-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch folder");
    dir
}

#[test]
fn every_corpus_file_saves_back_to_its_own_bytes() {
    let files = corpus();
    assert!(
        files.len() >= CORPUS_FILES,
        "{} corpus files found",
        files.len()
    );
    assert!(files.iter().any(|path| path.ends_with("stress-20k.md")));

    let dir = scratch("corpus");
    for (index, path) in files.iter().enumerate() {
        let source = Source::load(path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        let copy = dir.join(format!("{index}.md"));
        save::write(
            &copy,
            source.has_bom(),
            source.text(),
            save::Replacer::PLAIN,
        )
        .unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        let saved = fs::read(&copy).expect("the save wrote the copy");
        assert!(
            saved == source.as_bytes(),
            "{} does not save back to its bytes",
            path.display()
        );
    }
}

#[test]
fn a_file_that_is_not_utf8_is_refused_and_left_alone() {
    let path = scratch("not-utf8").join("latin1.md");
    let bytes = b"caf\xE9 au lait\n";
    fs::write(&path, bytes).expect("writes the file");

    assert!(matches!(
        Source::load(&path),
        Err(CoreError::NotUtf8 { .. })
    ));
    assert_eq!(fs::read(&path).expect("reads the file"), bytes);
}
