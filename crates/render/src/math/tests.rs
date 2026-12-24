use std::ops::Range;

use nagira_markdown::parse;

use super::*;
use crate::{row_of, table_of};

/// The rows of a document in Read mode, asserting it holds no tables.
fn reading_rows(markdown: &str) -> Vec<Row> {
    let rows = reading_items(markdown).into_iter().map(|item| match item {
        Item::Row(row) => row,
        Item::Table(table) => panic!("expected rows, got a table: {table:?}"),
    });
    rows.collect()
}

/// The role, text and depth of each row.
fn shown(rows: &[Row]) -> Vec<(Role, &str, u32)> {
    rows.iter()
        .map(|row| (row.role, row.text.as_str(), row.depth))
        .collect()
}

/// The formulas of a text, as `(range, tex, is_display)`.
fn formulas(math: &[Math]) -> Vec<(Range<u32>, &str, bool)> {
    math.iter()
        .map(|math| {
            let range = math.range.start..math.range.end;
            (range, math.tex.as_str(), math.is_display)
        })
        .collect()
}

#[test]
fn a_formula_in_a_line_has_its_source_in_the_text() {
    for (markdown, text, formula) in [
        ("a $x$ b", "a $x$ b", (2..5, "x", false)),
        ("- a $x$", "• a $x$", (6..9, "x", false)),
        ("a $`x`$", "a $`x`$", (2..7, "x", false)),
        ("$a\nb$", "$a b$", (0..5, "a\nb", false)),
    ] {
        let rows = reading_rows(markdown);
        assert_eq!(rows.len(), 1, "{markdown:?}");
        assert_eq!(rows[0].role, Role::Paragraph, "{markdown:?}");
        assert_eq!(rows[0].text, text, "{markdown:?}");
        assert_eq!(formulas(&rows[0].math), [formula], "{markdown:?}");
    }
}

#[test]
fn a_display_formula_directly_in_a_paragraph_has_a_row() {
    for markdown in ["a\n$$x$$\nb", "a $$x$$ b", "a  \n$$x$$  \nb"] {
        let rows = reading_rows(markdown);
        let expected = [
            (Role::Paragraph, "a", 0),
            (Role::Formula, "$$x$$", 0),
            (Role::Paragraph, "b", 0),
        ];
        assert_eq!(shown(&rows), expected, "{markdown:?}");
        assert_eq!(formulas(&rows[1].math), [(0..5, "x", true)]);
        let source = ByteRange::new(0, markdown.len() as u32);
        assert!(rows.iter().all(|row| row.source == source), "{markdown:?}");
    }
}

#[test]
fn the_texts_between_display_formulas_keep_what_is_in_them() {
    let rows = reading_rows("**a** $y$\n$$x$$ $$z$$\n![b](c) *d* ");
    let expected = [
        (Role::Paragraph, "a $y$", 0),
        (Role::Formula, "$$x$$", 0),
        (Role::Formula, "$$z$$", 0),
        (Role::Paragraph, "[image: b] d", 0),
    ];
    assert_eq!(shown(&rows), expected);
    assert_eq!(rows[0].spans[0].range, ByteRange::new(0, 1));
    assert_eq!(formulas(&rows[0].math), [(2..5, "y", false)]);
    assert_eq!(rows[3].images[0].range, ByteRange::new(0, 10));
    assert_eq!(rows[3].spans[0].range, ByteRange::new(11, 12));
}

#[test]
fn an_indent_written_with_wide_spaces_stays_beside_a_display_formula() {
    for (markdown, text) in [
        ("$$x$$\n&emsp;b", "\u{2003}b"),
        ("$$x$$\n&nbsp; b", "\u{a0} b"),
        ("$$x$$\n\u{3000}\u{3000}b ", "\u{3000}\u{3000}b"),
    ] {
        let rows = reading_rows(markdown);
        let expected = [(Role::Formula, "$$x$$", 0), (Role::Paragraph, text, 0)];
        assert_eq!(shown(&rows), expected, "{markdown:?}");
    }
}

#[test]
fn what_shows_nothing_beside_a_display_formula_has_no_row() {
    for markdown in [
        "$$x$$ [](/a)",
        "[](/a)\n$$x$$",
        "$$x$$\u{a0}",
        "&nbsp;\n$$x$$",
    ] {
        let rows = reading_rows(markdown);
        assert_eq!(shown(&rows), [(Role::Formula, "$$x$$", 0)], "{markdown:?}");
    }
}

#[test]
fn a_link_without_a_text_leaves_no_space_or_line_break_beside_a_display_formula() {
    let (formula, word) = ((Role::Formula, "$$x$$", 0), (Role::Paragraph, "b", 0));
    for markdown in ["$$x$$ [](/a) b", "$$x$$ [](/a)  \nb", "$$x$$ **[](/a)** b"] {
        let rows = reading_rows(markdown);
        assert_eq!(shown(&rows), [formula, word], "{markdown:?}");
    }
    for markdown in ["b [](/a) $$x$$", "b  \n[](/a)\n$$x$$"] {
        let rows = reading_rows(markdown);
        assert_eq!(shown(&rows), [word, formula], "{markdown:?}");
    }
}

#[test]
fn a_display_formula_in_another_inline_or_a_heading_stays_in_the_line() {
    let rows = reading_rows("**$$x$$**\n\n# a $$y$$");
    let expected = [
        (Role::Paragraph, "$$x$$", 0),
        (Role::Heading(1), "a $$y$$", 0),
    ];
    assert_eq!(shown(&rows), expected);
    assert_eq!(formulas(&rows[0].math), [(0..5, "x", true)]);
    assert_eq!(rows[0].spans[0].style, Style::Strong);
    assert_eq!(formulas(&rows[1].math), [(2..7, "y", true)]);
}

#[test]
fn an_item_that_starts_with_a_display_formula_has_its_marker_above() {
    let rows = reading_rows("- $$x$$");
    let expected = [(Role::Paragraph, "•", 1), (Role::Formula, "$$x$$", 1)];
    assert_eq!(shown(&rows), expected);
    assert_eq!(formulas(&rows[1].math), [(0..5, "x", true)]);

    let rows = reading_rows("- [ ] $$x$$");
    let expected = [
        (Role::Paragraph, "\u{2610}", 1),
        (Role::Formula, "$$x$$", 1),
    ];
    assert_eq!(shown(&rows), expected);
    assert_eq!(rows[0].boxes.len(), 1);
}

#[test]
fn a_display_formula_keeps_its_lines_without_the_quote_marks() {
    let rows = reading_rows("> $$\n> a\n> b\n> $$");
    assert_eq!(shown(&rows), [(Role::Formula, "$$\na\nb\n$$", 1)]);
    assert_eq!(formulas(&rows[0].math), [(0..9, "\na\nb\n", true)]);
}

#[test]
fn a_math_block_is_a_formula() {
    for markdown in [
        "```math\na\nb\n```",
        "~~~ math x\na\nb\n~~~",
        "```math\r\na\r\nb\r\n```",
        "```math\ra\rb\r```",
    ] {
        let rows = reading_rows(markdown);
        assert_eq!(shown(&rows), [(Role::CodeBlock, "a\nb", 0)], "{markdown:?}");
        assert_eq!(formulas(&rows[0].math), [(0..3, "a\nb", true)]);
    }
    for markdown in [
        "```mathematica\na\n```",
        "```\na\n```",
        "    math",
        "```math\n```",
        "```math\n \n\n```",
    ] {
        let rows = reading_rows(markdown);
        assert_eq!(rows[0].role, Role::CodeBlock, "{markdown:?}");
        assert_eq!(rows[0].math, [], "{markdown:?}");
    }
}

#[test]
fn a_formula_in_a_cell_has_its_source_in_the_text() {
    for (markdown, text, tex) in [
        ("| $x$ |\n|-|", "$x$", "x"),
        ("| $\\|x\\|$ |\n|-|", "$|x|$", "|x|"),
    ] {
        let items = reading_items(markdown);
        let [Item::Table(table)] = &items[..] else {
            panic!("expected a table");
        };
        assert_eq!(table.head[0].text, text);
        let expected = [(0..text.len() as u32, tex, false)];
        assert_eq!(formulas(&table.head[0].math), expected);
    }
}

/// Edit mode shows the source of a formula, and is built on these.
#[test]
fn only_read_mode_has_formulas() {
    for markdown in [
        "a $x$ b",
        "- a $x$",
        "a $`x`$",
        "$a\nb$",
        "a\n$$x$$\nb",
        "**$$x$$**",
        "- $$x$$",
        "- [ ] $$x$$",
        "> $$\n> a\n> b\n> $$",
        "| $x$ |\n|-|",
        "| $\\|x\\|$ |\n|-|",
    ] {
        let split = nagira_markdown::split(markdown);
        let piece = &split.pieces[0];
        let row = row_of(markdown, piece, &split.definitions).map(Item::Row);
        let table = table_of(markdown, piece, &split.definitions).map(Item::Table);
        assert!(row.is_some() || table.is_some(), "{markdown:?}");
        let all = items(&parse(markdown)).into_iter().chain(row).chain(table);
        for item in all {
            let has_formula = match &item {
                Item::Row(row) => row.role == Role::Formula || !row.math.is_empty(),
                Item::Table(table) => table.head.iter().any(|cell| !cell.math.is_empty()),
            };
            assert!(!has_formula, "{markdown:?}: {item:?}");
        }
    }
}
