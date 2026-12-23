//! What is left of the first block.

use std::ops::Range;

use nagira_core::ByteRange;

use super::super::join::{joined, lines_of, text_start};
use super::super::levels::starts;
use super::super::paragraph::Paragraph;
use super::super::{Edited, Gap, Kept, Spot};
use super::{has_words, is_bare, is_gone};
use crate::pieces::{PieceKind, split as split_text, trim_break};

/// The text of the first block up to the selection.
pub(super) struct Own {
    /// Its lines up to there.
    pub(super) text: String,
    /// Where its text starts in them.
    pub(super) content: usize,
    /// Where the selection was. Open code has its last line break after it.
    pub(super) caret: usize,
    pub(super) kept: Kept,
    pub(super) is_empty: bool,
}

impl Own {
    pub(super) fn of(at: Spot<'_>, start: usize) -> Self {
        let piece = at.piece();
        let from = piece.range.start as usize;
        let content = piece.content;
        // Only the text makes code by indent, or HTML, what it is.
        let is_plain = matches!(
            piece.kind,
            PieceKind::Code(None) | PieceKind::Html | PieceKind::Source
        );
        let all = ByteRange::new(start as u32, piece.range.end);
        if is_bare(piece) || is_plain && is_gone(at, all) {
            let has_item = (0..piece.levels.len()).any(|level| starts(piece, level));
            let blank = if at.is_below_text() && !has_item {
                at.line_above(piece.levels.len())
            } else {
                String::new()
            };
            let text = blank + &at.text[from..text_start(at)];
            return Self {
                content: text.len(),
                caret: text.len(),
                text,
                kept: Kept::default(),
                is_empty: true,
            };
        }
        let end = if has_words(piece) {
            content.end as usize
        } else {
            trim_break(at.text, content.end as usize).max(content.start as usize)
        };
        let start = start.clamp(content.start as usize, end);
        let range = ByteRange::new(start as u32, end as u32);
        let lines = &at.text[from..content.end as usize];
        let (text, kept) = if !has_words(piece) {
            let start = at.after_prefix(start).min(end);
            (
                at.text[from..start].to_owned() + &at.text[end..content.end as usize],
                Kept::default(),
            )
        } else if range.is_empty() {
            (lines.to_owned(), Kept::default())
        } else if is_gone(at, range) {
            let edited = Paragraph::new(at).delete(range, &Kept::default());
            (
                at.text[from..content.start as usize].to_owned(),
                edited.kept,
            )
        } else {
            let edited = Paragraph::new(at).delete(range, &Kept::default());
            let end = content.end as usize;
            (applied(at, &edited, from..end), edited.kept)
        };
        let content = content.start as usize - from;
        let caret = if has_words(piece) {
            text.len()
        } else {
            at.after_prefix(start).min(end) - from
        };
        Self {
            is_empty: text.len() <= content,
            caret,
            text,
            content,
            kept,
        }
    }

    /// The lines with what `last` has after byte `end` at their end, and where the two meet.
    pub(super) fn join(&self, first: Spot<'_>, last: Spot<'_>, end: usize) -> (String, usize) {
        let piece = last.piece();
        let from = piece.range.start as usize;
        let content = piece.content;
        let end = (end as u32).clamp(content.start, content.end);
        let mut rest = last.text[from..content.end as usize].to_owned();
        let mut after = String::new();
        if end > content.start {
            let range = ByteRange::new(content.start, end);
            let edited = Paragraph::new(last).delete(range, &Kept::default());
            rest = applied(last, &edited, from..content.end as usize);
            after = edited.kept.after;
            if after.contains(['\r', '\n']) {
                " ".clone_into(&mut after);
            }
        }
        // Both as a document of their own, where the pieces are known without reading it.
        let text = [&self.text, first.ending.as_str(), &rest].concat();
        let start = text.len() - rest.len();
        let mut above = first.piece().clone();
        above.range = ByteRange::new(0, start as u32);
        above.content = ByteRange::new(self.content as u32, self.text.len() as u32);
        let mut below = piece.clone();
        below.range = ByteRange::new(start as u32, text.len() as u32);
        let content = start + content.start as usize - from;
        below.content = ByteRange::new(content as u32, text.len() as u32);
        let mut split = split_text("");
        split.definitions = first.split.definitions.clone();
        split.pieces = vec![above, below];
        let spot = |piece| Spot {
            text: &text,
            ending: first.ending,
            split: &split,
            piece,
        };
        let gap = Gap {
            at: 0,
            before: self.kept.before.clone(),
            after,
        };
        let has_gap = !gap.before.is_empty() || !gap.after.is_empty();
        joined(
            spot(0),
            &lines_of(spot(0), spot(1)),
            has_gap.then_some(&gap),
        )
    }
}

/// The text of the piece in `range`, which the edit is in, after the edit. The edit can also take in the
/// line break after it.
pub(super) fn applied(at: Spot<'_>, edited: &Edited, range: Range<usize>) -> String {
    let made = &edited.made;
    let end = at.piece().range.end as usize;
    let below = end - range.end;
    let mut text = [
        &at.text[range.start..made.range.start as usize],
        &made.text,
        &at.text[made.range.end as usize..end],
    ]
    .concat();
    text.truncate(text.len() - below);
    text
}
