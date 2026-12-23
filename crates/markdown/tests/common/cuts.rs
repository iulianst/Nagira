//! What has to stay around a selection that is deleted or replaced.

use nagira_core::ByteRange;
use nagira_markdown::{Level, Piece, PieceKind, Split, split};

use super::bare::has_bare_line;
use super::reading::{letters, shown, words};

/// The places where the caret can be: the ends and the letters of each text, and the ends of what has none.
pub fn places(text: &str, split: &Split) -> Vec<u32> {
    let mut places = Vec::new();
    for piece in &split.pieces {
        if matches!(piece.kind, PieceKind::Table | PieceKind::Rule) {
            let block = &text[piece.range.start as usize..piece.range.end as usize];
            let end = piece.range.start as usize
                + block.trim_end_matches(['\r', '\n', ' ', '>', '\t']).len();
            places.extend([piece.range.start, end as u32]);
            continue;
        }
        let content = piece.content;
        let inside = (content.start..=content.end).filter(|&at| {
            if !text.is_char_boundary(at as usize) {
                return false;
            }
            let before = text[..at as usize].chars().next_back();
            let after = text[at as usize..].chars().next();
            let is_letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
            at == content.start || at == content.end || is_letter(before) || is_letter(after)
        });
        places.extend(inside);
    }
    places
}

/// What is wrong in `after_text`, which is `text` with `new` in place of `range`: all above has to be the same, the
/// letters around it have to be there once and in order, and the blocks below have to stay what they are. `None`
/// if nothing is, or if only the first was checked because the text is odd.
pub fn wrong_around(
    text: &str,
    before: &Split,
    range: ByteRange,
    new: &str,
    after_text: &str,
) -> Option<String> {
    let after = split(after_text);
    let selected = &text[range.start as usize..range.end as usize];
    let say = |what: &str| format!("{what}: {after_text:?} from {text:?} without {selected:?}");
    let first = before
        .pieces
        .iter()
        .find(|piece| range.start < piece.range.end);
    if first.is_some_and(|first| !after_text.starts_with(&text[..first.range.start as usize])) {
        return Some(say("changed above"));
    }
    // A block that starts where the selection ends joins what is above.
    let below = before
        .pieces
        .partition_point(|piece| piece.range.start <= range.end);
    // Below the list or quote that the selection ends in, every byte stays.
    let last = below.checked_sub(1).map(|last| &before.pieces[last]);
    let is_apart = |piece: &&Piece| last.is_some_and(|last| !is_together(last, piece));
    let apart = before.pieces[below..].iter().find(is_apart);
    if apart.is_some_and(|apart| !after_text.ends_with(&text[apart.range.start as usize..])) {
        return Some(say("changed below"));
    }
    if is_odd(text, before, range) {
        return None;
    }
    let all = |text: &str| ByteRange::new(0, text.len() as u32);
    let new: String = new.chars().filter(|c| c.is_alphanumeric()).collect();
    let expected = [
        letters(text, before, ByteRange::new(0, range.start)),
        new,
        letters(text, before, ByteRange::new(range.end, all(text).end)),
    ]
    .concat();
    let found = letters(after_text, &after, all(after_text));
    if found != expected {
        return Some(say(&format!("{found:?} not {expected:?}")));
    }
    let blocks = |text: &str, split: &Split, pieces: &[Piece]| -> Vec<_> {
        let has_text = |piece: &&Piece| piece.kind != PieceKind::Empty;
        let block = |piece: &Piece| {
            let kind = std::mem::discriminant(&piece.kind);
            (kind, words(&shown(text, split, piece)))
        };
        pieces.iter().filter(has_text).map(block).collect()
    };
    let expected = blocks(text, before, &before.pieces[below..]);
    let found = blocks(after_text, &after, &after.pieces);
    (!found.ends_with(&expected)).then(|| say(&format!("{found:?} not {expected:?}")))
}

/// Whether the pieces are in one list or quote. `other` is further down.
fn is_together(piece: &Piece, other: &Piece) -> bool {
    match (piece.levels.first(), other.levels.first()) {
        (Some(Level::Quote), Some(Level::Quote)) => true,
        (Some(Level::Item(_)), Some(Level::Item(item))) => !item.starts,
        _ => false,
    }
}

/// Whether the text has something that a cut at `range` changes for a known reason.
fn is_odd(text: &str, before: &Split, range: ByteRange) -> bool {
    // A line of code that starts like a fence ends the code once the rest of it goes, as when it is typed.
    let odd = ["]: ", "<", "open", "===", "```>", "|", "~~~ "];
    let (start, end) = (range.start as usize, range.end as usize);
    // Without one of its brackets, a link is text, or a text in brackets a link.
    if text.contains("](") && text[start..end].contains(['[', ']']) {
        return true;
    }
    let rest = text[range.end as usize..].trim_start_matches([' ', '\t', '\r', '\n']);
    if odd.iter().any(|odd| text.contains(odd))
        || has_text_below_marker(text, before)
        || has_ended_item(text, before)
        || has_marker_in_text(text, before)
        || [">", "[x]", "[ ]"]
            .iter()
            .any(|mark| rest.starts_with(mark))
        || before
            .pieces
            .iter()
            .any(|piece| is_underlined_in_task(text, piece))
        || before.pieces.iter().any(has_wide_marker)
        || before.pieces.iter().any(has_indented_fence)
        || before
            .pieces
            .iter()
            .any(|piece| is_far_in_item(text, piece))
        || is_code_after_item(text, before, range)
        || before.pieces.iter().any(|piece| has_bare_line(text, piece))
    {
        return true;
    }
    let below = before
        .pieces
        .partition_point(|piece| piece.range.start <= range.end);
    let is_indented = |piece: &Piece| piece.kind == PieceKind::Code(None);
    let is_item = |level: &Level| matches!(level, Level::Item(_));
    let is_joined = |piece: &Piece| is_indented(piece) || piece.levels.iter().any(is_item);
    let is_above = |piece: &&Piece| piece.range.start <= range.start;
    let above = before.pieces.iter().filter(is_above).rev().take(2);
    // With nothing between them, two blocks of code by indent are one, and below an item the indent is that of
    // the item.
    before.pieces.get(below).is_some_and(is_indented) && above.into_iter().any(is_joined)
}

/// Known issue 32: an item with its text on the line below its marker ends there without the text. Below a box, what
/// is left of the text can underline that.
fn has_text_below_marker(text: &str, split: &Split) -> bool {
    split.pieces.iter().any(|piece| {
        let before = &text[piece.range.start as usize..piece.content.start as usize];
        let is_bare = |line: &str| line.trim_end().ends_with(['-', '*', '+', '.', ')', ']']);
        before
            .split_inclusive(['\r', '\n'])
            .rev()
            .skip(1)
            .any(is_bare)
    })
}

/// Known issue 32: a heading with an underline in a task. Without text above it, the box is in the heading.
fn is_underlined_in_task(text: &str, piece: &Piece) -> bool {
    let is_task = |level: &Level| matches!(level, Level::Item(item) if item.task.is_some());
    let block = &text[piece.range.start as usize..piece.range.end as usize];
    matches!(piece.kind, PieceKind::Heading(_))
        && piece.levels.iter().any(is_task)
        && block.trim_end().ends_with(['-', '='])
}

/// Known issue 32: what is below a blank line in an item is out of it while that has no text, and comes back.
fn has_ended_item(text: &str, split: &Split) -> bool {
    split.pieces.windows(2).any(|two| {
        let between = &text[two[0].content.end as usize..two[1].range.start as usize];
        let is_apart = between
            .matches('\n')
            .count()
            .max(between.matches('\r').count())
            > 1;
        let below = &text[two[1].range.start as usize..];
        two[0].kind == PieceKind::Empty && is_apart && below.starts_with([' ', '\t', '>'])
    })
}

/// Whether byte `range.end` is in code by indent that comes right below an item without `range`, or such code is
/// further down with nothing but indented lines between. The indent of the code can then be that of the item.
fn is_code_after_item(text: &str, split: &Split, range: ByteRange) -> bool {
    let place = split
        .pieces
        .partition_point(|piece| piece.range.end <= range.end);
    let is_item = |level: &Level| matches!(level, Level::Item(_));
    let mut above = split
        .pieces
        .iter()
        .filter(|piece| piece.range.start <= range.start);
    let is_indented =
        |piece: &&Piece| text[piece.range.start as usize..].starts_with([' ', '\t', '\r', '\n']);
    let mut below = split.pieces[place..]
        .iter()
        .enumerate()
        .take_while(|(index, piece)| *index == 0 || is_indented(piece));
    below.any(|(_, piece)| piece.kind == PieceKind::Code(None))
        && (above.any(|piece| piece.levels.iter().any(is_item))
            || text[range.end as usize..].starts_with([' ', '\t', '\r', '\n']))
}

/// Known issue 33: an item in another with more than four spaces around its marker, or before code.
fn has_wide_marker(piece: &Piece) -> bool {
    piece.levels.iter().skip(1).any(|level| match level {
        Level::Item(item) => {
            let sign = item.number.map_or(1, |number| number.to_string().len() + 1);
            let is_code = item.starts && piece.kind == PieceKind::Code(None);
            item.width > sign + if is_code { 1 } else { 4 }
        }
        Level::Quote => false,
    })
}

/// Known issue 43: right after a marker, the spaces before a fence are the gap of the marker, and the item is wider.
fn has_indented_fence(piece: &Piece) -> bool {
    let is_item = |level: &Level| matches!(level, Level::Item(_));
    matches!(piece.kind, PieceKind::Code(Some(fence)) if fence.indent > 0)
        && piece.levels.iter().any(is_item)
}

/// Known issue 41: a block that is code once an item around it is only as wide as its marker and one space, or
/// an item that is and has more spaces there.
fn is_far_in_item(text: &str, piece: &Piece) -> bool {
    if piece.kind == PieceKind::Empty {
        let line = &text[..piece.content.end as usize];
        return line.ends_with("  ") || line.ends_with('\t');
    }
    let is_mark = |c: &char| [' ', '\t', '>'].contains(c);
    let start = text[..piece.range.start as usize].rfind(['\r', '\n']);
    let line = &text[start.map_or(0, |start| start + 1)..];
    let columns = |at: usize, c: char| if c == '\t' { at / 4 * 4 + 4 } else { at + 1 };
    let column = line.chars().take_while(is_mark).fold(0, columns);
    // An item that starts here is code itself when it is that far in.
    let needed = |level: &Level| match level {
        Level::Item(item) if item.starts => None,
        Level::Item(item) => Some(item.number.map_or(1, |number| number.to_string().len() + 1) + 1),
        Level::Quote => Some(2),
    };
    let around: Vec<usize> = piece.levels.iter().map_while(needed).collect();
    let is_item = |level: &Level| matches!(level, Level::Item(_));
    piece.levels[..around.len()].iter().any(is_item) && column >= around.iter().sum::<usize>() + 4
}

/// Whether a line of text starts with what is a marker once the text above it is gone. A box can also start a
/// paragraph, and is one when that is the first in its item.
fn has_marker_in_text(text: &str, split: &Split) -> bool {
    split.pieces.iter().any(|piece| {
        let block = &text[piece.content.start as usize..piece.content.end as usize];
        let mut lines = block.split(['\r', '\n']);
        let first = lines.next().unwrap_or_default();
        let is_box = first.starts_with("[x]") || first.starts_with("[ ]");
        let is_marker = |line: &str| {
            let line = line.trim_start_matches([' ', '\t', '>']);
            let word = line.trim_start_matches(|c: char| c.is_ascii_digit());
            let is_number = word.len() < line.len() && word.starts_with('.');
            is_number
                || ["- ", "* ", "+ ", "# ", "[x]", "[ ]"]
                    .iter()
                    .any(|mark| line.starts_with(mark))
        };
        piece.kind == PieceKind::Paragraph && (is_box || lines.any(is_marker))
    })
}

/// `text` without what is a marker or a letter depending on what is before it: boxes, and a star that a
/// cut can leave at the start of a line.
pub fn plain(text: &str) -> String {
    let text = text.replace("[x]", "k").replace("[ ]", "m");
    text.replace("\\*q*", "q")
}

/// No line is as far down as this, so none is without its markers.
pub const NONE: std::ops::Range<usize> = 1000..1001;
