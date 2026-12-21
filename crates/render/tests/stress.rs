//! The stress document of the large-document spec: at least 20,000 lines, loaded byte-exact, and its
//! display items cover every element the viewer renders.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use nagira_core::Source;
use nagira_markdown::parse;
use nagira_render::{Item, Role, items};

const SECTIONS: usize = 620;

fn stress_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/stress/stress-20k.md")
}

#[test]
fn the_stress_document_has_twenty_thousand_lines_and_loads_byte_exact() {
    let path = stress_path();
    let source = Source::load(&path).expect("the stress fixture loads");
    let on_disk = std::fs::read(&path).expect("the stress fixture is readable");
    assert_eq!(source.as_bytes(), on_disk.as_slice());
    assert!(!source.has_bom());
    assert!(source.text().matches('\n').count() >= 20_000);
}

#[test]
fn the_display_items_cover_every_element_the_viewer_renders() {
    let source = Source::load(&stress_path()).expect("the stress fixture loads");
    let display = items(&parse(source.text()));

    let mut roles = HashSet::new();
    let mut tables = 0;
    for item in &display {
        match item {
            Item::Row(row) => {
                roles.insert(row.role);
            }
            Item::Table(_) => tables += 1,
        }
    }

    for level in 1..=6 {
        assert!(
            roles.contains(&Role::Heading(level)),
            "heading level {level}"
        );
    }
    assert!(roles.contains(&Role::Paragraph));
    assert!(roles.contains(&Role::CodeBlock));
    assert!(roles.contains(&Role::ThematicBreak));
    assert_eq!(tables, SECTIONS);
}
