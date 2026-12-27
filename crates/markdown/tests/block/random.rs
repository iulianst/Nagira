//! The commands on blocks, on random documents and selections.

use std::collections::HashSet;
use std::mem::discriminant;

use crate::checks::{only_changed, same_blocks_but};
use crate::command::marked;
use crate::common::blocks::{Kind, beside};
use crate::common::{files, nested};
use nagira_core::ByteRange;
use nagira_core::newline::{dominant, lines};
use nagira_core::replacement::is_inside_crlf;
use nagira_markdown::edit::BlockType::{
    self, BulletList, Code, Heading, NumberedList, Paragraph, Quote, TaskList,
};
use nagira_markdown::edit::{block_state, block_type, set_block};
use nagira_markdown::{Piece, PieceKind, Place, Split, split};
use proptest::prelude::*;

use crate::shown::{letters, shown, words};

const TYPES: [BlockType; 9] = [
    Paragraph,
    Heading(1),
    Heading(2),
    Heading(3),
    BulletList,
    NumberedList,
    TaskList,
    Quote,
    Code,
];

/// The text without the characters that the commands write and take away.
fn kept(text: &str, to: BlockType) -> String {
    let is_marker = |char: char| match to {
        Heading(_) => "#=->\\".contains(char),
        Quote => char == '>',
        _ => "#=->\\*+.)[]xX".contains(char) || char.is_ascii_digit(),
    };
    let is_fence = |line: &&str| {
        let line = line.trim_start_matches(|char: char| char.is_whitespace() || is_marker(char));
        line.starts_with("```") || line.starts_with("~~~")
    };
    text.split(['\r', '\n'])
        .filter(|line| !matches!(to, Paragraph | Code) || !is_fence(line))
        .flat_map(str::chars)
        .filter(|char| !char.is_whitespace() && !is_marker(*char))
        .collect()
}

/// What the blocks with something in them show, and their kinds.
fn blocks(text: &str, split: &Split) -> Vec<(ByteRange, PieceKind, String)> {
    let look = |piece: &Piece| (piece.range, piece.kind, words(&shown(text, split, piece)));
    let blocks = split.pieces.iter().map(look);
    // Text that is only a box can become one.
    blocks
        .filter(|(_, _, words)| !kept(words, BulletList).is_empty())
        .collect()
}

/// Whether the command makes other text of what is in `range`: code of Markdown, or Markdown of code.
fn is_read_anew(to: BlockType, split: &Split, range: ByteRange) -> bool {
    let is_in = |piece: &&Piece| piece.range.start <= range.end && range.start <= piece.range.end;
    let mut inside = split.pieces.iter().filter(is_in);
    match to {
        Code => true,
        Paragraph => inside.any(|piece| matches!(piece.kind, PieceKind::Code(_))),
        _ => false,
    }
}

/// `range` with all of the lists and quotes that it is in.
fn whole(split: &Split, range: ByteRange) -> ByteRange {
    let pieces = &split.pieces;
    let is_top = |piece: &&Piece, end: Place| {
        piece.levels.is_empty() && (piece.place == Place::Only || piece.place == end)
    };
    let mut before = pieces
        .iter()
        .rev()
        .filter(|piece| is_top(piece, Place::Last));
    let mut after = pieces.iter().filter(|piece| is_top(piece, Place::First));
    // A caret at the end of the text is in the last block.
    let last = pieces.last().map_or(0, |piece| piece.range.end);
    let start = before.find(|piece| piece.range.end <= range.start && piece.range.end < last);
    let end = after.find(|piece| piece.range.start > range.end);
    ByteRange::new(
        start.map_or(0, |piece| piece.range.end),
        end.map_or(u32::MAX, |piece| piece.range.start),
    )
}

/// Whether `after` ends with the lines of `below`, with only blank lines between them.
fn has_only_blank_lines_more(below: &str, after: &str) -> bool {
    let (below, after): (Vec<_>, Vec<_>) = (lines(below).collect(), lines(after).collect());
    let mut after = after.into_iter().rev();
    below.into_iter().rev().all(|line| {
        let is_blank = |line: &str| line.trim_matches([' ', '\t', '>']).is_empty();
        let found = after.find(|other| *other == line || !is_blank(other.0));
        found == Some(line)
    })
}

/// What is wrong outside of `around`, the lists and quotes that the command is in, or with the line breaks.
fn outside_problem(text: &str, split: &Split, around: ByteRange, after: &str) -> Option<String> {
    let around = ByteRange::new(around.start, around.end.min(all(text).end));
    let pieces = &split.pieces;
    // Known issue 141: blocks further down can get a blank line above them too.
    let below = pieces.iter().map(|piece| piece.range.start);
    let below = below.filter(|start| *start > around.end);
    let allowed: Vec<_> = [around]
        .into_iter()
        .chain(below.map(|start| ByteRange::new(start, start)))
        .collect();
    let first = pieces.partition_point(|piece| piece.range.end <= around.start);
    let last = pieces.partition_point(|piece| piece.range.start < around.end);
    let same = only_changed(text, after, &allowed)
        .and_then(|()| same_blocks_but(text, after, first..last));
    if let Err(what) = same {
        return Some(what);
    }
    let mut known: HashSet<_> = lines(text).map(|(_, ending)| ending).collect();
    known.extend(["", dominant(text).as_str()]);
    let what = if !has_only_blank_lines_more(&text[around.end as usize..], after) {
        "more than blank lines below"
    } else if !lines(after).all(|(_, ending)| known.contains(ending)) {
        "another line break"
    } else {
        return None;
    };
    Some(format!("{what}:\n{text:?}\n{after:?}"))
}

/// What is wrong after the command with `range` selected.
fn problem(to: BlockType, text: &str, split: &Split, range: ByteRange) -> Option<String> {
    let shifted = set_block(text, dominant(text), split, range, to)?;
    let made = &shifted.edited.made;
    let Some(after) = made.apply(text) else {
        return Some(format!("{to:?}: the range does not fit in {text:?}"));
    };
    if let Some(what) = outside_problem(text, split, whole(split, range), &after) {
        return Some(format!("{to:?} at {range:?}: {what}"));
    }
    let mut pieces = split.clone();
    pieces.update(&after, made);
    let is_anew = is_read_anew(to, split, range);
    let what = if after == text {
        Some("nothing changes")
    } else if pieces != nagira_markdown::split(&after) {
        Some("other pieces")
    } else if pieces.definitions != split.definitions {
        Some("other definitions")
    } else if after.matches('\\').count() > text.matches('\\').count() {
        Some("a new backslash")
    } else if kept(text, to) != kept(&after, to) {
        Some("other text")
    } else if !is_anew && !has_same_ends(text, split, range, &after, &pieces, shifted.range) {
        Some("an end is elsewhere")
    } else if is_anew {
        other_around(text, split, whole(split, range), &after, &pieces)
    } else {
        other_block(to, (text, split), range, &after, &pieces)
    };
    let what = what.or_else(|| other_type(to, (text, split), range, &after, shifted.range))?;
    let (before, after) = (marked(text, range), marked(&after, shifted.range));
    Some(format!("{to:?}: {what}\n{before:?}\n{after:?}"))
}

fn has_same_ends(
    text: &str,
    split: &Split,
    range: ByteRange,
    after: &str,
    pieces: &Split,
    now: ByteRange,
) -> bool {
    // Text that looks like a marker can become one, and a box shows as text in a heading.
    let words = |text, split, end| {
        let letters = letters(text, split, ByteRange::new(0, end));
        kept(&letters, BulletList)
    };
    [(range.start, now.start), (range.end, now.end)]
        .into_iter()
        .all(|(was, is)| {
            after.is_char_boundary(is as usize)
                && !is_inside_crlf(after, is as usize)
                && words(text, split, was) == words(after, pieces, is)
        })
}

/// What is wrong when all blocks still show what they did.
fn other_block(
    to: BlockType,
    (text, split): (&str, &Split),
    range: ByteRange,
    after: &str,
    pieces: &Split,
) -> Option<&'static str> {
    let (was, is) = (blocks(text, split), blocks(after, pieces));
    // A paragraph further down in an item stands for that item.
    let range = match to {
        BulletList | NumberedList | TaskList => whole(split, range),
        _ => range,
    };
    if was.len() != is.len() {
        return Some("another number of blocks");
    }
    was.iter()
        .zip(&is)
        .find_map(|((place, kind, text), (_, now, shown))| {
            // Text that looks like a marker can become one.
            let marker = text.strip_suffix(shown.as_str());
            let is_outside = place.end < range.start || range.end < place.start;
            if marker.is_none_or(|marker| !kept(marker, to).is_empty()) {
                Some("a block shows something else")
            } else if is_outside && discriminant(kind) != discriminant(now) {
                Some("another block changed")
            } else {
                None
            }
        })
}

/// What is wrong with the blocks outside of `range`.
fn other_around(
    text: &str,
    split: &Split,
    range: ByteRange,
    after: &str,
    pieces: &Split,
) -> Option<&'static str> {
    let look = |(_, kind, words): (ByteRange, PieceKind, String)| (discriminant(&kind), words);
    let was = blocks(text, split);
    let above = was.iter().take_while(|block| block.0.end <= range.start);
    let above = above.count();
    let below = was
        .iter()
        .filter(|block| block.0.start >= range.end)
        .count();
    let was: Vec<_> = was.into_iter().map(look).collect();
    let is: Vec<_> = blocks(after, pieces).into_iter().map(look).collect();
    let is_same = is.starts_with(&was[..above]) && is.ends_with(&was[was.len() - below..]);
    (!is_same).then_some("another block changed")
}

/// What is wrong when the block with the caret did not become what it should.
fn other_type(
    to: BlockType,
    (text, split): (&str, &Split),
    range: ByteRange,
    after: &str,
    now: ByteRange,
) -> Option<&'static str> {
    // A block that was only a marker can be gone, the blank lines at the end of a block stay outside, and text that
    // looks like a marker can become one.
    let has_text = split.pieces.iter().any(|piece| {
        let own = &text[piece.content.start as usize..piece.content.end as usize];
        let end =
            piece.content.start as usize + own.trim_end_matches([' ', '\t', '\r', '\n', '>']).len();
        piece.content.start <= range.end
            && range.end as usize <= end
            && !own.starts_with(|char: char| "-+*[".contains(char) || char.is_ascii_digit())
            && !own.trim().is_empty()
    });
    let is_off = !matches!(to, Paragraph | Heading(_)) && block_state(text, split, range, to).is_on;
    if !range.is_empty() || !has_text || is_off || is_read_anew(to, split, range) && to != Code {
        return None;
    }
    let split = nagira_markdown::split(after);
    let is_on = match to {
        // Without its marker, the text of an item can still be in another one that starts there.
        Paragraph => block_type(after, &split, now.start) == Some(to),
        // When the first of two boxes goes, the second is one.
        BulletList | NumberedList if text.matches("[ ]").count() > 1 => true,
        _ => block_state(after, &split, now, to).is_on,
    };
    (!is_on).then_some("another type")
}

fn all(text: &str) -> ByteRange {
    ByteRange::new(0, text.len() as u32)
}

/// The places in `range` of `text` where a selection can end.
fn places(text: &str, range: ByteRange) -> Vec<usize> {
    let is_place = |at: &usize| text.is_char_boundary(*at) && !is_inside_crlf(text, *at);
    let all = range.start as usize..=range.end as usize;
    all.filter(is_place).collect()
}

/// What is wrong after any command with a part of `block` selected, with a caret in it, or with the whole text selected.
fn any_problem(text: &str, block: ByteRange, from: usize, to: usize) -> Option<String> {
    let places = places(text, block);
    let (from, to) = (places[from % places.len()], places[to % places.len()]);
    let cut = ByteRange::new(from.min(to) as u32, from.max(to) as u32);
    let caret = ByteRange::new(cut.start, cut.start);
    let split = split(text);
    let mut runs = TYPES
        .into_iter()
        .flat_map(|to| [cut, caret, all(text)].map(|range| (to, range)));
    runs.find_map(|(to, range)| problem(to, text, &split, range))
}

#[test]
fn files_keep_their_text() {
    for (name, text) in files() {
        let split = split(&text);
        for to in TYPES {
            assert_eq!(problem(to, &text, &split, all(&text)), None, "{name}");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_500))]

    #[test]
    fn a_nested_document_keeps_its_text(text in nested(), from in any::<usize>(), to in any::<usize>()) {
        prop_assert_eq!(any_problem(&text, all(&text), from, to), None);
    }

    #[test]
    fn a_block_beside_every_other_keeps_its_text(
        doc in prop::sample::select(&Kind::ALL[..]).prop_flat_map(|kind| beside(kind.any())),
        from in any::<usize>(),
        to in any::<usize>(),
    ) {
        prop_assert_eq!(any_problem(&doc.text, doc.block, from, to), None);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(150))]

    #[test]
    fn a_long_block_keeps_its_text(text in nested(), from in any::<usize>(), to in any::<usize>()) {
        let lines = text.split_inclusive('\n');
        let lines = lines.map(|line| line.repeat(if line.ends_with("code\n") { 70 } else { 1 }));
        let text: String = lines.collect();
        prop_assert_eq!(any_problem(&text, all(&text), from, to), None);
    }

    #[test]
    fn a_block_above_many_others_changes(text in nested()) {
        let below = |count: usize| "# first\n\n".to_owned() + &(text.clone() + "\n\n").repeat(count);
        // What is open at the end of the text takes in the rest.
        prop_assume!(split(&below(50)).pieces.len() == (split(&below(1)).pieces.len() - 1) * 50 + 1);
        // Quotes and code are one change around all.
        for to in TYPES.into_iter().filter(|to| !matches!(to, Quote | Code)) {
            let is_changed = |text: &str| {
                let made = set_block(text, dominant(text), &split(text), all(text), to);
                let after = made.and_then(|made| made.edited.made.apply(text));
                after.is_some_and(|after| !after.starts_with("# first\n"))
            };
            if is_changed(&below(1)) {
                prop_assert!(is_changed(&below(50)), "{to:?}");
            }
        }
    }
}
