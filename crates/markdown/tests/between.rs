//! Copying what is selected over several blocks.

#[path = "common/bare.rs"]
mod bare;
mod common;
#[path = "common/math.rs"]
mod math;
#[path = "common/shown.rs"]
mod reading;

use bare::{has_bare_line, is_bare};
use common::{files, nested, nested_with};
use math::with_math;
use nagira_core::ByteRange;
use nagira_core::newline::{LineEnding, dominant};
use nagira_core::replacement::is_inside_crlf;
use nagira_markdown::edit::{read, source_between};
use nagira_markdown::{Level, Piece, PieceKind, Split, split};
use proptest::prelude::*;
use reading::{letters, shown, words};

/// What is copied of the text between `«` and `»`.
fn copied(marked: &str) -> String {
    let start = marked.find('«').expect("a start");
    let text = marked.replacen('«', "", 1);
    let end = text.find('»').expect("an end");
    let text = text.replacen('»', "", 1);
    let split = split(&text);
    let range = ByteRange::new(start as u32, end as u32);
    source_between(&text, LineEnding::Lf, &split, range)
}

#[test]
fn a_block_that_is_cut_comes_without_its_marker_and_a_whole_one_with_it() {
    for (marked, expected) in [
        ("# «One\n\ntwo»\n", "# One\n\ntwo"),
        ("# O«ne\n\nt»wo\n", "ne\n\nt"),
        ("- o«ne\n- two\n- th»ree\n", "ne\n- two\n- th"),
        ("- «one\n- two»\n- three\n", "- one\n- two"),
        ("1. o«ne\n2. two»\n", "ne\n\n2. two"),
        ("a **b«c** d\n\n*e»f*\n", "**c** d\n\n*e*"),
        ("Ti«tle\n===\n\nOth»er\n---\n", "tle\n\nOth\n---"),
        ("one«\n\ntwo»\n", "two"),
        ("one«\n\n»two\n", ""),
        ("«one\n\n- »\n- two\n", "one\n\n- "),
    ] {
        assert_eq!(copied(marked), expected, "{marked:?}");
    }
}

#[test]
fn quotes_and_indent_around_the_first_block_go() {
    for (marked, expected) in [
        ("a«  \n      b\n\nc»\n", "  \nb\n\nc"),
        ("a«\n      b» c\n", "\nb"),
        ("a«\n  \u{a0}b» c\n", "\n\u{a0}b"),
        ("- a\n\n  «<b>\n  >\n<i>»\n", "<b>\n>\n\n<i>"),
        ("> ```\n«a\n\nb»\n", "a\n\nb"),
        ("1. a\n   - «b\n\n  c»\n", "- b\n\nc"),
        ("1. a\n   - «b\n\n  # c»\n", "- b\n\n# c"),
        ("> o«ne\n>\n> two\n> more»\n", "ne\n\ntwo\nmore"),
        (
            "> - «one\n>   - two\n>\n> three»\n",
            "- one\n  - two\n\nthree",
        ),
        ("- a\n\n  «b\n\n  c»\n", "b\n\nc"),
        ("- a\n  - «b\n- c»\n", "- b\n- c"),
        ("> «a\n\nb»\n", "a\n\nb"),
        ("> a«b\n---\n\nc»\n", "b\n\n---\n\nc"),
        ("- a\n  > b«c\n  > d\n\n  e»\n", "c\nd\n\ne"),
    ] {
        assert_eq!(copied(marked), expected, "{marked:?}");
    }
}

#[test]
fn code_that_is_cut_gets_its_fences() {
    for (marked, expected) in [
        ("```rs\none\nt«wo\n```\n\nend»\n", "```rs\nwo\n```\n\nend"),
        ("«a\n\n```rs\none\ntw»o\n```\n", "a\n\n```rs\none\ntw\n```"),
        ("«a\n\n```rs\none\n»two\n```\n", "a\n\n```rs\none\n```"),
        ("> «a\n>\n> ~~~\n> on»e\n> ~~~\n", "a\n\n~~~\non\n~~~"),
        ("«a\n\n- ```\n  on»e\n  ```\n", "a\n\n- ```\n  on\n  ```"),
        ("> ```\n> o«ne\n\nend»\n", "```\nne\n```\n\nend"),
        ("    on«e\n    two\n\nend»\n", "    e\n    two\n\nend"),
        ("«a\n\n    one\n    tw»o\n", "a\n\n    one\n    tw"),
        ("```\non«e\ntw»o\n```\n", "e\ntw"),
    ] {
        assert_eq!(copied(marked), expected, "{marked:?}");
    }
}

#[test]
fn a_table_and_a_rule_come_whole_or_not_at_all() {
    let table = "| a |\n|---|\n| b |";
    assert_eq!(
        copied(&format!("«one\n\n{table}\n\n---\n\ntwo»\n")),
        format!("one\n\n{table}\n\n---\n\ntwo")
    );
    assert_eq!(copied(&format!("one\n\n«{table}»\n\ntwo\n")), table);
    assert_eq!(copied("«one\n\n| a |\n|-»--|\n| b |\n"), "one");
}

/// What reads differently when the text between two places is copied and pasted.
fn lost(text: &str, from: usize, to: usize) -> Option<String> {
    // The caret is never inside a CRLF.
    let places: Vec<usize> = (0..=text.len())
        .filter(|&at| text.is_char_boundary(at) && !is_inside_crlf(text, at))
        .collect();
    let (from, to) = (places[from % places.len()], places[to % places.len()]);
    let (mut from, mut to) = (from.min(to) as u32, from.max(to) as u32);
    let pieces = split(text);
    // The caret is never in a drawn block.
    for piece in pieces.pieces.iter().filter(|piece| piece.is_drawn(text)) {
        let ByteRange { start, end } = piece.range;
        from = if start < from && from < end {
            end
        } else {
            from
        };
        to = if start < to && to < end { start } else { to };
    }
    let range = ByteRange::new(from.min(to), to);
    let copy = source_between(text, dominant(text), &pieces, range);
    let odd = ["]: ", "<", "open", "===", "```>", "|", "~~~"];
    // Nothing is escaped, so text that looks like a marker is one when it comes first. A block that is cut comes without
    // its own marker.
    let first = copy.split_whitespace().next().unwrap_or_default();
    let is_start = |piece: &Piece| {
        piece.range.start <= range.start
            && range.start <= piece.content.start
            && piece.content.end <= range.end
    };
    let is_marker = first.trim_start_matches(|char: char| char.is_ascii_digit());
    let is_marker =
        ["+", "*", "-", "#", "##", ">", "."].contains(&is_marker) || first.starts_with("```");
    if is_marker && !pieces.pieces.iter().any(is_start) {
        return None;
    }
    // Lines out of one block of code come without what makes them code. Of another block, only marks that
    // are hidden may be selected.
    let is_touched =
        |piece: &&Piece| piece.range.start < range.end && range.start < piece.range.end;
    let shows = |piece: &Piece| {
        let reading = read(text, piece, &pieces.definitions);
        let mut shown = reading.shown.iter().map(|shown| &shown.range);
        shown.any(|at| at.start < range.end as usize && (range.start as usize) < at.end)
    };
    let mut touched = pieces.pieces.iter().filter(is_touched);
    if touched.all(|piece| {
        matches!(
            piece.kind,
            PieceKind::Code(_) | PieceKind::Rule | PieceKind::Empty
        ) || !shows(piece)
    }) {
        return None;
    }
    let is_bare = |piece: &Piece| {
        piece.range.start < range.end && range.start < piece.range.end && has_bare_line(text, piece)
    };
    if odd.iter().any(|odd| text.contains(odd)) || pieces.pieces.iter().any(is_bare) {
        return None;
    }
    let all = ByteRange::new(0, copy.len() as u32);
    let copied = letters(&copy, &split(&copy), all);
    let expected = letters(text, &pieces, range);
    let selected = &text[range.start as usize..range.end as usize];
    (copied != expected)
        .then(|| format!("{copied:?} not {expected:?}: {copy:?} of {selected:?} in {text:?}"))
}

/// The same as `compared`, for two pieces of a document in which nothing around them says what they are.
fn difference(text: &str, from: usize, to: usize) -> Option<String> {
    // What these are depends on lines that are not selected: a definition, or the end of the quote or
    // item that closes them.
    let odd = ["]: ", "<!--", "open", "===", "```>"];
    if odd.iter().any(|odd| text.contains(odd)) {
        return None;
    }
    let pieces = split(text);
    let count = pieces.pieces.len().max(1);
    let (from, to) = (
        (from % count).min(to % count),
        (from % count).max(to % count),
    );
    // An empty block of code that a quote ends is where the text after it starts.
    if from == to || pieces.pieces[from].content.start >= pieces.pieces[from].range.end {
        return None;
    }
    let selected = &pieces.pieces[from..=to];
    // Nothing is escaped, so text that looks like a marker can become one.
    let is_like_marker = |piece: &Piece| {
        let words = &text[piece.content.start as usize..];
        piece.kind == PieceKind::Paragraph
            && (words.starts_with(['+', '-', '*', '1', '<']) || words.starts_with("~~~"))
    };
    let is_odd = |piece: &Piece| has_bare_line(text, piece) || is_like_marker(piece);
    if selected.iter().any(is_odd) {
        return None;
    }
    // Whether code by indent is in the item above it depends on columns that the copy does not have.
    let is_moved = |pair: &[Piece]| {
        pair[1].kind == PieceKind::Code(None) && pair[1].levels.len() != pair[0].levels.len()
    };
    if pieces.pieces[from.saturating_sub(1)..=to]
        .windows(2)
        .any(is_moved)
    {
        return None;
    }
    compared(text, &pieces, from, to)
}

/// What reads differently when the blocks from one piece to another are copied and pasted into an empty
/// document.
fn compared(text: &str, pieces: &Split, from: usize, to: usize) -> Option<String> {
    let has_text = |piece: &Piece| !is_bare(text, piece);
    let (first, last) = (&pieces.pieces[from], &pieces.pieces[to]);
    let whole = ByteRange::new(
        if has_text(first) {
            first.content.start
        } else {
            first.range.start
        },
        if has_text(last) {
            last.content.end
        } else {
            last.range.end
        },
    );
    let copy = source_between(text, dominant(text), pieces, whole);
    let again = split(&copy);
    let expected = blocks(text, pieces, from, to);
    let copied = blocks(&copy, &again, 0, again.pieces.len().saturating_sub(1));
    (copied != expected).then(|| format!("{copy:?} of {text:?}: {copied:?}, not {expected:?}"))
}

/// What the pieces from one to another are, how many items start in them, and what they show.
fn blocks(
    text: &str,
    split: &Split,
    from: usize,
    to: usize,
) -> Vec<(std::mem::Discriminant<PieceKind>, usize, String)> {
    let mut all: Vec<(_, usize, String)> = Vec::new();
    let mut empty = 0;
    for piece in split.pieces.iter().take(to + 1).skip(from) {
        let starts = |level: &&Level| matches!(level, Level::Item(item) if item.starts);
        let items = piece.levels.iter().filter(starts).count() + empty;
        empty = 0;
        // An empty quote goes with its markers. Whether an empty item has a block of its own depends on
        // the blank lines in the rest of the list.
        if piece.kind == PieceKind::Empty {
            empty = items;
            continue;
        }
        let kind = std::mem::discriminant(&piece.kind);
        let words = words(&shown(text, split, piece));
        // Two blocks of indented code that meet are one.
        let is_indented = piece.kind == PieceKind::Code(None) && items == 0;
        match all.last_mut() {
            Some((last, _, before)) if is_indented && *last == kind => {
                *before = [before, words.as_str()].join(" ");
            }
            _ => all.push((kind, items, words)),
        }
    }
    all
}

#[test]
fn the_blocks_of_a_file_read_the_same() {
    for (name, text) in files() {
        let pieces = split(&text);
        let count = pieces.pieces.len();
        for (from, to) in [(0, count.saturating_sub(1)), (count / 3, count / 2)] {
            if from < to {
                assert_eq!(compared(&text, &pieces, from, to), None, "{name}");
            }
        }
    }
}

/// No line is as far down as this, so none is without its markers.
const NONE: std::ops::Range<usize> = 1000..1001;

#[test]
fn a_number_that_is_cut_from_an_item_may_become_a_marker() {
    let text = "- [ ]\n  123. \\*q*\n";
    assert_eq!(lost(text, 0, 12), None);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// Whole blocks from one to another read the same when they are pasted into an empty document.
    #[test]
    fn whole_blocks_read_the_same(text in nested_with(NONE), from in any::<usize>(), to in any::<usize>()) {
        prop_assert_eq!(difference(&text, from, to), None);
        prop_assert_eq!(difference(&with_math(&text), from, to), None);
    }

    /// Exactly the letters that are selected are copied, wherever the selection starts and ends.
    #[test]
    fn a_cut_block_keeps_its_letters(text in nested_with(NONE), from in any::<usize>(), to in any::<usize>()) {
        prop_assert_eq!(lost(&text, from, to), None);
        prop_assert_eq!(lost(&with_math(&text), from, to), None);
    }

    /// Any document can be cut anywhere.
    #[test]
    fn what_is_cut_from_any_document_is_text(text in nested(), from in any::<usize>(), to in any::<usize>()) {
        lost(&text, from, to);
    }
}

#[test]
fn front_matter_that_is_cut_is_code_that_closes() {
    for (marked, expected) in [
        ("---\nti«tle: x\n---\n\nne»xt\n", "```\ntle: x\n```\n\nne"),
        ("---\na: b\nc«: d\n---\n# ne»xt\n", "```\n: d\n```\n# ne"),
    ] {
        assert_eq!(copied(marked), expected, "{marked:?}");
    }
}

#[test]
fn long_code_that_is_cut_keeps_its_lines() {
    let lines = "key: value\n".repeat(200);
    for (above, below, closing) in [
        ("---\nx«: y\n", "---\n\nne»xt\n", "```\n\nne"),
        ("```\nx«: y\n", "```\n\nne»xt\n", "```\n\nne"),
        ("- ```\n  x«: y\n", "  ```\n\n  ne»xt\n", "```\n\nne"),
    ] {
        let is_item = above.starts_with("- ");
        let own = if is_item {
            lines.replace("key", "  key")
        } else {
            lines.clone()
        };
        let copied = copied(&format!("{above}{own}{below}"));
        let expected = format!("```\n: y\n{lines}{closing}");
        let same = copied
            .bytes()
            .zip(expected.bytes())
            .take_while(|(a, b)| a == b);
        let same = same.count();
        let rest = |text: &str| text[same..].chars().take(40).collect::<String>();
        assert_eq!(rest(&copied), rest(&expected), "{above:?} at {same}");
    }
}
