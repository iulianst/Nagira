//! Tab and Shift+Tab, and leaving an item or quote.

use std::mem;

use nagira_core::newline::is_break;
use nagira_core::{ByteRange, Replacement};

use super::levels::{Relevel, runs_on, starts};
use super::shown::read;
use super::{Edited, Spot, is_blank};
use crate::indent::Walk;
use crate::pieces::{Level, Piece, PieceKind, Split, line_end, line_start};

/// The columns of one indent in code.
const INDENT: &str = "    ";

/// Nests the item around the caret under the one above it, or indents a line of code.
#[must_use]
pub fn indent(at: Spot<'_>, caret: u32) -> Option<Edited> {
    if matches!(at.piece().kind, PieceKind::Code(_)) {
        return indent_code(at, caret as usize);
    }
    indent_item(at, caret)
}

/// Nests the item around the piece under the one above it. The caret can be on the line of its marker.
#[must_use]
pub fn indent_item(at: Spot<'_>, caret: u32) -> Option<Edited> {
    let (level, _) = at.item()?;
    let pieces = at.item_pieces(level);
    let first = at.at_piece(pieces.start);
    let above = first.at_piece(first.item_before(level)?);
    let Level::Item(parent) = above.piece().levels[level] else {
        return None;
    };
    // The list at the end of the item above goes on.
    let end = first.at_piece(pieces.start - 1);
    let list = end.piece().levels.get(level + 1);
    let marker = match list {
        Some(Level::Item(_)) => {
            let start = end.item_pieces(level + 1).start;
            end.at_piece(start).next_marker(level + 1)?
        }
        _ => first.marker(level)?.first(),
    };
    let parent = " ".repeat(parent.width);
    let change = Relevel {
        at: level,
        drop: 1,
        first: [parent.as_str(), &marker.write()].concat(),
        rest: [parent.as_str(), &" ".repeat(marker.width())].concat(),
    };
    let start = first.block_start();
    let (mut new, mut place) =
        at.relevel(start, pieces.clone(), caret as usize, |_| change.clone());
    // `- a` over `  -` is a heading.
    let is_empty = first.is_marker_alone(level);
    let mut added = None;
    if is_empty && !matches!(list, Some(Level::Item(_))) && !first.is_apart() {
        let blank = first.line_above(level);
        place += blank.len();
        new.insert_str(0, &blank);
        added = Some(ByteRange::new(start as u32, (start + blank.len()) as u32));
    }
    let end = at.split.pieces[pieces.end - 1].range.end as usize;
    let mut edited = at.changed(start..end, &new, place);
    edited.kept.blank = added;
    shows_the_same(at, &edited).then_some(edited)
}

/// Takes the item around the caret out of the one it is in, or a line of code back by one indent.
#[must_use]
pub fn unindent(at: Spot<'_>, caret: u32) -> Option<Edited> {
    if matches!(at.piece().kind, PieceKind::Code(_)) {
        return unindent_code(at, caret as usize);
    }
    unindent_item(at, caret)
}

/// Takes the item around the piece out of the one it is in. The caret can be on the line of its marker.
#[must_use]
pub fn unindent_item(at: Spot<'_>, caret: u32) -> Option<Edited> {
    let edited = outdent(at, caret)?;
    shows_the_same(at, &edited).then_some(edited)
}

/// Checks the box of the task that starts in the piece, or clears it.
#[must_use]
pub fn toggle_task(at: Spot<'_>) -> Option<Replacement> {
    let task = at
        .piece()
        .levels
        .iter()
        .rev()
        .find_map(|level| match level {
            Level::Item(item) if item.starts => item.task,
            _ => None,
        })?;
    let start = at.block_start();
    let marker = &at.text[start..at.piece().content.start as usize];
    let inside = (start + marker.rfind('[')? + 1) as u32;
    Some(Replacement {
        range: ByteRange::new(inside, inside + 1),
        text: if task { " " } else { "x" }.to_owned(),
    })
}

/// Makes the item around the caret the one after the item it is in.
pub(super) fn outdent(at: Spot<'_>, caret: u32) -> Option<Edited> {
    let (level, _) = at.item()?;
    let outer = level.checked_sub(1)?;
    let Level::Item(parent) = at.piece().levels[outer] else {
        return None;
    };
    let pieces = at.item_pieces(level);
    let around = at.item_pieces(outer);
    if around.start == pieces.start {
        return None;
    }
    let marker = at.at_piece(around.start).next_marker(outer)?;
    let width = " ".repeat(marker.width());
    let start = at.at_piece(pieces.start).block_start();
    let (mut new, place) = at.relevel(start, pieces.clone(), caret as usize, |_| Relevel {
        at: outer,
        drop: 2,
        first: marker.write(),
        rest: width.clone(),
    });
    if pieces.end < around.end && at.at_piece(pieces.end).runs_on_at(level) {
        new.push_str(&at.line_above(outer));
    }
    let mut end = at.split.pieces[pieces.end - 1].range.end as usize;
    // What follows in the outer item goes on in this one.
    if parent.width != marker.width() && pieces.end < around.end {
        let (rest, _) = at.relevel(end, pieces.end..around.end, end, |_| Relevel {
            at: outer,
            drop: 1,
            first: width.clone(),
            rest: width.clone(),
        });
        new.push_str(&rest);
        end = at.split.pieces[around.end - 1].range.end as usize;
    }
    Some(at.changed(start..end, &new, place))
}

/// Makes a paragraph of an item that starts in the piece, and takes what is nested in it out with it.
/// The caret is at the start of its text, or on the line of its marker above its first block.
#[must_use]
pub fn leave_item(at: Spot<'_>, caret: u32) -> Option<Edited> {
    let (level, item) = at.item()?;
    let pieces = at.item_pieces(level);
    if at.is_open_at_end(&pieces) {
        return None;
    }
    let change = |_: &Piece| Relevel {
        at: level,
        drop: 1,
        ..Relevel::default()
    };
    let (start, end) = (at.block_start(), at.block_end());
    let (mut new, mut place) = at.relevel(start, pieces.clone(), caret as usize, change);
    if item.task.is_some() {
        let before = new[..place].trim_end_matches([' ', '\t']);
        let boxed = before.rfind('[').unwrap_or(before.len());
        new.replace_range(boxed..place, "");
        place = boxed;
    }
    // Where the text of the first piece ends in `new`.
    let after = at.split.pieces[pieces.end - 1].range.end as usize;
    let rest = new.len() - at.relevel(end, at.piece..pieces.end, end, change).0.len();
    if at.has_text_below(end) {
        new.insert_str(rest, &at.blank_line(level));
    }
    if !at.is_apart() && !(0..level).any(|level| starts(at.piece(), level)) {
        let blank = at.line_above(level);
        new.insert_str(0, &blank);
        place += blank.len();
    }
    Some(at.changed(start..after, &new, place))
}

/// Takes the piece out of its innermost quote.
pub(super) fn leave_quote(at: Spot<'_>) -> Edited {
    let level = at.piece().levels.len() - 1;
    let (start, end) = (at.block_start(), at.block_end());
    let content = at.piece().content.start as usize;
    let (new, place) = at.relevel(start, at.piece..at.piece + 1, content, |_| Relevel {
        at: level,
        drop: 1,
        ..Relevel::default()
    });
    // The blank lines after it stay in the quote.
    let lines = at.text[start..end].split_inclusive(is_break).count();
    let mut new: String = new.split_inclusive(is_break).take(lines).collect();
    let mut place = place;
    let kept = new.trim_end_matches(is_break).len();
    new.truncate(kept.max(place));
    let next = line_end(at.text, end);
    if runs_on(&at.text[next..line_end(at.text, next)]) {
        new.push_str(&at.blank_line(level));
    }
    if !at.is_apart() && !(0..level).any(|level| starts(at.piece(), level)) {
        let blank = at.line_above(level);
        new.insert_str(0, &blank);
        place += blank.len();
    }
    at.changed(start..end, &new, place)
}

/// Where the code of the line with the caret starts. `None` for code beside the marker of an item, and
/// when a tab before it is only partly indent.
fn code_line(at: Spot<'_>, caret: usize) -> Option<usize> {
    let piece = at.piece();
    let content = piece.content.start as usize..=piece.content.end as usize;
    let line = line_start(at.text, caret).max(*content.start());
    let source = &at.text[line..line_end(at.text, line)];
    // Code without lines has the caret where the next line starts, which is not code.
    let has_line = !piece.content.is_empty() || (is_blank(source) && !source.is_empty());
    let start = line + piece.line_prefix(at.text, line);
    let mut walk = Walk::new(source);
    walk.levels(piece.levels.iter().copied(), false);
    walk.indent(piece.code_indent());
    let is_whole = walk.rest(source).len() == source.len() - walk.bytes();
    let is_line = line == line_start(at.text, line);
    (content.contains(&caret) && has_line && is_line && is_whole).then_some(start)
}

fn indent_code(at: Spot<'_>, caret: usize) -> Option<Edited> {
    let line = code_line(at, caret)?;
    let content = at.piece().content;
    let mut start = content.start as usize;
    let mut has_tabs = false;
    while start < content.end as usize && !has_tabs {
        has_tabs = at.text[start + at.piece().line_prefix(at.text, start)..].starts_with('\t');
        start = line_end(at.text, start);
    }
    let new = if has_tabs { "\t" } else { INDENT };
    let new = [at.missing_space(line), new].concat();
    let mut edited = at.changed(line..line, &new, new.len());
    edited.caret = (caret.max(line) + new.len()) as u32;
    keeps_the_blocks(at, &edited).then_some(edited)
}

fn unindent_code(at: Spot<'_>, caret: usize) -> Option<Edited> {
    let line = code_line(at, caret)?;
    let rest = &at.text[line..];
    let spaces = rest
        .bytes()
        .take(INDENT.len())
        .take_while(|&b| b == b' ')
        .count();
    let count = if rest.starts_with('\t') { 1 } else { spaces };
    if count == 0 {
        return None;
    }
    let mut edited = at.changed(line..line + count, "", 0);
    edited.caret = caret.saturating_sub(count).max(line) as u32;
    keeps_the_blocks(at, &edited).then_some(edited)
}

/// Whether the document shows the same text in the same formats after `edited`.
fn shows_the_same(at: Spot<'_>, edited: &Edited) -> bool {
    compare(at, edited, look)
}

/// Whether the document has the same blocks after `edited`, which only changes blank space.
pub(super) fn keeps_the_blocks(at: Spot<'_>, edited: &Edited) -> bool {
    compare(at, edited, |text, piece, _| {
        let mut words = piece.unprefixed(text);
        words.retain(|c| !c.is_whitespace());
        (mem::discriminant(&piece.kind), piece.levels.clone(), words)
    })
}

/// Whether `what` is the same for the pieces before and after `edited`.
fn compare<T: PartialEq>(
    at: Spot<'_>,
    edited: &Edited,
    what: impl Fn(&str, &Piece, &Split) -> T,
) -> bool {
    let Some(text) = edited.made.apply(at.text) else {
        return false;
    };
    let mut after = at.split.clone();
    let changed = after.update(&text, &edited.made);
    let start = changed.removed.start;
    let before = at.split.pieces[changed.removed].iter();
    let pieces = &after.pieces[start..start + changed.added];
    before
        .map(|piece| what(at.text, piece, at.split))
        .eq(pieces.iter().map(|piece| what(&text, piece, &after)))
}

/// What shows of a piece: its kind, and each character with its formats.
fn look(text: &str, piece: &Piece, split: &Split) -> (PieceKind, Vec<(String, [bool; 5])>) {
    let kind = match piece.kind {
        PieceKind::Code(Some(_)) => PieceKind::Code(None),
        kind => kind,
    };
    if matches!(piece.kind, PieceKind::Paragraph | PieceKind::Heading(_)) {
        let shown = read(text, piece, &split.definitions).shown;
        let look = shown.into_iter().map(|shown| {
            let [strong, emphasis, struck] = shown.formats.map(|marks| marks.is_some());
            let formats = [
                strong,
                emphasis,
                struck,
                shown.code.is_some(),
                shown.link.is_some(),
            ];
            (shown.text.into_owned(), formats)
        });
        return (kind, look.collect());
    }
    let content = piece.content.end as usize;
    let mut line = piece.content.start as usize;
    let mut out = Vec::new();
    while line < content {
        let end = line_end(text, line).min(content);
        let start = (line + piece.line_prefix(text, line)).min(end);
        let source = &text[start..end];
        let source = if is_blank(source) {
            source.trim_start_matches([' ', '\t'])
        } else {
            source
        };
        out.push((source.to_owned(), [false; 5]));
        line = end;
    }
    (kind, out)
}
