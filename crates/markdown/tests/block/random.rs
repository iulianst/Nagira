//! The commands on blocks, on random documents and selections.

use std::mem::discriminant;

use crate::command::marked;
use crate::common::{files, nested};
use crate::shown::{letters, shown, words};
use nagira_core::ByteRange;
use nagira_core::newline::dominant;
use nagira_core::replacement::is_inside_crlf;
use nagira_markdown::edit::BlockType::{self, Heading, Paragraph};
use nagira_markdown::edit::{block_type, set_block};
use nagira_markdown::{Piece, PieceKind, Split, split};
use proptest::prelude::*;

const TYPES: [BlockType; 5] = [Paragraph, Heading(1), Heading(2), Heading(3), Heading(6)];

/// The text without the characters that the commands write and take away.
fn kept(text: &str, to: BlockType) -> String {
    let is_marker = |char: char| match to {
        Heading(_) => "#=->\\".contains(char),
        Paragraph => "#=->\\*+.)[]xX".contains(char) || char.is_ascii_digit(),
    };
    text.chars()
        .filter(|char| !char.is_whitespace() && !is_marker(*char))
        .collect()
}

/// What the blocks with something in them show, and their kinds.
fn blocks(text: &str, split: &Split) -> Vec<(ByteRange, PieceKind, String)> {
    let look = |piece: &Piece| (piece.range, piece.kind, words(&shown(text, split, piece)));
    let blocks = split.pieces.iter().map(look);
    // Text that is only a box can become one.
    blocks
        .filter(|(_, _, words)| !kept(words, Paragraph).is_empty())
        .collect()
}

/// Whether the caret is in a block of the type `to`.
fn is_type(text: &str, caret: u32, to: BlockType) -> bool {
    block_type(text, &split(text), caret) == Some(to)
}

/// What is wrong after the command with `range` selected.
fn problem(to: BlockType, text: &str, split: &Split, range: ByteRange) -> Option<String> {
    let shifted = set_block(text, dominant(text), split, range, to)?;
    let made = &shifted.edited.made;
    let Some(after) = made.apply(text) else {
        return Some(format!("{to:?}: the range does not fit in {text:?}"));
    };
    let problem = |what: &str| {
        let (before, after) = (marked(text, range), marked(&after, shifted.range));
        Some(format!("{to:?}: {what}\n{before:?}\n{after:?}"))
    };
    if after == text {
        return problem("nothing changes");
    }
    // A block that was only a marker can be gone.
    let mut with_text = split
        .pieces
        .iter()
        .filter(|piece| !piece.content.is_empty());
    let has_text =
        with_text.any(|piece| piece.content.start <= range.end && range.end <= piece.content.end);
    if range.is_empty() && has_text && !is_type(&after, shifted.range.start, to) {
        return problem("another type");
    }
    let mut pieces = split.clone();
    pieces.update(&after, made);
    if pieces != nagira_markdown::split(&after) {
        return problem("other pieces");
    }
    if pieces.definitions != split.definitions {
        return problem("other definitions");
    }
    if after.matches('\\').count() > text.matches('\\').count() {
        return problem("a new backslash");
    }
    if kept(text, to) != kept(&after, to) {
        return problem("other text");
    }
    for (was, is) in [
        (range.start, shifted.range.start),
        (range.end, shifted.range.end),
    ] {
        if !after.is_char_boundary(is as usize) || is_inside_crlf(&after, is as usize) {
            return problem("an end is inside a character");
        }
        // Text that looks like a marker can become one, and a box shows as text in a heading.
        let words = |text, split, end| {
            let letters = letters(text, split, ByteRange::new(0, end));
            kept(&letters, Paragraph)
        };
        if words(text, split, was) != words(&after, &pieces, is) {
            return problem("an end is elsewhere");
        }
    }
    let (was, is) = (blocks(text, split), blocks(&after, &pieces));
    if was.len() != is.len() {
        return problem("another number of blocks");
    }
    for ((place, kind, text), (_, now, shown)) in was.iter().zip(&is) {
        // Text that looks like a marker can become one.
        let marker = text.strip_suffix(shown.as_str());
        if marker.is_none_or(|marker| !kept(marker, to).is_empty()) {
            return problem("a block shows something else");
        }
        let is_outside = place.end < range.start || range.end < place.start;
        if is_outside && discriminant(kind) != discriminant(now) {
            return problem("another block changed");
        }
    }
    None
}

/// The places in `text` where a selection can end.
fn places(text: &str) -> Vec<usize> {
    let is_place = |at: &usize| text.is_char_boundary(*at) && !is_inside_crlf(text, *at);
    (0..=text.len()).filter(is_place).collect()
}

fn any_problem(text: &str, from: usize, to: usize) -> Option<String> {
    let places = places(text);
    let (from, to) = (places[from % places.len()], places[to % places.len()]);
    let cut = ByteRange::new(from.min(to) as u32, from.max(to) as u32);
    let caret = ByteRange::new(cut.start, cut.start);
    let all = ByteRange::new(0, text.len() as u32);
    let split = split(text);
    let mut runs = TYPES
        .into_iter()
        .flat_map(|to| [cut, caret, all].map(|range| (to, range)));
    runs.find_map(|(to, range)| problem(to, text, &split, range))
}

#[test]
fn files_keep_their_text() {
    for (name, text) in files() {
        let split = split(&text);
        let all = ByteRange::new(0, text.len() as u32);
        for to in TYPES {
            assert_eq!(problem(to, &text, &split, all), None, "{name}");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    fn a_nested_document_keeps_its_text(text in nested(), from in any::<usize>(), to in any::<usize>()) {
        prop_assert_eq!(any_problem(&text, from, to), None);
    }
}
