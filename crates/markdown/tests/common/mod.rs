//! Markdown documents for property tests, and the fixture files.

use std::path::Path;

#[allow(dead_code, reason = "each test program uses only a part")]
pub mod blocks;

#[allow(unused_imports, reason = "most programs use only one")]
pub use blocks::{nested, nested_with};

/// Every round-trip and stress file, without its BOM.
pub fn files() -> Vec<(String, String)> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let mut files = Vec::new();
    for folder in ["roundtrip", "stress"] {
        for entry in std::fs::read_dir(fixtures.join(folder)).expect("the folder is there") {
            let path = entry.expect("the entry reads").path();
            if path.extension().is_none_or(|extension| extension != "md") {
                continue;
            }
            let bytes = std::fs::read(&path).expect("the file reads");
            let Ok(text) = String::from_utf8(bytes) else {
                continue;
            };
            let text = text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned();
            files.push((path.display().to_string(), text));
        }
    }
    assert!(files.len() > 10, "the fixtures are there");
    files
}
