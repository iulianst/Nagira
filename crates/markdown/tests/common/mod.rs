//! Markdown documents for property tests, and the fixture files.

use std::path::Path;

use proptest::prelude::*;

/// Inline text. A line break in it is followed by the prefix of the containers around it.
const TEXT: [&str; 20] = [
    "a",
    "é b",
    "*a*",
    "**b *c***",
    "~~d~~",
    "`code`",
    "`` a`b ``",
    "`a\nb`",
    "[a]",
    "[b *c*](x \"t\")",
    "![d](y)",
    "<b>",
    "<b\nc>",
    "\\*q*",
    "&amp;",
    "a  \nb",
    "a\\\nb",
    "=== z",
    "[ ]",
    "[x] a",
];

const LEAVES: [&str; 21] = [
    "# h *i*",
    "## a  ##",
    "#",
    "Title\n===",
    "a\nb\n---",
    "***",
    "[a]: x",
    "[b]: y\n[c]: z",
    "```\ncode\n\n\tin\n```",
    "  ~~~ rs\n  a\n   b\n  ~~~",
    "```\nopen",
    "```\na\n```>",
    "~~~\na\n~~~ b\n~~~~",
    "[ ]",
    "[x] a",
    "    code\n\n      more",
    "\tcode\n\t\tmore",
    "<div>\n  *x*\n</div>",
    "<!-- a\n\nb -->",
    "| a | b |\n|---|---|\n| c | d |",
    "",
];

type Lines = Vec<String>;

fn lines(text: &str) -> Lines {
    text.split('\n').map(str::to_owned).collect()
}

fn paragraph() -> impl Strategy<Value = Lines> {
    let indent = prop::sample::select(vec!["", "", "", " ", "   ", "      "]);
    let word = (
        prop::sample::select(TEXT.to_vec()),
        prop::sample::select(vec![" ", " ", "\n", "  "]),
    );
    (indent, prop::collection::vec(word, 1..5)).prop_map(|(indent, words)| {
        let text: String = words.iter().flat_map(|(word, gap)| [*word, *gap]).collect();
        let text = text.strip_suffix('\n').unwrap_or(&text);
        lines(text)
            .iter()
            .enumerate()
            .map(|(line, text)| match line {
                0 => text.clone(),
                _ => format!("{indent}{text}"),
            })
            .collect()
    })
}

fn quote(blocks: &[String], marker: &str, lazy: usize) -> Lines {
    blocks
        .iter()
        .enumerate()
        .map(|(line, text)| match line {
            _ if line > 0 && line == lazy => text.clone(),
            _ => format!("{marker}{text}"),
        })
        .collect()
}

fn item(blocks: &[String], marker: &str, gap: &str, lazy: usize, tabs: bool) -> Lines {
    // The columns up to the item's text, with tab stops of four.
    let width = match gap {
        "\t" => (marker.len() / 4 + 1) * 4,
        "\n" => marker.len() + 1,
        _ => marker.len() + gap.len(),
    };
    // A tab can be wider than the indent, and what is too much is an indent of the text.
    let indent = if tabs {
        "\t".repeat(width.div_ceil(4))
    } else {
        " ".repeat(width)
    };
    let mut out = Vec::new();
    if gap == "\n" {
        out.push(marker.to_owned());
    }
    for (line, text) in blocks.iter().enumerate() {
        out.push(match line {
            0 if gap != "\n" => format!("{marker}{gap}{text}"),
            _ if text.is_empty() || (line > 0 && line == lazy) => text.clone(),
            _ => format!("{indent}{text}"),
        });
    }
    out
}

/// Blocks nested in quotes and items, up to three deep, in any line ending. A line can be without the
/// markers and indent around it.
pub fn nested() -> impl Strategy<Value = String> {
    nested_with(0..20)
}

/// The same, with the line at a place in `lazy` of each quote and item without its marker or indent.
pub fn nested_with(lazy: std::ops::Range<usize>) -> impl Strategy<Value = String> {
    let leaf = prop_oneof![
        paragraph(),
        prop::sample::select(LEAVES.to_vec()).prop_map(lines),
    ];
    let blocks = leaf.prop_recursive(3, 24, 3, move |inner| {
        let blocks = prop::collection::vec((inner, any::<bool>()), 1..4).prop_map(|blocks| {
            let mut out = Vec::new();
            for (lines, blank) in blocks {
                out.extend(lines);
                out.extend(blank.then(String::new));
            }
            out
        });
        let quote_marker = prop::sample::select(vec!["> ", "> ", ">", " > ", ">\t"]);
        let item_marker = prop::sample::select(vec!["-", "*", "1.", "123.", " -", "   +"]);
        let gap = prop::sample::select(vec![" ", " ", "   ", "\t", "\n"]);
        prop_oneof![
            blocks.clone(),
            (blocks.clone(), quote_marker, lazy.clone())
                .prop_map(|(blocks, marker, lazy)| quote(&blocks, marker, lazy)),
            (
                blocks.clone(),
                item_marker,
                gap,
                lazy.clone(),
                prop::bool::weighted(0.2)
            )
                .prop_map(|(blocks, marker, gap, lazy, tabs)| item(
                    &blocks, marker, gap, lazy, tabs
                )),
        ]
    });
    let ending = prop::sample::select(vec!["\n", "\r\n", "\r"]);
    (blocks, ending, any::<bool>()).prop_map(|(lines, ending, last)| {
        let mut text = lines.join("\n");
        if last {
            text.push('\n');
        }
        text.replace('\n', ending)
    })
}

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
