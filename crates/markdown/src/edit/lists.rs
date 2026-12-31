//! Tab and Shift+Tab, and leaving an item or quote.

use std::mem;

use nagira_core::newline::is_break;
use nagira_core::{ByteRange, Replacement};

use super::fences::with_longer_fences;
use super::levels::{Relevel, runs_on, starts};
use super::shift::{nest, raise};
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
    let item = at.item_pieces(level).start;
    let edited = nest(at, level, &[item], ByteRange::new(caret, caret))?.edited;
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
    let item = at.item_pieces(level).start;
    let shifted = raise(at, level, &[item], ByteRange::new(caret, caret))?;
    Some(shifted.edited)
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
    let start = line + piece.line_prefix(at.text, line);
    let mut walk = Walk::new(source);
    walk.levels(piece.levels.iter().copied(), false);
    walk.indent(piece.code_indent());
    // Code without lines has the caret where the next line starts, which is not code. A `>` there can be text.
    let rest = walk.rest(source);
    let is_empty_line = rest.trim_matches([' ', '\t', '\r', '\n']).is_empty() && !source.is_empty();
    let has_line = !piece.content.is_empty() || is_empty_line;
    let is_whole = rest.len() == source.len() - walk.bytes();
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
    let place = ByteRange::new(line as u32, line as u32);
    // A tab that starts here can be the last of the indent and the first of the code. It stays so behind the new one.
    let mut edited = if at.text[line..].starts_with('\t') {
        at.changed(line..line, new, new.len())
    } else {
        at.write_code(place, new, "")
    };
    let added = edited.made.text.len() - edited.made.range.len() as usize;
    edited.caret = (caret.max(line) + added) as u32;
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
    let edited = with_longer_fences(at, edited);
    keeps_the_blocks(at, &edited).then_some(edited)
}

/// Whether the document shows the same text in the same formats after `edited`.
pub(super) fn shows_the_same(at: Spot<'_>, edited: &Edited) -> bool {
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
    let lines = lines(text, piece).map(|line| (line.to_owned(), [false; 5]));
    (kind, lines.collect())
}

/// The lines of code, HTML or source without their prefix. A blank one has no spaces.
fn lines<'a>(text: &'a str, piece: &Piece) -> impl Iterator<Item = &'a str> {
    let content = piece.content.end as usize;
    let mut line = piece.content.start as usize;
    std::iter::from_fn(move || {
        if line >= content {
            return None;
        }
        let end = line_end(text, line).min(content);
        let start = (line + piece.line_prefix(text, line)).min(end);
        line = end;
        let source = &text[start..end];
        Some(if is_blank(source) {
            source.trim_start_matches([' ', '\t'])
        } else {
            source
        })
    })
}
