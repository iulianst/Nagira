//! The random documents have every kind of block in every place, and the checks find what is wrong. All other random
//! tests lean on both.

use std::collections::HashSet;

use nagira_core::ByteRange;
use nagira_core::newline::lines;
use nagira_markdown::{Piece, PieceKind, split};
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;

#[path = "common/blocks.rs"]
mod blocks;
#[path = "common/checks.rs"]
mod checks;
#[path = "common/events.rs"]
mod events;

use blocks::{AROUND, Around, Beside, ENDINGS, Kind, Neighbour, beside, nested};
use checks::{no_new_breaks, only_changed, same_blocks_but};
use events::{events, reads_as};

/// How the first event of a block of this kind starts. `None` for what is no event: a definition, and front matter, which
/// the parser does not know.
const fn first_event(kind: Kind) -> Option<&'static str> {
    Some(match kind {
        Kind::Paragraph | Kind::Formula => "Start(Paragraph",
        Kind::Heading | Kind::Underlined => "Start(Heading",
        Kind::Rule => "Rule",
        Kind::Definition | Kind::FrontMatter => return None,
        Kind::Fence | Kind::OpenFence | Kind::Drawn => "Start(CodeBlock(Fenced",
        Kind::Indented => "Start(CodeBlock(Indented",
        Kind::Html | Kind::OpenHtml => "Start(HtmlBlock",
        Kind::Table => "Start(Table",
        Kind::List => "Start(List",
        Kind::Quote => "Start(BlockQuote",
    })
}

#[test]
fn each_form_is_a_block_of_its_kind() {
    for kind in Kind::ALL {
        for form in kind.forms() {
            let text = format!("{form}\n\nafter");
            if kind == Kind::FrontMatter {
                let pieces = split(&text).pieces;
                assert!(
                    matches!(pieces[0].kind, PieceKind::Code(Some(_))),
                    "{form:?}"
                );
                assert_eq!(&text[pieces[1].range.start as usize..], "after");
                continue;
            }
            let events = events(&text, &[]);
            let first = first_event(kind).unwrap_or("Start(Paragraph");
            assert!(
                events[0].starts_with(first),
                "{kind:?} {form:?} is {events:?}"
            );
            let is_open = matches!(kind, Kind::OpenFence | Kind::OpenHtml);
            let mut after = vec!["Start(Paragraph)".to_owned()];
            after.extend("after".chars().map(|char| format!("{char} ")));
            after.push("End(Paragraph)".to_owned());
            assert_ne!(events.ends_with(&after), is_open, "{form:?}");
            assert_eq!(events == after, first_event(kind).is_none(), "{form:?}");
        }
    }
}

/// Which blocks a document of `beside` has together: the kind of the block itself, whether the other is above, the kind
/// of the other, whether a blank line is between them, what is around the two, and the line ending.
type Pair = (Kind, bool, Kind, bool, [bool; 2], &'static str);

/// Whether a quote and whether an item is around the block.
fn containers(around: Around) -> [bool; 2] {
    let markers = around.first;
    [markers.contains('>'), markers.contains(['-', '.'])]
}

/// The lines of `part` without `first` before the first one and `rest` before all others. A blank line has them without
/// the space at their end.
fn bare(part: &str, first: &str, rest: &str, ending: &str) -> String {
    let line = |(index, line): (usize, &str)| {
        let prefix = if index == 0 { first } else { rest };
        if line == prefix.trim_end() {
            return String::new();
        }
        let own = line.strip_prefix(prefix);
        own.unwrap_or_else(|| panic!("{line:?} does not start with {prefix:?} in {part:?}"))
            .to_owned()
    };
    let lines: Vec<_> = part.split(ending).enumerate().map(line).collect();
    lines.join("\n")
}

/// Checks that the document is what it says it is: the block at its range, with the two others right beside it.
fn check_beside(kind: Kind, doc: &Beside) {
    let (start, end) = (doc.block.start as usize, doc.block.end as usize);
    let Around { first, rest } = doc.around;
    let block = [rest, &doc.text[start..end]].concat();
    let block = bare(&block, rest, rest, doc.ending);
    assert!(
        kind.forms().contains(&block.as_str()),
        "{block:?} in {doc:?}"
    );
    let gap = |neighbour: &Neighbour| if neighbour.is_apart { "\n\n" } else { "\n" };
    let (marker, outer) = if doc.above.is_inside {
        (rest, [first, rest])
    } else {
        (first, ["", ""])
    };
    // The line of the block has its markers in full: without them it is outside of the quote or item.
    let above = doc.text[..start].strip_suffix(&[doc.ending, marker].concat());
    let above = above.unwrap_or_else(|| panic!("no {marker:?} before the block in {doc:?}"));
    assert_eq!(
        bare(above, outer[0], outer[1], doc.ending) + "\n",
        format!("{}{}", doc.above.form, gap(&doc.above)),
        "{doc:?}"
    );
    let prefix = if doc.below.is_inside { rest } else { "" };
    let below = &doc.text[end..];
    let below = [prefix, below.strip_suffix(doc.ending).unwrap_or(below)].concat();
    assert_eq!(
        bare(&below, prefix, prefix, doc.ending),
        format!("{}{}", gap(&doc.below), doc.below.form),
        "{doc:?}"
    );
}

#[test]
fn every_kind_of_block_is_right_beside_every_other() {
    const DOCUMENTS: usize = 15_000;
    let mut runner = TestRunner::deterministic();
    let mut inside: HashSet<Pair> = HashSet::new();
    let mut outside = HashSet::new();
    for kind in Kind::ALL {
        let documents = beside(kind.any());
        for _ in 0..DOCUMENTS {
            let doc = documents
                .new_tree(&mut runner)
                .expect("a document")
                .current();
            check_beside(kind, &doc);
            for (is_above, other) in [(true, &doc.above), (false, &doc.below)] {
                let around = containers(doc.around);
                if other.is_inside {
                    let pair = (
                        kind,
                        is_above,
                        other.kind,
                        other.is_apart,
                        around,
                        doc.ending,
                    );
                    inside.insert(pair);
                } else {
                    outside.insert((kind, is_above, other.kind, other.is_apart, around));
                }
            }
        }
    }
    let kinds = Kind::ALL.len();
    let places = AROUND
        .map(containers)
        .into_iter()
        .collect::<HashSet<_>>()
        .len();
    assert_eq!(places, 4, "none, a quote, an item, and both");
    assert_eq!(outside.len(), kinds * 2 * kinds * 2 * places);
    assert_eq!(inside.len(), kinds * 2 * kinds * 2 * places * ENDINGS.len());
}

#[test]
fn the_quotes_and_items_around_a_block_go_on_to_its_end() {
    for around in AROUND {
        let text = format!("{}a\n{1}\n{1}b\n{1}\n{1}c", around.first, around.rest);
        let events = events(&text, &[]);
        let count = |start: &str| {
            events
                .iter()
                .filter(|event| event.starts_with(start))
                .count()
        };
        assert_eq!(count("Start(Paragraph"), 3, "{text:?}");
        let [is_quote, is_item] = containers(around).map(usize::from);
        assert_eq!(
            [count("Start(BlockQuote"), count("Start(Item")],
            [is_quote, is_item],
            "{text:?}"
        );
        let last = events.iter().rposition(|event| event == "End(Paragraph)");
        let end = events
            .iter()
            .position(|event| event.starts_with("End(Item") || event.starts_with("End(BlockQuote"));
        assert!(end.is_none() || last < end, "{text:?}");
    }
}

/// Whether the parser reads a block of `kind` as `piece`.
const fn is_read_as(kind: Kind, piece: PieceKind) -> bool {
    match piece {
        PieceKind::Paragraph => matches!(kind, Kind::Paragraph | Kind::Formula),
        PieceKind::Heading(_) => matches!(kind, Kind::Heading | Kind::Underlined),
        PieceKind::Code(None) => matches!(kind, Kind::Indented),
        PieceKind::Code(Some(fence)) if fence.closed => matches!(kind, Kind::Fence | Kind::Drawn),
        PieceKind::Code(_) => matches!(kind, Kind::OpenFence),
        PieceKind::Html => matches!(kind, Kind::Html | Kind::OpenHtml),
        PieceKind::Table => matches!(kind, Kind::Table),
        PieceKind::Rule => matches!(kind, Kind::Rule),
        PieceKind::Source => matches!(kind, Kind::Definition),
        PieceKind::Empty | PieceKind::Cell => false,
    }
}

/// Whether a piece is `form`, with only the markers and indents of quotes and items before its lines and blank lines
/// below. The kind alone does not tell that: a paragraph above a `---` is a heading too, and a cut fence is open.
fn is_form(text: &str, piece: &Piece, form: &str) -> bool {
    let is_marker = |char: char| " \t>-*+.".contains(char) || char.is_ascii_digit();
    let source = &text[piece.range.start as usize..piece.range.end as usize];
    let mut source = lines(source).map(|(line, _)| line);
    let is_there = form.split('\n').all(|own| {
        let before = source.next().and_then(|line| line.strip_suffix(own));
        before.is_some_and(|before| before.chars().all(is_marker))
    });
    is_there && source.all(|line| line.trim_matches([' ', '\t', '>']).is_empty())
}

#[test]
fn nested_documents_have_every_form_of_block_in_quotes_and_items() {
    const DOCUMENTS: usize = 5_000;
    let mut runner = TestRunner::deterministic();
    let documents = nested();
    // The nesting makes quotes and lists, and front matter is only at the start of a document.
    let kinds = Kind::ALL
        .into_iter()
        .filter(|kind| !matches!(kind, Kind::List | Kind::Quote | Kind::FrontMatter));
    let mut found = HashSet::new();
    for _ in 0..DOCUMENTS {
        let text = documents
            .new_tree(&mut runner)
            .expect("a document")
            .current();
        for piece in &split(&text).pieces {
            let has_quote = piece.quotes() > 0;
            let has_item = piece.levels.len() > piece.quotes();
            for kind in kinds.clone().filter(|kind| is_read_as(*kind, piece.kind)) {
                let forms = kind.forms().iter();
                let forms = forms.filter(|form| is_form(&text, piece, form));
                found.extend(forms.map(|form| (kind, *form, has_quote, has_item)));
            }
        }
    }
    let count: usize = kinds.map(|kind| kind.forms().len()).sum();
    assert_eq!(found.len(), count * 4, "{found:?}");
}

#[test]
fn bytes_that_change_outside_the_allowed_ranges_are_found() {
    let is_fine = |after: &str, allowed: &[(u32, u32)]| {
        let allowed: Vec<_> = allowed
            .iter()
            .map(|&(start, end)| ByteRange::new(start, end))
            .collect();
        only_changed("one\r\ntwo\r\none\r\n", after, &allowed).is_ok()
    };
    let same = "one\r\ntwo\r\none\r\n";
    assert!(is_fine(same, &[]) && is_fine(same, &[(5, 8)]) && is_fine(same, &[(0, 0), (15, 15)]));
    assert!(is_fine("one\r\n**2**\r\none\r\n", &[(5, 8)]));
    assert!(is_fine("one\r\n*two*\r\none\r\n", &[(5, 5), (8, 8)]));
    assert!(is_fine("\r\ntwo\r\n1\r\n", &[(0, 3), (10, 13)]));
    assert!(!is_fine("one\ntwo\r\none\r\n", &[]), "a line ending");
    assert!(
        !is_fine("one\r\n**2**\none\r\n", &[(5, 8)]),
        "one right below"
    );
    assert!(!is_fine("one\r\ntwo\r\none", &[(5, 8)]), "one at the end");
    assert!(
        !is_fine("one\r\none\r\n", &[(5, 8)]),
        "two places have the same bytes"
    );
    assert!(
        !is_fine("one\r\n*wo*\r\none\r\n", &[(5, 5), (8, 8)]),
        "between two ranges"
    );
    assert!(
        !is_fine("one\r\n\r\ntwone\r\n", &[(5, 5), (8, 8)]),
        "another order"
    );
}

#[test]
fn a_line_break_of_another_kind_is_found() {
    assert!(no_new_breaks("a\r\nb\nc\r", "ab\nc\r").is_ok());
    assert!(no_new_breaks("a\r\nb", "a\nb").is_err());
    assert!(no_new_breaks("a\r\nb\nc", "a\nb\r\nc").is_err());
    assert!(no_new_breaks("a\nb", "a\n\nb").is_err());
}

#[test]
fn a_block_that_changes_beside_the_edited_one_is_found() {
    let before = "# a\n\nb\n\n1. c\n2. d\n";
    let is_fine = |after: &str| same_blocks_but(before, after, 1..2).is_ok();
    assert!(is_fine(before) && is_fine("# a\n\n**b**\n\n1. c\n2. d\n"));
    assert!(is_fine("# a\n\n1. c\n2. d\n"), "it can go");
    assert!(
        is_fine("# a\n\nb\n\nx\n\n4. c\n5. d\n"),
        "or be two, and other numbers count the same"
    );
    assert!(!is_fine("## a\n\nb\n\n1. c\n2. d\n"), "another heading");
    assert!(!is_fine("# a\n\nb\n\nc\n2. d\n"), "no item");
    assert!(!is_fine("# a\n\nb\n\n1. c\nd\n"), "two that joined");
    assert!(!is_fine("# a\n\nb\n\n> 1. c\n> 2. d\n"), "in a quote");
    assert!(
        !is_fine("# a\n\n```\nb\n\n1. c\n2. d\n"),
        "in the edited one"
    );
    assert!(!is_fine("# a\n\nb\n\n1. c\n2. [ ] d\n"), "a task");
    let code = "b\n\n``` rs\nc\n```\n";
    assert!(
        same_blocks_but(code, &code.replace("rs", "js"), 0..1).is_err(),
        "another language"
    );
}

#[test]
fn another_reading_is_found() {
    let text = "a *b*\nc\n\n- **[d](u) e**\n";
    let is_same = |after: &str, left_out: &[&str]| reads_as(after, text, left_out).is_ok();
    assert!(is_same("a _b_\r\nc\r\n* **[d](u)** __e__", &[]));
    assert!(
        !is_same("a *b*\nc\n\n- **[d](u)** e\n", &[]),
        "a letter without its mark"
    );
    assert!(
        !is_same("a *b*\nc\n\n- **[d](v) e**\n", &[]),
        "another address"
    );
    assert!(
        !is_same("a *b*  \nc\n\n- **[d](u) e**\n", &[]),
        "a hard line break"
    );
    assert!(
        !is_same("a *b*\nc", &[]) && !is_same(&format!("{text}\nf"), &[]),
        "less and more"
    );
    assert!(is_same("a *b*\nc\n\n- [d](u) **e**\n", &["Strong"]));
    assert!(
        !is_same("a b\nc\n\n- [d](u) **e**\n", &["Strong"]),
        "another mark than the one left out"
    );
    assert!(is_same("a *b*\nc\n\n- **d e**\n", &["Link"]));
    assert!(reads_as("x <b>", "x \\<b>", &[]).is_err(), "HTML of text");
    assert!(
        reads_as("x <b>", "x `<b>`", &["Code"]).is_err(),
        "HTML of code"
    );
    assert!(reads_as("a ![](u)", "a", &[]).is_err(), "an empty image");
    assert!(
        reads_as("\ta b", "\ta\n\tb", &[]).is_err(),
        "joined lines of code"
    );
    assert!(is_same("`a` *b*\nc\n\n- **[d](u) e**\n", &["Code"]));
}
