//! The end of a code block: the one that a fence just typed gets, and the one typed where there is one already.

use nagira_core::newline::LineEnding;
use nagira_core::{ByteRange, Replacement};

use super::between::fence;
use super::{Edited, Kept, Spot, insert_plain};
use crate::pieces::{Piece, PieceKind, Place, Split, line_end, line_start, trim_break};

/// Writes an empty line of code below the opening fence in the piece, with the caret on it, and the closing fence
/// below that. It is for a fence that was just typed: the code of an older one that has no end would become text. A
/// fence further down is no reason to leave the end out, as it is of another block. `None` without an opening fence,
/// and where the line right below it is its end already.
#[must_use]
pub fn end_code(at: Spot<'_>) -> Option<Edited> {
    let piece = at.piece();
    let end = piece.language(at.text)?.end;
    let (_, closing) = fence(at)?;
    // The lines below can have their marks in another form, so the ones on the line of the fence count.
    let opening = Piece {
        content: ByteRange::new(end, end),
        ..piece.clone()
    };
    let line = [at.ending.as_str(), &opening.prefix(at.text)].concat();
    let new = [line.as_str(), &line, &closing].concat();
    let end = end as usize;
    let edited = at.changed(end..end, &new, line.len());
    let is_ended = is_closed(piece) && at.has_no_line() && !is_above_code(at, &edited);
    (!is_ended).then_some(edited)
}

/// Whether the line below the code that `edited` ends opens code too, and that has an end of its own.
fn is_above_code(at: Spot<'_>, edited: &Edited) -> bool {
    let below =
        made_in(at, &edited.made).and_then(|(_, split)| split.pieces.into_iter().nth(at.piece + 1));
    below.is_some_and(|below| is_closed(&below))
}

/// The text with `made` in it, and its pieces. Only what `made` changed is split again.
fn made_in(at: Spot<'_>, made: &Replacement) -> Option<(String, Split)> {
    let text = made.apply(at.text)?;
    let mut split = at.split.clone();
    split.update(&text, made);
    Some((text, split))
}

/// Puts `new` in place of `range` in code, if that makes a closing fence of the line with the caret, right above the one
/// that has closed the code so far. That line goes and the caret is behind the fence that was there. As the second of
/// two, that fence would open code, with all the text below in it. `None` if the text makes no such line.
pub(super) fn insert_end(at: Spot<'_>, range: ByteRange, new: &str, kept: &Kept) -> Option<Edited> {
    let (text, piece) = (at.text, at.piece());
    if !is_closed(piece) || !matches!(piece.place, Place::Only | Place::Last) {
        return None;
    }
    let content = piece.content.end as usize;
    let end = if at.has_no_line() {
        content
    } else {
        line_end(text, content)
    };
    // Whole lines are pasted with a line break at their end. Text behind the caret needs it.
    let rest = text.get(at.after_prefix(range.end as usize).min(end)..end)?;
    let is_last = rest[..trim_break(rest, rest.len())]
        .trim_matches([' ', '\t'])
        .is_empty();
    let new = if is_last {
        &new[..trim_break(new, new.len())]
    } else {
        new
    };
    let Edited { made, caret, .. } = insert_plain(at, range, new, kept);
    let (made, caret) = made.apart_at(text, caret);
    let line = line_start(text, made.range.start as usize);
    let before = &text[line..made.range.start as usize];
    let lines = [before, &made.text, text.get(made.range.end as usize..end)?].concat();
    let last = line_start(&lines, trim_break(&lines, lines.len()));
    // Most text is no fence, so the pieces are only cut again for what looks like one.
    let is_marks = lines[last..].trim_end().ends_with(&fence(at)?.1);
    if !is_marks || (caret as usize) < line + last {
        return None;
    }
    let marks_end = end + text[end..line_end(text, end)].trim_end().len();
    let new = [&lines[..last], &text[end..marks_end]].concat();
    let ended = at.changed(line..marks_end, &new, new.len());
    // Code that came with the text can end in the same way, and the fence that was there not be its end.
    let is_end = |made: &Replacement, caret| {
        made_in(at, made).is_some_and(|(text, split)| is_on_end(&text, at.ending, &split, caret))
    };
    (is_end(&made, caret) && is_end(&ended.made, ended.caret)).then_some(ended)
}

/// Whether `caret` is on the line of a closing fence.
fn is_on_end(text: &str, ending: LineEnding, split: &Split, caret: u32) -> bool {
    let line = line_start(text, caret as usize) as u32;
    Spot::find(text, ending, split, caret).is_some_and(|at| {
        let code = at.piece();
        is_closed(code) && code.range.start < line && code.content.end <= line
    })
}

fn is_closed(piece: &Piece) -> bool {
    matches!(piece.kind, PieceKind::Code(Some(fence)) if fence.closed)
}
