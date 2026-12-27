//! What the parser has to read before the lines of a block to read these as in the document: whether a line begins a block or
//! goes on with one depends on what is right above it.

use crate::edit::Spot;
use crate::front_matter;
use crate::pieces::{Level, PIECE_BYTES, Piece, Place, line_end, line_start, split, trim_break};

/// What goes before the first line of the piece `at`: the block right above it, as it is in the document, below lines that
/// open the quotes and items that it goes on in. No blank line is between the two blocks, or none of the first is needed.
pub(in crate::edit) fn above(at: Spot<'_>) -> String {
    let at = first_of_block(at);
    let mut first = at;
    let mut count = 1;
    loop {
        let was = first;
        for _ in 0..count {
            first = match right_above(first) {
                Some(above) => above,
                None => break,
            };
        }
        let above = opening(first) + &lines(first, at.piece);
        // Another block above can only change how the first of these reads, as text below a paragraph.
        let is_all = was.piece == first.piece || right_above(first).is_none();
        if is_all || ends_as(&above, at.at_piece(at.piece - 1)) {
            return above;
        }
        count *= 2;
    }
}

/// The first piece of the block that `at` is a part of.
fn first_of_block(at: Spot<'_>) -> Spot<'_> {
    let is_first = |piece: &Piece| matches!(piece.place, Place::Only | Place::First);
    let first = at.split.pieces[..=at.piece].iter().rposition(is_first);
    at.at_piece(first.unwrap_or(at.piece))
}

/// The block above `at`, if no blank line is between. Front matter ends by itself, and is some only at the start of a text.
fn right_above(at: Spot<'_>) -> Option<Spot<'_>> {
    let last = at.at_piece(at.piece.checked_sub(1)?);
    let above = first_of_block(last);
    // A line with only a `>` can be the address of a definition. It has more of them than the quotes around it then.
    let start = at.block_start();
    let line = &at.text[line_start(at.text, trim_break(at.text, start))..start];
    let levels = last.piece().levels.iter();
    let quotes = levels.filter(|level| matches!(level, Level::Quote)).count();
    if at.is_apart() && line.matches('>').count() <= quotes {
        return None;
    }
    let is_front = above.piece == 0
        && front_matter(at.text).is_some_and(|(_, body)| above.piece().content.start < body as u32);
    (!is_front).then_some(above)
}

/// The lines of the blocks from `first` up to the piece `end`. Of a long one the first two and the last: what the lines
/// between say of the block, these do too.
fn lines(first: Spot<'_>, end: usize) -> String {
    let pieces = &first.split.pieces[first.piece..end];
    let mut out = String::new();
    let is_start = |piece: &Piece| matches!(piece.place, Place::Only | Place::First);
    let mut start = first.piece;
    for index in 1..=pieces.len() {
        if pieces.get(index).is_some_and(|piece| !is_start(piece)) {
            continue;
        }
        let next = first.piece + index;
        let from = first.at_piece(start).block_start();
        let to = first.split.pieces[next - 1].range.end as usize;
        let block = &first.text[from..to];
        if block.len() > PIECE_BYTES {
            let head = line_end(block, line_end(block, 0));
            let last = line_start(block, trim_break(block, block.len())).max(head);
            out.extend([&block[..head], &block[last..]]);
        } else {
            out.push_str(block);
        }
        start = next;
    }
    out
}

/// Whether the last block of `lines` is the one that `piece` ends in the document.
fn ends_as(lines: &str, piece: Spot<'_>) -> bool {
    let pieces = split(lines).pieces;
    pieces.last().is_some_and(|last| {
        let there = piece.piece();
        let length = |piece: &Piece| piece.range.end - piece.content.start;
        last.kind == there.kind
            && last.levels.len() == there.levels.len()
            && (last.place != Place::Only || length(last) == length(there))
    })
}

/// Lines that open the quotes and items that the piece `at` goes on in. They have the width that these have in the document.
fn opening(at: Spot<'_>) -> String {
    let is_open = |level: &&Level| !matches!(level, Level::Item(item) if item.starts);
    let (mut marks, mut blank) = (String::new(), String::new());
    for level in at.piece().levels.iter().take_while(is_open) {
        match level {
            Level::Quote => {
                marks.push_str("> ");
                blank.push_str("> ");
            }
            Level::Item(item) => {
                marks.push_str(&marker(item.width));
                blank.push_str(&" ".repeat(item.width));
            }
        }
    }
    if marks.is_empty() {
        "\n".to_owned()
    } else {
        [&marks, "x\n", blank.trim_end(), "\n"].concat()
    }
}

/// A marker of an item whose text starts after `width` columns. More than four spaces after it would be code, so a wide
/// one has a long number.
fn marker(width: usize) -> String {
    const LONGEST: usize = "123456789. ".len();
    match width {
        0..=2 => "- ".to_owned(),
        3..=LONGEST => format!("{}. ", &"123456789"[..width - 2]),
        _ => format!("{:<width$}", "123456789."),
    }
}
