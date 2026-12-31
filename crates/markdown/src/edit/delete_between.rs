//! Deleting what is selected over several blocks.

use std::borrow::Cow;

use nagira_core::ByteRange;
use nagira_core::newline::LineEnding;

use super::between::{fence, first_of_block, shared_with};
use super::code_line::Lines;
use super::join::text_start;
use super::levels::runs_on;
use super::paragraph::Paragraph;
use super::{Edited, Kept, Spot, changed, delete_alone, is_blank, push_apart};
use crate::indent::{CODE_INDENT, Walk};
use crate::pieces::{
    Level, Piece, PieceKind, Place, Split, line_end, line_start, split as split_text, trim_break,
};

mod below;
mod code;
mod own;

use below::Moved;
use own::{Own, applied};

/// Deletes what is selected in `range`, which is from one block to another. What is left of two texts
/// joins, in a block of the type of the first. A first block that is selected whole goes, unless nothing
/// is left of the last one either. Blocks below keep their type, their text and, where the list or quote
/// around them is still there, their level. Of a whole document, its last line break stays. `None` if no
/// block is in `range`.
#[must_use]
pub fn delete_between(
    text: &str,
    ending: LineEnding,
    split: &Split,
    range: ByteRange,
) -> Option<Edited> {
    let first = split
        .pieces
        .partition_point(|piece| piece.range.end < range.start);
    let last = split
        .pieces
        .partition_point(|piece| piece.range.start <= range.end);
    let at = Spot {
        text,
        ending,
        split,
        piece: 0,
    };
    let kept = Kept::default();
    at.keeping(
        first..last.max(first),
        (range, ""),
        &kept,
        |_, at, range| delete_blocks(at.text, ending, at.split, range),
    )
}

/// As [`delete_between`], in a text whose formulas hold.
fn delete_blocks(
    text: &str,
    ending: LineEnding,
    split: &Split,
    range: ByteRange,
) -> Option<Edited> {
    let split = with_whole_blocks(split, range);
    let spot = |piece| Spot {
        text,
        ending,
        split: &split,
        piece,
    };
    let (first, last) = ends(spot(0), range)?;
    let (first, last) = (spot(first), spot(last));
    if first.piece == last.piece && !first.is_bare() {
        let content = first.piece().content;
        let start = range.start.max(content.start);
        let end = range.end.min(content.end).max(start);
        return Some(delete_alone(
            first,
            ByteRange::new(start, end),
            &Kept::default(),
        ));
    }
    let start = range.start as usize;
    let end = range.end as usize;
    let goes = is_gone(first, range);
    let is_last_gone = is_gone(last, range);
    let is_all = first.piece == 0 && last.piece + 1 == split.pieces.len();
    if is_all && goes && is_last_gone && first.piece != last.piece {
        let end = trim_break(text, text.len());
        return Some(changed(&text[..end], 0, "", 0));
    }
    let cut = Cut { first, last };
    if goes && !is_last_gone && !is_alike(first.piece(), last.piece()) {
        return Some(cut.keep_last(end));
    }
    Some(cut.keep_first(start, (!is_last_gone).then_some(end)))
}

/// The pieces that the selection starts and ends in. One that ends inside a table or rule leaves it.
fn ends(at: Spot<'_>, range: ByteRange) -> Option<(usize, usize)> {
    let pieces = &at.split.pieces;
    let (start, end) = (range.start as usize, range.end as usize);
    let first = pieces.partition_point(|piece| piece.range.end <= range.start);
    let first = first.min(pieces.len().checked_sub(1)?);
    let spot = at.at_piece(first);
    let is_in_first = if spot.is_bare() {
        start <= spot.block_start()
    } else {
        start <= spot.piece().content.end as usize
    };
    let last = pieces.partition_point(|piece| piece.range.start <= range.end);
    let last = last.checked_sub(1)?;
    let spot = at.at_piece(last);
    let is_in_last = if spot.is_bare() {
        spot.block_end() <= end
    } else {
        spot.piece().content.start as usize <= end
    };
    let first = if is_in_first { first } else { first + 1 };
    let last = if is_in_last {
        last
    } else {
        last.checked_sub(1)?
    };
    (first <= last).then_some((first, last))
}

impl Spot<'_> {
    /// Whether the piece has no text of its own to edit, so that it is selected whole or not at all.
    pub(super) fn is_bare(self) -> bool {
        let piece = self.piece();
        matches!(piece.kind, PieceKind::Table | PieceKind::Rule) || piece.is_drawn(self.text)
    }
}

fn has_words(piece: &Piece) -> bool {
    matches!(
        piece.kind,
        PieceKind::Paragraph | PieceKind::Heading(_) | PieceKind::Empty
    )
}

/// Whether nothing is left of the piece without `range`.
fn is_gone(at: Spot<'_>, range: ByteRange) -> bool {
    let piece = at.piece();
    let content = piece.content;
    let range = ByteRange::new(range.start.max(content.start), range.end.min(content.end));
    if at.is_bare() || content.is_empty() {
        return true;
    }
    if range.start >= range.end {
        return false;
    }
    if has_words(piece) {
        return Paragraph::new(at).is_all_in(range);
    }
    let start = at.after_prefix(content.start as usize);
    // Code of nothing but spaces would not be code any more.
    let before = at.text.get(start..range.start as usize).unwrap_or_default();
    let is_from_start = before.trim_matches([' ', '\t']).is_empty();
    is_from_start && trim_break(at.text, content.end as usize) <= range.end as usize
}

/// Whether two paragraphs are in the same kinds of containers, so that the text of one can be in the
/// other's place.
fn is_alike(a: &Piece, b: &Piece) -> bool {
    let is_same = |(a, b): (&Level, &Level)| match (a, b) {
        (Level::Quote, Level::Quote) => true,
        (Level::Item(a), Level::Item(b)) => {
            a.number.is_some() == b.number.is_some() && a.task == b.task && a.starts == b.starts
        }
        _ => false,
    };
    let is_text = |piece: &Piece| matches!(piece.kind, PieceKind::Paragraph | PieceKind::Empty);
    is_text(a)
        && is_text(b)
        && a.levels.len() == b.levels.len()
        && a.levels.iter().zip(&b.levels).all(is_same)
}

/// `split` with the blocks at both ends of `range` in one piece each.
fn with_whole_blocks(split: &Split, range: ByteRange) -> Cow<'_, Split> {
    let pieces = &split.pieces;
    let first = pieces.partition_point(|piece| piece.range.end <= range.start);
    let after = pieces.partition_point(|piece| piece.range.start <= range.end);
    let mut split = Cow::Borrowed(split);
    // The last one goes first, so that the place of the other stays right.
    for piece in [after.saturating_sub(1), first] {
        let is_cut = |piece: &Piece| piece.place != Place::Only;
        if !split.pieces.get(piece).is_some_and(is_cut) {
            continue;
        }
        let start = first_of_block(&split, piece);
        let ends = |piece: &Piece| matches!(piece.place, Place::Only | Place::Last);
        let count = split.pieces[piece..]
            .iter()
            .take_while(|piece| !ends(piece));
        let end = (piece + count.count()).min(split.pieces.len() - 1);
        let last = split.pieces[end].clone();
        let pieces = &mut split.to_mut().pieces;
        pieces.drain(start + 1..=end);
        let whole = &mut pieces[start];
        whole.range = ByteRange::new(whole.range.start, last.range.end);
        whole.content = ByteRange::new(whole.content.start, last.content.end);
        whole.place = Place::Only;
        if let (PieceKind::Code(Some(fence)), PieceKind::Code(Some(other))) =
            (&mut whole.kind, last.kind)
        {
            fence.closed = other.closed;
        }
    }
    split
}

/// The blocks that a selection starts and ends in.
struct Cut<'a> {
    first: Spot<'a>,
    last: Spot<'a>,
}

impl Cut<'_> {
    /// Deletes the first block and all up to byte `end` in the last one.
    fn keep_last(&self, end: usize) -> Edited {
        let (first, last) = (self.first, self.last);
        let start = first.block_start();
        let mut new = String::new();
        let block = self.rest_of_last(first.piece, end);
        if let Some(above) = first.piece.checked_sub(1) {
            let above = first.at_piece(above);
            new = self.line_before_last(above, first.piece, &first.text[..start], &block.text);
        }
        // Right below text, a line of code by indent would go on with that.
        let is_apart = !new.is_empty() || is_line_above_blank(first.text, start);
        let caret = new.len() + block.caret;
        new.push_str(&block.text);
        Edited {
            kept: Kept {
                is_in_block: block.is_row && is_apart,
                ..Kept::default()
            },
            ..changed(&first.text[start..last.block_end()], start, &new, caret)
        }
    }

    /// Deletes from byte `start` in the first block. What the last one has after byte `end` joins it, or
    /// stays a block if one of them is code.
    fn keep_first(&self, start: usize, end: Option<usize>) -> Edited {
        let (first, last) = (self.first, self.last);
        let own = Own::of(first, start);
        let Some(end) = end else {
            let is_fenced = matches!(first.piece().kind, PieceKind::Code(Some(_)));
            let has_no_text = own.is_empty && (first.is_bare() || !is_fenced);
            return if has_no_text {
                self.keep_empty(&own)
            } else {
                let edited = self.with_below(self.with_end(own.text.clone(), &own), own.caret);
                let kept = own.kept;
                Edited { kept, ..edited }
            };
        };
        if !has_words(first.piece()) || !has_words(last.piece()) {
            return self.keep_both(own, end);
        }
        let (text, caret) = own.join(first, last, end);
        self.with_below(self.with_end(text, &own), caret)
    }

    /// The first block keeps `own`, and the last one what it has after byte `end`.
    fn keep_both(&self, own: Own, end: usize) -> Edited {
        let (first, last) = (self.first, self.last);
        let (text, from) = (first.text, first.piece().range.start as usize);
        let mut new = self.with_end(own.text.clone(), &own);
        if self.is_open_above(last.piece) {
            push_apart(&mut new, &closing_below(first));
        }
        let gap = &text[first.block_end()..first.piece().range.end as usize];
        let ending = first.ending.as_str();
        push_apart(&mut new, if gap.is_empty() { ending } else { gap });
        let block = self.rest_of_last(first.piece + 1, end).text;
        let blank = self.line_before_last(first, first.piece + 1, &new, &block);
        push_apart(&mut new, &blank);
        new.push_str(&block);
        Edited {
            kept: own.kept,
            ..changed(&text[from..last.block_end()], from, &new, own.caret)
        }
    }

    /// Nothing is left but the place of the first block, for the text typed next.
    fn keep_empty(&self, own: &Own) -> Edited {
        // A marker alone has no space after it.
        let is_marker = !own.text.is_empty() && !own.text.ends_with([' ', '\t', '\r', '\n']);
        let gap = if is_marker { " " } else { "" };
        // Something has to be there while the lines below are looked at.
        let text = [&own.text, gap, "x", self.end_of_first(own)].concat();
        let edited = self.with_below(text, own.text.len() + gap.len());
        emptied(self.first, &edited, &own.kept).unwrap_or(edited)
    }

    /// `text` in the place of all from the first block to the last, with what is below as it is then.
    fn with_below(&self, mut text: String, caret: usize) -> Edited {
        let from = self.first.piece().range.start as usize;
        if self.is_open_above(self.last.piece + 1) {
            push_apart(&mut text, &closing_below(self.first));
        }
        let (below, to) = self.below(&text);
        push_apart(&mut text, &below);
        changed(&self.first.text[from..to], from, &text, caret)
    }

    /// `text`, which is that of the first block now, with what comes after it there.
    fn with_end(&self, mut text: String, own: &Own) -> String {
        push_apart(&mut text, self.end_of_first(own));
        text
    }

    /// What the first block has after its text: the closing `#`s, the underline or the fence.
    fn end_of_first(&self, own: &Own) -> &str {
        let first = self.first;
        let piece = first.piece();
        let is_underlined =
            matches!(piece.kind, PieceKind::Heading(_)) && !first.has_heading_marker();
        // Alone, the underline of a heading would be text.
        if first.is_bare() || own.is_empty && is_underlined {
            return "";
        }
        // Code without any line has its text below its block.
        let end = first.block_end();
        &first.text[end.min(piece.content.end as usize)..end]
    }

    /// Whether the first block is code that only the end of an item closed, and the piece at `next`, which
    /// is the first below it now, is in that item.
    fn is_open_above(&self, next: usize) -> bool {
        let (first, last) = (self.first, self.last);
        let piece = first.piece();
        let is_open = matches!(piece.kind, PieceKind::Code(Some(fence)) if !fence.closed);
        let Some(below) = first.split.pieces.get(next).filter(|_| is_open) else {
            return false;
        };
        let shared = shared_between(first, first.piece + 1, next);
        let around = if next == last.piece {
            shared
        } else {
            shared_with(last.piece(), below, last.piece().levels.len())
        };
        Moved::of(first, last, shared, around).shared == piece.levels.len()
    }

    /// The blank line that `block`, the rest of the last one, needs below `text`, which ends in the piece of
    /// `above`. The pieces from `from` on, which are between them, go.
    fn line_before_last(&self, above: Spot<'_>, from: usize, text: &str, block: &str) -> String {
        if above.piece().kind == PieceKind::Empty {
            return String::new();
        }
        let shared = shared_between(above, from, self.last.piece);
        let is_item = matches!(self.last.piece().levels.get(shared), Some(Level::Item(_)));
        line_between(above, text, block, shared, is_item)
    }

    /// What is left of the last block after byte `end`, with the markers of the items that started in the
    /// pieces from `from` on, which go. The caret is where its text starts.
    fn rest_of_last(&self, from: usize, end: usize) -> Lines {
        let last = self.last;
        let piece = last.piece();
        let content = piece.content;
        let mut start = text_start(last);
        let mut new = self.markers_of_last(from);
        if !has_words(piece) {
            return self.code_of_last(new, from, end);
        }
        if new != last.text[last.block_start()..start] {
            // After another marker, the indent of the text itself would be the gap of that one.
            let rest = &last.text[start..content.start as usize];
            start += rest.len() - rest.trim_start_matches([' ', '\t']).len();
        }
        let end = (end as u32).clamp(content.start, content.end);
        if end == content.start {
            let caret = new.len() + content.start as usize - start;
            new.push_str(&last.text[start..last.block_end()]);
            return Lines {
                text: new,
                caret,
                ..Lines::default()
            };
        }
        let made = delete_alone(last, ByteRange::new(content.start, end), &Kept::default());
        let caret = new.len() + made.caret as usize - start;
        new.push_str(&applied(last, &made, start..last.block_end()));
        Lines {
            text: new,
            caret,
            ..Lines::default()
        }
    }

    /// What the first line of the last block starts with, when the items that started in the pieces from
    /// `from` on start there.
    fn markers_of_last(&self, from: usize) -> String {
        let last = self.last;
        let levels = &last.piece().levels;
        let start_of = |level: usize| match levels[level] {
            Level::Item(item) if !item.starts => Some(last.item_pieces(level).start),
            _ => None,
        };
        let moves = |level: usize| start_of(level).is_some_and(|start| start >= from);
        if !(0..levels.len()).any(moves) {
            return last.text[last.block_start()..text_start(last)].to_owned();
        }
        let mut out = String::new();
        let mut is_after_marker = false;
        for (index, level) in levels.iter().enumerate() {
            let prefix = level_of(last, index);
            let Level::Item(item) = level else {
                // Spaces after a marker would be its gap.
                out.push_str(if is_after_marker {
                    prefix.trim_start_matches(' ')
                } else {
                    &prefix
                });
                is_after_marker = false;
                continue;
            };
            let start = start_of(index).unwrap_or(last.piece);
            let marker = last.at_piece(start).marker(index);
            match marker.filter(|_| start >= from) {
                Some(marker) if is_after_marker => {
                    let is_code = last.piece().kind == PieceKind::Code(None);
                    out.push_str(&marker.after_marker(is_code).write());
                }
                Some(marker) => out.push_str(&marker.write()),
                None => out.push_str(&prefix),
            }
            is_after_marker = start >= from;
            // A box is only before text, and not before another marker.
            let is_innermost = index + 1 == levels.len();
            if start >= from && is_innermost && has_words(last.piece()) {
                out.push_str(match item.task {
                    Some(true) => "[x] ",
                    Some(false) => "[ ] ",
                    None => "",
                });
            }
        }
        out
    }
}

/// How many levels the pieces from `from` to `to` have together with the piece of `at`.
fn shared_between(at: Spot<'_>, from: usize, to: usize) -> usize {
    let piece = at.piece();
    let pieces = at.split.pieces[from..=to].iter();
    pieces.fold(piece.levels.len(), |shared, other| {
        shared_with(piece, other, shared)
    })
}

/// Whether the last line of `text`, which ends with a rule, with a fence or with text in the place of its block, is no
/// text.
fn ends_in_marks(text: &str) -> bool {
    text.trim_end().ends_with(['*', '-', '_', '`', '~'])
}

/// Whether the last line of `above`, which ends in the text of `piece` and maybe a line break, is still code by its
/// indent. Without its indent it is text, which goes on in the next line.
fn ends_in_indent(piece: &Piece, above: &str) -> bool {
    let end = trim_break(above, above.len());
    let line = &above[line_start(above, end)..end];
    let is_code = |opening| {
        let mut walk = Walk::new(line);
        walk.levels(piece.levels.iter().copied(), opening)
            && walk.indent(CODE_INDENT) == CODE_INDENT
    };
    is_code(false) || piece.has_marker() && is_code(true)
}

/// The blank line that keeps `block` out of the piece of `at`, when it comes right below `above`, which
/// ends in the text of that piece. They have `shared` levels together, and `is_item` is set if an item
/// starts after those.
fn line_between(at: Spot<'_>, above: &str, block: &str, shared: usize, is_item: bool) -> String {
    let piece = at.piece();
    let is_apart = is_line_above_blank(above, above.len());
    let is_closed = match piece.kind {
        // Text can be in the place of the rule or drawing now.
        PieceKind::Rule => ends_in_marks(above),
        PieceKind::Code(Some(_)) if at.is_bare() => ends_in_marks(above),
        PieceKind::Code(Some(fence)) => fence.closed,
        PieceKind::Code(None) => ends_in_indent(piece, above),
        _ => at.has_heading_marker(),
    };
    let is_next_item = is_item && matches!(piece.levels.get(shared), Some(Level::Item(_)));
    if is_apart || is_closed || is_next_item {
        return String::new();
    }
    let line = &block[..line_end(block, 0)];
    // Only the end of its quote closed the code, and another quote right below would go on with it.
    if matches!(piece.kind, PieceKind::Code(Some(fence)) if !fence.closed) {
        let is_quote = matches!(piece.levels.get(shared), Some(Level::Quote));
        let goes_on = Walk::new(line).levels(piece.levels.iter().copied(), false);
        return if is_quote && goes_on {
            at.line_above(shared)
        } else {
            String::new()
        };
    }
    // A quote of its own goes on with the one above it.
    let runs = (shared..=piece.levels.len()).any(|count| {
        let mut walk = Walk::new(line);
        let has_levels = walk.levels(piece.levels[..count].iter().copied(), false);
        let rest = walk.rest(line);
        let is_in = has_levels || count == shared;
        is_in && (runs_on(&rest) || runs_on(rest.trim_start_matches(' ')))
    });
    if piece.kind == PieceKind::Html || runs {
        at.line_above(shared)
    } else {
        String::new()
    }
}

/// The line break and closing fence that open code needs when more comes below it in the same item.
fn closing_below(at: Spot<'_>) -> String {
    let Some((_, closing)) = fence(at) else {
        return String::new();
    };
    let own = at.piece().level_prefix(at.text, at.piece().levels.len());
    [at.ending.as_str(), &own, &closing].concat()
}

/// What a new line has for the level at `index` of the piece.
pub(super) fn level_of(at: Spot<'_>, index: usize) -> String {
    let before = at.piece().level_prefix(at.text, index);
    let with = at.piece().level_prefix(at.text, index + 1);
    with[before.len().min(with.len())..].to_owned()
}

/// Whether the line that ends at byte `end` is blank, or there is none.
fn is_line_above_blank(text: &str, end: usize) -> bool {
    let line = line_start(text, trim_break(text, end));
    end == 0 || is_blank(&text[line.min(end)..end])
}

/// The edit that also deletes the letter that `edited` has at its caret, as deleting all the text of a
/// block does.
fn emptied(at: Spot<'_>, edited: &Edited, kept: &Kept) -> Option<Edited> {
    let (made, caret) = edited.made.clone().apart_at(at.text, edited.caret);
    let text = made.apply(at.text)?;
    let split = split_text(&text);
    let spot = Spot::find(&text, at.ending, &split, caret)?;
    let letter = ByteRange::new(caret, caret + 1);
    let last = delete_alone(spot, letter, &Kept::default());
    let (made, caret) = last.made.apart_at(&text, last.caret);
    let after = made.apply(&text)?;
    Some(Edited {
        kept: Kept {
            formats: kept.formats,
            ..last.kept
        },
        ..changed(at.text, 0, &after, caret as usize)
    })
}
