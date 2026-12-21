//! Spike 4: `rune-markdown` byte offsets for nested structures, CRLF and BOM input. The fixtures in
//! `tests/fixtures/markdown/offsets` are checked by hand: each expected range below is the source
//! text its construct covers. The gaps the spike found are pinned as tests too, with the result
//! in `docs/spikes/2026-12-21-rune-markdown-offsets.md`.

use std::ops::Range;
use std::path::Path;

use rune_markdown::{Event, Options, Parser, Tag};

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/markdown/offsets")
        .join(name);
    std::fs::read_to_string(path).unwrap()
}

fn label(tag: &Tag<'_>) -> &'static str {
    match tag {
        Tag::Heading { .. } => "heading",
        Tag::Paragraph => "paragraph",
        Tag::BlockQuote(_) => "quote",
        Tag::List(_) => "list",
        Tag::Item => "item",
        Tag::CodeBlock(_) => "code",
        Tag::Emphasis => "emphasis",
        Tag::Strong => "strong",
        Tag::Strikethrough => "strike",
        Tag::Link { .. } => "link",
        _ => "other",
    }
}

/// The Start events of `text`, each with its label and the source slice its range covers.
fn starts(text: &str) -> Vec<(&'static str, String)> {
    Parser::new_ext(text, options())
        .into_offset_iter()
        .filter_map(|(event, range)| match event {
            Event::Start(tag) => Some((label(&tag), slice(text, range))),
            _ => None,
        })
        .collect()
}

fn slice(text: &str, range: Range<usize>) -> String {
    text.get(range).unwrap().to_owned()
}

/// The leaf events (text, code, line breaks) of `text` with their ranges.
fn leaves(text: &str) -> Vec<Range<usize>> {
    Parser::new_ext(text, options())
        .into_offset_iter()
        .filter_map(|(event, range)| match event {
            Event::Text(_) | Event::Code(_) | Event::SoftBreak | Event::HardBreak => Some(range),
            _ => None,
        })
        .collect()
}

/// The Start events of `nested.md`, in document order, with the source each covers. The heading
/// and the item ranges include their line break: rune-markdown's block ranges end after it.
const NESTED: [(&str, &str); 16] = [
    ("heading", "# Nested *spike*\n"),
    ("emphasis", "*spike*"),
    (
        "quote",
        "> Quoted list:\n>\n> - item in quote\n>   with a second line\n",
    ),
    ("paragraph", "Quoted list:"),
    ("list", "- item in quote\n>   with a second line\n"),
    ("item", "- item in quote\n>   with a second line\n"),
    (
        "list",
        "1. First item\n\n   ```rust\n   fn main() {}\n   ```\n\n   - sub item with [a *link* text](https://example.com)\n\n2. Second item\n",
    ),
    (
        "item",
        "1. First item\n\n   ```rust\n   fn main() {}\n   ```\n\n   - sub item with [a *link* text](https://example.com)\n",
    ),
    ("paragraph", "First item"),
    ("code", "```rust\n   fn main() {}\n   ```\n"),
    (
        "list",
        "- sub item with [a *link* text](https://example.com)\n",
    ),
    (
        "item",
        "- sub item with [a *link* text](https://example.com)\n",
    ),
    ("link", "[a *link* text](https://example.com)"),
    ("emphasis", "*link*"),
    ("item", "2. Second item\n"),
    ("paragraph", "Second item"),
];

fn expected(table: &[(&'static str, &str)], crlf: bool) -> Vec<(&'static str, String)> {
    table
        .iter()
        .map(|&(label, source)| {
            let source = if crlf {
                source.replace('\n', "\r\n")
            } else {
                source.to_owned()
            };
            (label, source)
        })
        .collect()
}

#[test]
fn nested_structures_cover_their_source_in_lf() {
    assert_eq!(starts(&fixture("nested.md")), expected(&NESTED, false));
}

#[test]
fn nested_structures_cover_their_source_in_crlf() {
    assert_eq!(starts(&fixture("nested-crlf.md")), expected(&NESTED, true));
}

#[test]
fn a_utf8_bom_is_stripped_before_parsing() {
    let text = fixture("nested-bom.md");
    let stripped = text
        .strip_prefix('\u{feff}')
        .expect("the file starts with a BOM");
    assert_eq!(starts(stripped), expected(&NESTED, false));
    let crlf = fixture("nested-bom-crlf.md");
    let stripped = crlf
        .strip_prefix('\u{feff}')
        .expect("the file starts with a BOM");
    assert_eq!(starts(stripped), expected(&NESTED, true));
}

#[test]
fn a_bom_left_in_the_text_turns_the_heading_into_a_paragraph() {
    let text = fixture("nested-bom.md");
    let first = starts(&text).into_iter().next().unwrap();
    assert_eq!(first, ("paragraph", "\u{feff}# Nested *spike*".to_owned()));
}

#[test]
fn multibyte_text_gets_byte_exact_ranges() {
    let text = fixture("multibyte.md");
    assert_eq!(
        starts(&text),
        vec![
            ("heading", "# Café\n".to_owned()),
            (
                "list",
                "- 日本語 **太字** and émoji 🎉\n- `código` with ~~strike~~\n".to_owned()
            ),
            ("item", "- 日本語 **太字** and émoji 🎉\n".to_owned()),
            ("strong", "**太字**".to_owned()),
            ("item", "- `código` with ~~strike~~\n".to_owned()),
            ("strike", "~~strike~~".to_owned()),
        ]
    );
}

#[test]
fn every_range_is_on_char_boundaries_in_every_fixture() {
    for name in [
        "nested.md",
        "nested-crlf.md",
        "nested-bom.md",
        "nested-bom-crlf.md",
        "multibyte.md",
    ] {
        let text = fixture(name);
        for (_, range) in Parser::new_ext(&text, options()).into_offset_iter() {
            assert!(
                range.end <= text.len() && text.get(range.clone()).is_some(),
                "{name}: range {range:?} is not on char boundaries"
            );
        }
    }
}

#[test]
fn leaf_text_matches_its_content_in_multibyte_text() {
    let text = fixture("multibyte.md");
    for (event, range) in Parser::new_ext(&text, options()).into_offset_iter() {
        if let Event::Text(content) = event {
            assert_eq!(slice(&text, range), *content);
        }
    }
}

/// Gap, pinned: in CRLF text the `\r` of a code line's break is in no leaf event. The code block's
/// Start event covers it, but the leaf text stops before it and the next leaf starts after the `\n`.
#[test]
fn a_crlf_code_line_break_is_split_between_leaves() {
    let text = fixture("nested-crlf.md");
    let carriage_return = text.find("fn main() {}\r\n").unwrap() + "fn main() {}".len();
    assert_eq!(&text[carriage_return..carriage_return + 1], "\r");
    let covered = leaves(&text)
        .into_iter()
        .any(|range| range.contains(&carriage_return));
    assert!(
        !covered,
        "the \\r at {carriage_return} is inside a leaf event"
    );
}

/// Gap, pinned: the container prefix of a lazy continuation line (`>   ` in `nested.md`) is in no
/// leaf event. Inline events cover the text and the break, not the markers that start the line.
#[test]
fn container_prefixes_are_outside_the_leaf_events() {
    let text = fixture("nested.md");
    let prefix = text.find(">   with").unwrap();
    assert_eq!(&text[prefix..prefix + 4], ">   ");
    let covered = leaves(&text)
        .into_iter()
        .any(|range| range.start < prefix + 4 && prefix < range.end);
    assert!(
        !covered,
        "the container prefix at {prefix} is inside a leaf event"
    );
}
