//! The fences of a `math` block while its code is edited: they are never seen, so no line of the code may end the block.

use nagira_core::{ByteRange, Replacement};

use super::{Edited, Spot};
use crate::indent::Walk;
use crate::pieces::{closing_marks, line_end, line_start};

/// `edited`, with longer fences if a line of the code would close the block now. They get one mark more than that
/// line, and a closing fence that is long enough stays.
pub(super) fn with_longer_fences(at: Spot<'_>, edited: Edited) -> Edited {
    let (text, piece) = (at.text, at.piece());
    let Some(info) = piece.language(text).filter(|_| piece.is_math(text)) else {
        return edited;
    };
    let opening = info.start as usize;
    let before = &text[..opening];
    let fence = &before[before.trim_end_matches(['`', '~']).len()..];
    let closing = line_start(text, at.block_end());
    let (made, caret) = edited.made.clone().apart_at(text, edited.caret);
    let (start, end) = (made.range.start as usize, made.range.end as usize);
    if start < piece.content.start as usize || closing < end {
        return edited;
    }
    let marks_of = |line: &str| -> usize {
        let mut walk = Walk::new(line);
        walk.levels(piece.levels.iter().copied(), false);
        let marks = closing_marks(line, walk).filter(|marks| marks.starts_with(fence));
        marks.map_or(0, str::len)
    };
    // All other lines are as before.
    let rest = &text[end..line_end(text, end).min(closing)];
    let lines = [&text[line_start(text, start)..start], &made.text, rest].concat();
    let longest = lines.split(['\r', '\n']).map(marks_of).max().unwrap_or(0);
    if longest == 0 {
        return edited;
    }
    let more = |count: usize| fence[..1].repeat((longest + 1).saturating_sub(count));
    let mut new = [&more(fence.len()), &text[opening..start], &made.text].concat();
    let caret = caret + new.len() as u32 - (start - opening + made.text.len()) as u32;
    let mut to = end;
    let last = &text[closing..line_end(text, closing)];
    let added = more(marks_of(last));
    if !added.is_empty() {
        to = closing + last.find(fence).unwrap_or(0);
        new.push_str(&text[end..to]);
        new.push_str(&added);
    }
    Edited {
        made: Replacement {
            range: ByteRange::new(opening as u32, to as u32),
            text: new,
        },
        caret,
        kept: edited.kept,
    }
}
