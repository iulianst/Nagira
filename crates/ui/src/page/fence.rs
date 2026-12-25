//! The fence of code that was just typed: Enter on its line ends the code too.

use nagira_core::{ByteRange, Replacement};

use super::{Active, Page, Where};

/// The line that the caret is on, as it was since the caret came there.
#[derive(Clone, Copy, Debug)]
pub(super) struct Line {
    /// Where it is, without its line break.
    range: ByteRange,
    fence: Fence,
}

/// The opening fence that is or was on the line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Fence {
    None,
    /// It was typed there, so Enter ends its code. It can be plain text for a while, until it is put right.
    New,
    /// It was there before. Where nothing else is known, a fence is an old one.
    Old,
}

/// The line with the caret, moved along by an edit.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Moved {
    /// `None` if the line went, or is a part of the one above.
    line: Option<Line>,
    /// The text put in, if it was typed and can have made a fence.
    typed: Option<ByteRange>,
    /// Whether that text went where no fence was: in text, or in an item without text.
    is_in_text: bool,
    /// Whether what is left of an old fence can be on another line now, as below a new row.
    has_old: bool,
    /// Whether the line was not known before, as with a selection that ends in another block.
    is_unknown: bool,
}

impl Page {
    /// Whether the caret is on the line of a fence that was typed since it came there.
    pub(super) fn is_on_new_fence(&self, text: &str) -> bool {
        let line = self.line.filter(|line| line.fence == Fence::New);
        line.is_some_and(|line| line.range == line_of(text, self.active.caret))
            && self.is_on_fence(text)
    }

    /// Whether the caret is on the line of an opening fence.
    pub(super) fn is_on_fence(&self, text: &str) -> bool {
        let Where::Language(piece) = self.active.place else {
            return false;
        };
        // From an item without text, the caret can be above the block that the item starts with.
        let language = self.split.pieces[piece].language(text);
        language.is_some_and(|at| line_of(text, at.start) == line_of(text, self.active.caret))
    }

    /// The line with the caret after `made`, which is not made yet. `typed` is the text put in, if it was typed.
    pub(super) fn moved_line(&self, made: &Replacement, typed: Option<ByteRange>) -> Moved {
        let ByteRange { start, end } = made.range;
        let new_end = start + made.text.len() as u32;
        let Some(line) = self.line else {
            return Moved {
                typed,
                is_unknown: true,
                ..Moved::default()
            };
        };
        let own = line.range;
        // A key changes the lines around the one with the caret too, but only deletes that one if it is empty.
        let is_on_line = self.has_only_selected(own);
        let is_key = typed.is_none() && is_on_line;
        let is_gone = start < own.start && own.start <= end
            || start <= own.start && own.end < end && (own.is_empty() || !is_key);
        let by = |at: u32| at - end + new_end;
        let range = if end < own.start {
            ByteRange::new(by(own.start), by(own.end))
        } else {
            own
        };
        // The marks of an old fence are there already.
        let is_above = self.kept.above.is_some();
        let was_on_fence = matches!(self.active.place, Where::Language(_)) && !is_above;
        let is_in_text = matches!(self.active.place, Where::Piece(_)) && !self.is_in_code();
        Moved {
            line: (!is_gone).then_some(Line { range, ..line }),
            typed: typed.filter(|_| !was_on_fence),
            is_in_text: is_in_text || is_above,
            // From an empty item above code, typed text goes to a line of its own.
            has_old: line.fence == Fence::Old && is_on_line && (is_key || !is_above),
            is_unknown: false,
        }
    }

    /// Whether nothing is selected outside of `line`.
    fn has_only_selected(&self, line: ByteRange) -> bool {
        let Active {
            origin,
            from,
            placed,
            ..
        } = self.active;
        let is_inside = || {
            let selected = origin.range(ByteRange::new(from as u32, placed as u32));
            selected.is_some_and(|at| line.start <= at.start && at.end <= line.end)
        };
        self.selected.is_none() && (from == placed || is_inside())
    }

    /// Looks at the line that the caret is on now. Each move of the caret and each edit goes through here. A fence on a
    /// line that the caret comes to is an old one.
    pub(super) fn see_line(&mut self, text: &str, moved: Moved) {
        let range = line_of(text, self.active.caret);
        if self
            .selected
            .is_some_and(|selected| line_of(text, selected.caret) != range)
        {
            self.line = None;
            return;
        }
        if matches!(
            self.active.place,
            Where::New(_) | Where::Below(_) | Where::End
        ) {
            // The caret is in a row beside the line.
            let fence = Fence::None;
            self.line = Some(Line { range, fence });
            return;
        }
        let known = moved.line.filter(|line| line.range.start == range.start);
        let is_typed = moved.typed.is_some_and(|typed| {
            let is_there = typed.start <= range.end && range.start <= typed.end;
            let is_written = typed.start <= range.start && range.start <= typed.end;
            let was_old = moved.line.is_some_and(|line| line.fence == Fence::Old);
            if moved.is_unknown {
                // Marks that were there can be left of an old fence.
                marks_of(text, range)
                    .is_some_and(|marks| typed.start <= marks.start && marks.end <= typed.end)
            } else {
                known.is_some()
                    || moved.line.is_none()
                    || (is_written && !was_old)
                    || (is_there && moved.is_in_text)
            }
        });
        let fence = match known.map(|line| line.fence) {
            Some(Fence::Old) => Fence::Old,
            Some(Fence::New) if marks_of(text, range).is_some() => Fence::New,
            _ if moved.has_old && marks_of(text, range).is_some() => Fence::Old,
            _ if !self.is_on_fence(text) => Fence::None,
            _ if is_typed => Fence::New,
            _ => Fence::Old,
        };
        self.line = Some(Line { range, fence });
    }

    /// The line after a move of the caret alone.
    pub(super) fn same_line(&self) -> Moved {
        Moved {
            line: self.line,
            ..Moved::default()
        }
    }

    /// The fence on the line with the caret, for an undo that comes back to it. That changes the line, so a fence there
    /// is no longer a new one.
    pub(super) fn fence_undone(&self) -> Fence {
        match self.line.map(|line| line.fence) {
            Some(Fence::Old) => Fence::Old,
            _ => Fence::None,
        }
    }

    /// The fence on the line with the caret, for an undo that leaves the line as it is.
    pub(super) fn fence(&self) -> Fence {
        self.line.map_or(Fence::None, |line| line.fence)
    }

    /// Takes `fence` for the one on the line with the caret.
    pub(super) fn set_fence(&mut self, text: &str, fence: Fence) {
        let range = line_of(text, self.active.caret);
        self.line = Some(Line { range, fence });
        self.see_line(text, self.same_line());
    }
}

/// The line that `at` is in, without its line break. After an edit `at` is in the new text, so on a boundary.
pub(super) fn line_of(text: &str, at: u32) -> ByteRange {
    let is_break = |byte: &u8| matches!(byte, b'\r' | b'\n');
    let (before, after) = text.as_bytes().split_at((at as usize).min(text.len()));
    let start = before
        .iter()
        .rposition(is_break)
        .map_or(0, |found| found + 1);
    let end = after.iter().position(is_break).unwrap_or(after.len());
    ByteRange::new(start as u32, (before.len() + end) as u32)
}

/// The first marks of a fence in `line`, however many there are.
fn marks_of(text: &str, line: ByteRange) -> Option<ByteRange> {
    let own = &text[line.start as usize..line.end as usize];
    let at = own.find(['`', '~'])?;
    let mark = own[at..].chars().next()?;
    let len = own[at..].len() - own[at..].trim_start_matches(mark).len();
    let start = line.start + at as u32;
    Some(ByteRange::new(start, start + len as u32))
}

#[cfg(test)]
mod random_tests;
#[cfg(test)]
mod tests;
