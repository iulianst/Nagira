//! Enter, and Shift+Enter.

use std::ops::Range;

use super::levels::{Relevel, starts};
use super::lists::{leave_item, leave_quote, outdent};
use super::paragraph::{Cut, Paragraph};
use super::{Above, Edited, Gap, Kept, Spot, is_blank};
use crate::inline::{InlineKind, inlines};
use crate::pieces::{Level, Piece, PieceKind, Place, line_end, line_start, trim_break};

/// How many pieces on each side are searched for a hard line break to copy.
const NEAR: usize = 32;

/// Starts a new paragraph, item or line at the caret.
#[must_use]
pub fn enter(at: Spot<'_>, caret: u32) -> Option<Edited> {
    let piece = at.piece();
    let caret = caret as usize;
    let content = piece.content.start as usize..piece.content.end as usize;
    if matches!(piece.kind, PieceKind::Code(Some(_))) && caret < content.start {
        return Some(enter_code(at, caret));
    }
    if caret > content.end || matches!(piece.kind, PieceKind::Rule | PieceKind::Table) {
        return Some(new_row(at, at.block_end().max(caret)));
    }
    match piece.kind {
        PieceKind::Paragraph | PieceKind::Heading(_) => split_text(at, caret),
        PieceKind::Empty => leave(at),
        _ => {
            let prefix = piece.prefix(at.text);
            let new = [at.ending.as_str(), &prefix].concat();
            if at.has_no_line() {
                let lines = [&prefix, new.as_str(), at.ending.as_str()].concat();
                return Some(at.changed(caret..caret, &lines, prefix.len() + new.len()));
            }
            let caret = at.after_prefix(caret);
            let mut edited = at.changed(caret..caret, &new, new.len());
            // The last line of HTML ends it, but indented code always goes on.
            let goes_on = match piece.kind {
                PieceKind::Code(None) => true,
                PieceKind::Html => caret < content.end,
                _ => false,
            };
            edited.kept.is_in_block =
                goes_on && is_blank(&at.text[caret..line_end(at.text, caret)]);
            Some(edited)
        }
    }
}

/// Puts an empty row for a paragraph below the block. In an item, the paragraph is in it too, unless
/// only the end of the item ends the block.
#[must_use]
pub fn row_below(at: Spot<'_>) -> Edited {
    let levels = if at.split.is_open_html(at.text, at.piece) {
        0
    } else {
        at.piece().levels.len()
    };
    let end = at.block_end();
    let (row, caret) = row_after(at, end, levels);
    at.changed(end..end, &row, caret)
}

/// Puts an empty row for a paragraph above the block, in its first `levels` levels. `None` if it does not
/// have more than those, or if a quote or item around it goes on above the row.
#[must_use]
pub fn row_above(at: Spot<'_>, levels: usize) -> Option<Edited> {
    let start = at.block_start();
    let quotes = |line: &str| {
        let marks = line.trim_start_matches([' ', '\t', '>']);
        line[..line.len() - marks.len()].matches('>').count()
    };
    let above = &at.text[line_start(at.text, trim_break(at.text, start))..start];
    let is_quote = |level: &Level| *level == Level::Quote;
    let own = &at.piece().levels;
    if levels >= own.len() || !own.iter().all(is_quote) || quotes(above) > levels {
        return None;
    }
    let prefix = at.piece().level_prefix(at.text, levels);
    let row = [&prefix, &at.blank_line(levels), at.ending.as_str()].concat();
    Some(as_row(at.changed(start..start, &row, prefix.len())))
}

/// Goes from the line of the opening fence to the code, which gets a line if it has none.
fn enter_code(at: Spot<'_>, caret: usize) -> Edited {
    let piece = at.piece();
    let content = piece.content.start as usize;
    let line = &at.text[content..line_end(at.text, content)];
    let has_line =
        !piece.content.is_empty() || (is_blank(line) && line_end(at.text, caret) == content);
    if has_line
        && content > line_start(at.text, caret)
        && at.text[..content].ends_with(['\r', '\n'])
    {
        let caret = content + piece.line_prefix(at.text, content);
        return at.changed(caret..caret, "", 0);
    }
    let end = caret
        + at.text[caret..]
            .find(['\r', '\n'])
            .unwrap_or(at.text.len() - caret);
    let new = [at.ending.as_str(), &piece.prefix(at.text)].concat();
    at.changed(end..end, &new, new.len())
}

/// Puts an empty row for a paragraph after byte `end`, the end of a line.
fn new_row(at: Spot<'_>, end: usize) -> Edited {
    let (row, caret) = row_after(at, end, at.piece().levels.len());
    as_row(at.changed(end..end, &row, caret))
}

fn as_row(mut edited: Edited) -> Edited {
    edited.kept.is_row = true;
    edited
}

/// An empty row in the first `levels` levels for after byte `end`, and where the caret is in it.
fn row_after(at: Spot<'_>, end: usize, levels: usize) -> (String, usize) {
    let mut row = paragraph_break(at, levels);
    let caret = row.len();
    if at.has_text_below(end) {
        row.push_str(&at.blank_line(levels));
    }
    (row, caret)
}

/// A blank line, and the start of the line after it.
fn paragraph_break(at: Spot<'_>, levels: usize) -> String {
    let prefix = at.piece().level_prefix(at.text, levels);
    [&at.blank_line(levels), at.ending.as_str(), &prefix].concat()
}

/// Goes out of an item or quote without text.
fn leave(at: Spot<'_>) -> Option<Edited> {
    match at.piece().levels.last()? {
        Level::Quote => Some(leave_quote(at)),
        Level::Item(_) => outdent(at, at.piece().content.start)
            .or_else(|| leave_item(at, at.piece().content.start)),
    }
}

/// Splits a paragraph or heading.
fn split_text(at: Spot<'_>, caret: usize) -> Option<Edited> {
    let cut = Paragraph::new(at).cut(caret);
    let (before, after) = cut.spaces.clone();
    let is_inside = !cut.is_at_start && !cut.is_at_end;
    let open = cut.open.len() as u32;
    let mut edited = split_at(at, cut)?;
    if is_inside && !(before.is_empty() && after.is_empty()) {
        edited.kept.gap = Some(Gap {
            at: edited.caret - open,
            before,
            after,
        });
    }
    Some(edited)
}

fn split_at(at: Spot<'_>, mut cut: Cut) -> Option<Edited> {
    let content = at.piece().content;
    // An underline and closing `#`s stay with a heading.
    let mut tail = content.end as usize..at.block_end();
    // The bytes from the cut to the text after it.
    let mut marker = 0;
    let is_above = cut.is_at_start && !cut.is_at_end;
    if is_above {
        // All of the block comes after the new row.
        let start = heading_start(at);
        marker = content.start as usize - start;
        cut.range = start..start;
        tail = start..start;
    }
    if let Some((level, _)) = at.item() {
        let edited = next_item(at, level, &cut, tail)?;
        let caret = edited.caret + marker as u32;
        return Some(Edited { caret, ..edited });
    }
    if cut.is_at_end {
        let (row, caret) = row_after(at, tail.end, at.piece().levels.len());
        let new = [&at.text[tail.clone()], &row].concat();
        let edited = at.changed(cut.range.start..tail.end, &new, tail.len() + caret);
        let is_whole = matches!(at.piece().place, Place::Only | Place::Last);
        return Some(if is_whole { as_row(edited) } else { edited });
    }
    let mut new = [
        &cut.close,
        &at.text[tail.clone()],
        &paragraph_break(at, at.piece().levels.len()),
        &cut.open,
    ]
    .concat();
    if is_above && matches!(at.piece().place, Place::Only | Place::First) {
        return Some(as_row(at.changed(cut.range, &new, 0)));
    }
    let caret = new.len() + marker;
    let blank = line_below_split(at, &cut);
    if tail.is_empty() && blank.is_empty() {
        return Some(at.changed(cut.range, &new, caret));
    }
    new.push_str(&at.text[cut.range.end..tail.start]);
    new.push_str(&blank);
    Some(at.changed(cut.range.start..tail.end, &new, caret))
}

/// The blank line that the text after a cut needs below it. A heading needs none, but that text is plain.
fn line_below_split(at: Spot<'_>, cut: &Cut) -> String {
    let is_heading = matches!(at.piece().kind, PieceKind::Heading(_));
    if !is_heading || cut.is_at_start || cut.is_at_end {
        return String::new();
    }
    at.line_before_next()
}

/// Where the marker of a heading starts, or its text if it is underlined.
pub(super) fn heading_start(at: Spot<'_>) -> usize {
    let content = at.piece().content.start as usize;
    let line = &at.text[line_start(at.text, content)..content];
    let marks = line.trim_end_matches([' ', '\t']).trim_end_matches('#');
    if line.trim_end_matches([' ', '\t']).len() == marks.len() {
        return content;
    }
    content - (line.len() - marks.len())
}

/// Starts the next item with the text after the cut. What is nested in this one goes with it.
fn next_item(at: Spot<'_>, level: usize, cut: &Cut, tail: Range<usize>) -> Option<Edited> {
    let pieces = at.item_pieces(level);
    let first = at.at_piece(pieces.start);
    let Level::Item(item) = first.piece().levels[level] else {
        return None;
    };
    let marker = first.next_marker(level)?;
    let mut new = [&cut.close, &at.text[tail.clone()]].concat();
    if is_loose(at, level, &pieces) {
        new.push_str(&at.blank_line(level));
    }
    new.push_str(at.ending.as_str());
    new.push_str(&at.piece().level_prefix(at.text, level));
    new.push_str(&marker.write());
    if item.task.is_some() {
        new.push_str("[ ] ");
    }
    new.push_str(&cut.open);
    let caret = new.len();
    let rest = " ".repeat(marker.width());
    let change = |_: &Piece| Relevel {
        at: level,
        drop: 1,
        first: rest.clone(),
        rest: rest.clone(),
    };
    let same_width = marker.width() == item.width;
    let write = |from: usize| {
        let end = at.split.pieces[pieces.end - 1].range.end as usize;
        if same_width {
            return at.text[from..end].to_owned();
        }
        at.relevel(from, at.piece..pieces.end, from, change).0
    };
    let blank = line_below_split(at, cut);
    if tail.is_empty() && blank.is_empty() {
        new.push_str(&write(cut.range.end));
    } else {
        new.push_str(&at.text[cut.range.end..tail.start]);
        new.push_str(&blank);
        new.push_str(&write(tail.end));
    }
    let end = at.split.pieces[pieces.end - 1].range.end as usize;
    // What is right below the text is the first block of the new item until that has text.
    let next = at.split.pieces.get(at.piece + 1);
    let is_above = cut.is_at_end
        && next.is_some_and(|next| pieces.end > at.piece + 1 || !next.has_marker())
        && at.has_text_below(at.block_end());
    if cut.is_at_start && at.piece == pieces.start {
        // This item is empty now.
        let start = at.block_start();
        let own = [&at.line_above_empty(), &at.text[start..cut.range.start]].concat();
        return Some(at.changed(start..end, &(own.clone() + &new), own.len() + caret));
    }
    let mut edited = at.changed(cut.range.start..end, &new, caret);
    edited.kept.above = is_above.then(|| Above {
        at: edited.caret,
        // The line right below a heading can be plain text.
        end: match at.piece().kind {
            PieceKind::Heading(_) => at.line_before_next(),
            _ => String::new(),
        },
    });
    Some(edited)
}

/// Whether the items of the list around the piece have blank lines between them. An only item has
/// them if there are some inside it.
fn is_loose(at: Spot<'_>, level: usize, pieces: &Range<usize>) -> bool {
    let first = at.at_piece(pieces.start);
    let after = at
        .split
        .pieces
        .get(pieces.end)
        .map(|_| at.at_piece(pieces.end));
    let is_next =
        |after: &Spot<'_>| starts(after.piece(), level) && after.item_before(level).is_some();
    let after = after.filter(is_next);
    if first.item_before(level).is_some() || after.is_some() {
        let is_apart = first.item_before(level).is_some() && first.is_apart();
        return is_apart || after.is_some_and(Spot::is_apart);
    }
    at.piece > pieces.start || (at.piece + 1 < pieces.end && at.at_piece(at.piece + 1).is_apart())
}

/// Breaks the line without ending the paragraph. In code it is the same as Enter.
#[must_use]
pub fn hard_break(at: Spot<'_>, caret: u32) -> Option<Edited> {
    let piece = at.piece();
    if matches!(
        piece.kind,
        PieceKind::Code(_) | PieceKind::Html | PieceKind::Source
    ) {
        return enter(at, caret);
    }
    if piece.kind != PieceKind::Paragraph || caret > piece.content.end {
        return None;
    }
    let paragraph = Paragraph::new(at);
    let cut = paragraph.cut(caret as usize);
    let prefix = piece.prefix(at.text);
    if cut.is_at_start || cut.is_in_code {
        return None;
    }
    if cut.is_at_end {
        let new = ["  ", at.ending.as_str(), &prefix].concat();
        let end = piece.content.end as usize;
        return Some(at.changed(cut.range.start..end, &new, new.len()));
    }
    let mark = near_break(at).unwrap_or("\\");
    let source = [mark, at.ending.as_str(), &prefix].concat();
    Some(paragraph.insert_break(&cut, &source))
}

/// The form of the nearest hard line break.
fn near_break(at: Spot<'_>) -> Option<&'static str> {
    let count = at.split.pieces.len();
    let near = (0..NEAR).flat_map(|far| [at.piece.checked_sub(far), Some(at.piece + far)]);
    near.flatten()
        .filter(|&near| near < count)
        .find_map(|near| {
            let piece = &at.split.pieces[near];
            if piece.kind != PieceKind::Paragraph {
                return None;
            }
            let inlines = inlines(at.text, piece, &at.split.definitions);
            let found = inlines
                .iter()
                .find(|inline| inline.kind == InlineKind::HardBreak)?;
            let is_backslash = at.text[found.range.start as usize..].starts_with('\\');
            Some(if is_backslash { "\\" } else { "  " })
        })
}

impl Edited {
    /// An edit that only moves the caret.
    pub(super) fn moved(caret: usize) -> Self {
        super::edited(
            nagira_core::ByteRange::new(caret as u32, caret as u32),
            String::new(),
            Kept::default(),
        )
    }
}
