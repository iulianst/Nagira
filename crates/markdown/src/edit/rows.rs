//! Keys on an empty row: a caret in blank lines, which are in no block.

use nagira_core::newline::LineEnding;

use super::lists::keeps_the_blocks;
use super::{Edited, Spot, is_blank};
use crate::pieces::{Piece, PieceKind, Split, line_end, line_start, trim_break};

/// Goes out of a quote. On any other empty row nothing happens.
#[must_use]
pub fn enter_on_row(text: &str, ending: LineEnding, caret: u32) -> Option<Edited> {
    let caret = caret as usize;
    let line = line_start(text, caret);
    let quote = text[line..caret].rfind('>')?;
    let row = text[line..line + quote].to_owned();
    // The blank line between the quote and the row is in neither.
    let above = line_start(text, trim_break(text, line));
    let is_apart = line > 0 && is_blank(&text[above..line]);
    let start = if is_apart { above } else { line };
    let new = [row.trim_end(), ending.as_str(), &row].concat();
    let start_length = new.len();
    Some(super::changed(
        &text[start..caret],
        start,
        &new,
        start_length,
    ))
}

/// Deletes the rows from the end of the block above to the caret, and a rule above them.
#[must_use]
pub fn backspace_on_row(
    text: &str,
    ending: LineEnding,
    split: &Split,
    caret: u32,
) -> Option<Edited> {
    let caret = caret as usize;
    let is_empty = |piece: &Piece| piece.kind == PieceKind::Empty;
    let has_no_text = is_blank(text) && split.pieces.iter().all(is_empty);
    if split.pieces.is_empty() || caret == 0 && has_no_text {
        // With no text at all, the rows below the first one go too, also those of a quote.
        let end = if caret == 0 { text.len() } else { caret };
        return (end > 0).then(|| super::changed(&text[..end], 0, "", 0));
    }
    let line = line_start(text, caret);
    let above = split
        .pieces
        .iter()
        .rposition(|piece| (piece.content.start as usize) < line);
    let Some(piece) = above else {
        return (caret > 0).then(|| super::changed(&text[..caret], 0, "", 0));
    };
    let above = Spot {
        text,
        ending,
        split,
        piece,
    };
    let content = above.piece().content.end as usize;
    let end = above.block_end();
    match above.piece().kind {
        PieceKind::Table | PieceKind::Cell => None,
        PieceKind::Code(_) | PieceKind::Html | PieceKind::Source => Some(Edited::moved(content)),
        PieceKind::Rule if above.piece().has_marker() => {
            let start = above.piece().content.start as usize;
            Some(above.changed(start..caret, "", 0))
        }
        PieceKind::Rule => {
            let row = &text[line..caret];
            Some(above.changed(above.block_start()..caret, row, row.len()))
        }
        PieceKind::Paragraph | PieceKind::Heading(_) | PieceKind::Empty => {
            if line == line_end(text, end)
                && let Some(edited) = without_hard_break(above, caret)
            {
                return Some(edited);
            }
            let below = line_end(text, caret);
            let is_joined = !is_blank(&text[below..line_end(text, below)]);
            let new = if is_joined {
                above.blank_line(above.piece().levels.len())
            } else {
                String::new()
            };
            let mut edited = above.changed(end..caret, &new, 0);
            edited.caret = content as u32;
            Some(edited)
        }
    }
}

/// Deletes the row with byte `caret`, right below a paragraph that ends in the spaces of a hard line
/// break, and those spaces. `None` if there is no such break, or the next line would join the paragraph.
fn without_hard_break(above: Spot<'_>, caret: usize) -> Option<Edited> {
    let content = above.piece().content.start as usize;
    let words = above.text[content..above.block_end()].trim_end_matches(' ');
    let start = content + words.len();
    if above.piece().kind != PieceKind::Paragraph || above.block_end() < start + 2 {
        return None;
    }
    let edited = above.changed(start..caret, "", 0);
    keeps_the_blocks(above, &edited).then_some(edited)
}

/// Deletes the row, so that the caret is at the start of the block below.
#[must_use]
pub fn delete_on_row(text: &str, ending: LineEnding, split: &Split, caret: u32) -> Option<Edited> {
    let caret = caret as usize;
    let piece = split
        .pieces
        .iter()
        .position(|piece| piece.content.start as usize > caret)?;
    let below = Spot {
        text,
        ending,
        split,
        piece,
    };
    let mut start = line_start(text, caret);
    let above = line_start(text, trim_break(text, start));
    if start > 0 && !is_blank(&text[above..start]) {
        start = line_end(text, caret);
    }
    let first = match below.piece().range.start as usize {
        first if first > caret => first,
        _ => below.block_start(),
    };
    let content = below.piece().content.start as usize;
    let first = first.max(start);
    let mut edited = below.changed(start..first, "", 0);
    edited.caret = (content - (first - start)) as u32;
    Some(edited)
}
