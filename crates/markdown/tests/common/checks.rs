//! What an edit has to leave alone. Each check says what is wrong with the document after it.

#![allow(dead_code, reason = "each test program uses only a part")]

use std::ops::Range;

use nagira_core::ByteRange;
use nagira_core::newline::lines;
use nagira_markdown::{Level, Piece, PieceKind, Place, split};

/// Checks that every byte of `before` outside the `allowed` ranges is in `after`, in the same order. The ranges are
/// those of `before`, from the top. Text can come in where an empty one is.
pub fn only_changed(before: &str, after: &str, allowed: &[ByteRange]) -> Result<(), String> {
    let mut rest = Some(after);
    let mut from = 0;
    for (index, range) in allowed.iter().enumerate() {
        let kept = &before[from..range.start as usize];
        from = range.end as usize;
        rest = rest.and_then(|rest| match index {
            0 => rest.strip_prefix(kept),
            _ => rest.split_once(kept).map(|(_, rest)| rest),
        });
    }
    let last = &before[from..];
    let is_there = rest.is_some_and(|rest| match allowed {
        [] => rest == last,
        _ => rest.ends_with(last),
    });
    if is_there {
        return Ok(());
    }
    Err(format!(
        "bytes outside {allowed:?} changed:\n{before:?}\n{after:?}"
    ))
}

/// Checks that each line break of `after` was in `before`, in the same order: an edit of one block that adds no lines
/// can take some away, but must not write another kind.
pub fn no_new_breaks(before: &str, after: &str) -> Result<(), String> {
    let breaks = |text| {
        let endings = lines(text).map(|(_, ending)| ending);
        endings.filter(|ending| !ending.is_empty())
    };
    let mut was = breaks(before);
    if breaks(after).all(|is| was.any(|was| was == is)) {
        return Ok(());
    }
    Err(format!("another line break:\n{before:?}\n{after:?}"))
}

/// A block without its place in the document: its source and language, what it is, and the quotes and items around it.
type Look<'a> = ([&'a str; 2], PieceKind, Place, Vec<Level>);

fn look<'a>(text: &'a str, piece: &Piece) -> Look<'a> {
    let part = |range: ByteRange| &text[range.start as usize..range.end as usize];
    let language = piece.language(text).map_or("", part);
    let mut levels = piece.levels.clone();
    for level in &mut levels {
        // It counts the items above, which can be other ones now.
        if let Level::Item(item) = level {
            item.number = item.number.map(|_| 0);
        }
    }
    (
        [part(piece.content), language],
        piece.kind,
        piece.place,
        levels,
    )
}

/// Checks that an edit of the `changed` blocks of `before`, counted from the top, left each other block what it was, and
/// that none of them joined another.
pub fn same_blocks_but(before: &str, after: &str, changed: Range<usize>) -> Result<(), String> {
    let looks = |text| -> Vec<_> {
        let pieces = split(text).pieces;
        pieces.iter().map(|piece| look(text, piece)).collect()
    };
    let (was, is) = (looks(before), looks(after));
    let (above, below) = (&was[..changed.start], &was[changed.end..]);
    let is_same =
        above.len() + below.len() <= is.len() && is.starts_with(above) && is.ends_with(below);
    if is_same {
        return Ok(());
    }
    let what = format!("a block other than {changed:?} changed:\n{before:?}\n{after:?}");
    Err(format!("{what}\n{was:?}\n{is:?}"))
}
