//! What copying takes when several blocks are selected.

use std::ops::Range;

use nagira_core::ByteRange;
use nagira_core::newline::LineEnding;

use super::copy::{Picked, pick, source};
use super::levels::{runs_on, starts};
use super::shown::read;
use super::{Spot, is_blank, is_in_words};
use crate::indent::Walk;
use crate::pieces::{Level, Piece, PieceKind, Place, Split, line_end, line_start, trim_break};

/// The Markdown of what is selected in `range`, which reads the same when it is pasted. A block that is
/// selected whole comes with its marker. Its lines come without the quotes and the indent that were
/// around the first block, and code of which only a part is selected gets its fences. Empty if nothing
/// that shows is selected.
#[must_use]
pub fn source_between(text: &str, ending: LineEnding, split: &Split, range: ByteRange) -> String {
    let spot = |piece| Spot {
        text,
        ending,
        split,
        piece,
    };
    let after = split
        .pieces
        .partition_point(|piece| piece.range.start < range.end);
    let before = split
        .pieces
        .partition_point(|piece| piece.range.end <= range.start);
    let mut inside = (before..after.max(before)).filter(|&piece| is_touched(spot(piece), range));
    let Some(first) = inside.next() else {
        return String::new();
    };
    let last = inside.next_back().unwrap_or(first);
    if first_of_block(split, last) <= first {
        return within(spot(first), last, range);
    }
    let (start, end) = (range.start as usize, range.end as usize);
    let is_cut = shows_before(spot(first), start);
    let levels = &split.pieces[first].levels;
    let own = (0..levels.len()).find(|&level| !is_cut && starts(&split.pieces[first], level));
    let mut shared = own.unwrap_or(levels.len());
    let mut out = if is_cut {
        head(spot(first), start)
    } else {
        without_levels(
            spot(first),
            shared,
            spot(first).block_start()..spot(first).block_end(),
        )
    };
    for piece in first + 1..=last {
        let (above, here) = (spot(piece - 1), spot(piece));
        let around = shared_with(&split.pieces[first], here.piece(), shared);
        let is_other = first_of_block(split, piece) == piece;
        if is_other && shared == above.piece().levels.len() {
            close(above, &mut out);
        }
        let gap = above.block_end()..above.piece().range.end as usize;
        out.push_str(&without_levels(above, shared, gap));
        let block_end = here.block_end();
        let lines = here.piece().range.start as usize..block_end;
        let lines = if piece == last && is_words_or_plain(here.piece()) {
            tail(here, around, end)
        } else if is_cut && !is_other {
            rest_of_code(here, around, lines.start)
        } else {
            without_levels(here, around, lines)
        };
        // The item above can have less indent than it had, and would take a line with an indent of its own.
        let is_block = matches!(
            here.piece().kind,
            PieceKind::Paragraph | PieceKind::Heading(_) | PieceKind::Rule | PieceKind::Table
        );
        let has_left = around < shared && is_block && here.piece().levels.len() == around;
        let lines = if has_left {
            lines.trim_start_matches(' ')
        } else {
            &lines
        };
        // A piece of the same block goes on with the one above.
        let is_changed = is_other && (around < shared || (piece == first + 1 && is_cut));
        // The end of the quote or item closed the HTML too. Only a line with nothing on it does that here.
        let is_html = is_other && above.piece().kind == PieceKind::Html;
        let line = &out[line_start(&out, trim_break(&out, out.len()))..];
        let has_blank = if is_html {
            line.trim().is_empty()
        } else {
            is_blank(line)
        };
        let runs_on = || is_html || runs_on(&lines[..line_end(lines, 0)]);
        if is_changed && !has_blank && runs_on() {
            out.push_str(ending.as_str());
        }
        out.push_str(lines);
        shared = around;
    }
    out
}

/// Whether something that shows in the piece is in `range`.
pub(super) fn is_touched(at: Spot<'_>, range: ByteRange) -> bool {
    let piece = at.piece();
    if matches!(piece.kind, PieceKind::Table | PieceKind::Rule) {
        let (start, end) = (range.start as usize, range.end as usize);
        return start <= at.block_start() && at.block_end() <= end;
    }
    let content = piece.content;
    if content.is_empty() {
        return range.start <= content.start && content.end <= range.end;
    }
    let picked = clip(range, content);
    if picked.is_empty() || !is_in_words(piece, picked) {
        return !picked.is_empty();
    }
    let (start, end) = (picked.start as usize, picked.end as usize);
    let reading = read(at.text, piece, &at.split.definitions);
    let mut shown = reading.shown.iter();
    shown.any(|shown| shown.range.start < end && start < shown.range.end)
}

/// Whether something shows in the piece before byte `start`.
fn shows_before(at: Spot<'_>, start: usize) -> bool {
    let piece = at.piece();
    let content = piece.content.start as usize;
    if start <= content || !is_words_or_plain(piece) {
        return false;
    }
    if !is_in_words(piece, piece.content) {
        return start > at.after_prefix(content);
    }
    let reading = read(at.text, piece, &at.split.definitions);
    let first = reading.shown.first();
    first.is_some_and(|shown| shown.range.end <= start)
}

fn is_words_or_plain(piece: &Piece) -> bool {
    !matches!(piece.kind, PieceKind::Table | PieceKind::Rule)
}

fn clip(range: ByteRange, content: ByteRange) -> ByteRange {
    let start = range.start.max(content.start);
    ByteRange::new(start, range.end.min(content.end).max(start))
}

/// The first piece of the block that a piece was cut from.
pub(super) fn first_of_block(split: &Split, piece: usize) -> usize {
    let is_first = |piece: &usize| {
        let place = split.pieces[*piece].place;
        matches!(place, Place::Only | Place::First)
    };
    (0..=piece).rev().find(is_first).unwrap_or(0)
}

/// What is selected of one block, which can be cut into several pieces.
fn within(at: Spot<'_>, last: usize, range: ByteRange) -> String {
    let piece = at.piece();
    if last == at.piece && !is_words_or_plain(piece) {
        let levels = piece.levels.len();
        let own = (0..levels).find(|&level| starts(piece, level));
        return without_levels(at, own.unwrap_or(levels), at.block_start()..at.block_end());
    }
    let mut out = String::new();
    for index in at.piece..=last {
        let spot = at.at_piece(index);
        let content = spot.piece().content;
        out.push_str(&source(spot, clip(range, content)));
        if index < last {
            let end = content.end as usize;
            out.push_str(&at.text[end..line_end(at.text, end)]);
        }
    }
    out
}

/// How many of the first `shared` levels of `first` are also around `piece`.
pub(super) fn shared_with(first: &Piece, piece: &Piece, shared: usize) -> usize {
    let levels = first.levels[..shared].iter().zip(&piece.levels);
    let is_same = |(first, level): &(&Level, &Level)| match (first, level) {
        (Level::Quote, Level::Quote) => true,
        (Level::Item(_), Level::Item(item)) => !item.starts,
        _ => false,
    };
    levels.take_while(is_same).count()
}

/// The lines of the piece in `range`, without its first `count` levels. A line of a paragraph or a blank
/// one can be without some of them.
fn without_levels(at: Spot<'_>, count: usize, range: Range<usize>) -> String {
    let levels = &at.piece().levels[..count];
    let mut out = String::new();
    let mut line = range.start;
    while line < range.end {
        let next = line_end(at.text, line).min(range.end);
        let source = &at.text[line..next];
        if line == line_start(at.text, line) {
            let mut walk = Walk::new(source);
            walk.levels(levels.iter().copied(), false);
            if walk.column() == 0 {
                out.push_str(source);
            } else {
                let mut whole = Walk::new(source);
                let is_opening = line == at.block_start() && at.piece().has_marker();
                whole.levels(at.piece().levels.iter().copied(), is_opening);
                out.push_str(&walk.rest_in_spaces(source, whole.column()));
            }
        } else {
            out.push_str(source);
        }
        line = next;
    }
    out
}

/// The end of the block from byte `start` in its text, without its marker.
fn head(at: Spot<'_>, start: usize) -> String {
    let piece = at.piece();
    let content = piece.content;
    let rest = ByteRange::new(start as u32, content.end);
    if is_in_words(piece, rest) {
        return source(at, rest);
    }
    let start = at.after_prefix(start);
    let next = line_end(at.text, start).min(content.end as usize);
    let levels = piece.levels.len();
    [
        fence(at).map_or(String::new(), |(opening, _)| opening),
        " ".repeat(piece.code_indent()),
        at.text[start..next].to_owned(),
        rest_of_code(at, levels, next),
    ]
    .concat()
}

/// The lines of the block from byte `start` on, without its first `count` levels. Front matter that is cut is
/// other code, so it gets the closing fence of that.
fn rest_of_code(at: Spot<'_>, count: usize, start: usize) -> String {
    let piece = at.piece();
    let first = at.at_piece(first_of_block(at.split, at.piece)).piece();
    let is_front_matter = first.language(at.text).is_none();
    let is_last = matches!(piece.place, Place::Only | Place::Last);
    let closing = fence(at).filter(|_| is_front_matter && is_last);
    let Some((_, closing)) = closing else {
        return without_levels(at, count, start..at.block_end().max(start));
    };
    let end = trim_break(at.text, piece.content.end as usize).max(start);
    let after = line_end(at.text, end);
    let line_break = &at.text[trim_break(at.text, after).max(end)..after];
    [&at.text[start..end], line_break, &closing].concat()
}

/// The start of the block up to byte `end` in its text, without its first `shared` levels.
fn tail(at: Spot<'_>, shared: usize, end: usize) -> String {
    let piece = at.piece();
    let (start, block_end) = (piece.range.start as usize, at.block_end());
    let content = piece.content;
    let is_whole = trim_break(at.text, content.end as usize) <= end;
    if is_whole {
        return without_levels(at, shared, start..trim_break(at.text, block_end));
    }
    let picked = ByteRange::new(content.start, end as u32);
    if is_in_words(piece, picked) {
        let Some(Picked { end, after, .. }) = pick(at, picked, true) else {
            return String::new();
        };
        let mut out = without_levels(at, shared, start..end) + &after;
        // The underline of a heading, or the `#`s that close it.
        out.push_str(&without_levels(at, shared, content.end as usize..block_end));
        return out;
    }
    let end = trim_break(at.text, end);
    let mut out = without_levels(at, shared, start..end);
    if let Some((_, closing)) = fence(at) {
        let prefix = piece.prefix(at.text);
        let mut walk = Walk::new(&prefix);
        walk.levels(piece.levels[..shared].iter().copied(), false);
        out.push_str(at.ending.as_str());
        out.push_str(&walk.rest(&prefix));
        out.push_str(&closing);
    }
    out
}

/// Closes the fence of the piece in `out`, if only the end of the quote or item around it did that.
fn close(at: Spot<'_>, out: &mut String) {
    let is_open = matches!(at.piece().kind, PieceKind::Code(Some(fence)) if !fence.closed);
    if let Some((_, closing)) = fence(at).filter(|_| is_open) {
        out.push_str(at.ending.as_str());
        out.push_str(&closing);
    }
}

/// The line with the opening fence of the block of the piece, without its levels, and the closing fence.
pub(super) fn fence(at: Spot<'_>) -> Option<(String, String)> {
    if !matches!(at.piece().kind, PieceKind::Code(Some(_))) {
        return None;
    }
    let first = at.at_piece(first_of_block(at.split, at.piece));
    let break_ = at.ending.as_str();
    let Some(language) = first.piece().language(at.text) else {
        // Front matter is code only at the start of a document.
        return Some((format!("```{break_}"), "```".to_owned()));
    };
    let before = &at.text[..language.start as usize];
    let marks = before.trim_end_matches(['`', '~']);
    let marks = &before[marks.len()..];
    let language = &at.text[language.start as usize..language.end as usize];
    let indent = " ".repeat(at.piece().code_indent());
    Some((
        format!("{indent}{marks}{language}{break_}"),
        marks.to_owned(),
    ))
}
