//! Finds what a command did to blocks that it should not have.

use std::collections::BTreeSet;
use std::ops::Range;

use nagira_core::newline::is_break;

use super::super::join::text_start;
use super::super::lists::lines;
use super::super::shown::read;
use super::super::{Spot, is_blank};
use super::block_around;
use super::draft::{Becomes, Draft, Step, Sweep, Written};
use crate::pieces::{Definitions, Item, Level, Piece, PieceKind, Split, line_end, line_start};

/// What is wrong in a text with steps made.
#[derive(Debug, Default)]
pub(super) struct Found {
    /// The pieces that run together with what is above them.
    pub joined: BTreeSet<usize>,
    /// The steps that do harm.
    pub harmful: BTreeSet<usize>,
}

impl Found {
    pub fn is_fine(&self) -> bool {
        self.joined.is_empty() && self.harmful.is_empty()
    }
}

/// Compares the blocks before and after the steps.
pub(super) fn check(draft: &Draft<'_>, written: &Written) -> Option<Found> {
    let old = draft.at.split;
    let mut split = old.clone();
    let changed = split.update(&written.text, &written.made);
    let mut comparison = Comparison {
        draft,
        written,
        split: &split,
        next: 0,
        gone: None,
        found: Found::default(),
    };
    let start = block_around(
        old,
        changed.removed.start.min(old.pieces.len().checked_sub(1)?),
    )
    .start;
    comparison.next = start;
    let mut sweep = Sweep::new(&draft.steps);
    let mut piece = start;
    // More blocks after one that is wrong are most often wrong because of it.
    let mut is_after_wrong = false;
    while piece < changed.removed.end {
        let block = block_around(old, piece);
        sweep.go_to(block.start);
        let is_wrong = !comparison.is_right(&block, &sweep.open);
        if is_wrong && !is_after_wrong {
            let step = comparison.culprit(&block, &sweep.open);
            comparison.found.harmful.insert(step);
        }
        is_after_wrong = is_wrong;
        piece = block.end;
    }
    let is_all = comparison.next + old.pieces.len() == piece + split.pieces.len();
    let mut found = comparison.found;
    let last = draft.steps.len() - 1;
    if !is_all && found.is_fine() {
        found.harmful.insert(last);
    }
    if changed.definitions_changed && found.is_fine() {
        // It cannot be told which one it was.
        found.harmful.extend(0..=last);
    }
    Some(found)
}

struct Comparison<'a> {
    draft: &'a Draft<'a>,
    written: &'a Written,
    split: &'a Split,
    /// The first piece of the new text that is not found to be one of the old ones yet.
    next: usize,
    /// Where the line of the block before was, if nothing is left of that block. An item that it started can start
    /// with the next one.
    gone: Option<usize>,
    found: Found,
}

impl<'a> Comparison<'a> {
    /// Whether the block is in the new text as it should be.
    fn is_right(&mut self, block: &Range<usize>, around: &[usize]) -> bool {
        let draft = self.draft;
        let own: Vec<&Step> = around.iter().map(|&step| &draft.steps[step]).collect();
        let was = self.draft.at.at_piece(block.start);
        let becomes = becomes(block.start, &own);
        let text = &self.written.text;
        let anchor = self.written.place(match becomes {
            Becomes::Same => text_start(was),
            Becomes::Words(_) => was.piece().content.start as usize,
        });
        let line = line_start(text, self.written.place(was.block_start()));
        let (found, is) = self.piece_at(anchor);
        let can_go = was.piece().content.is_empty()
            && match becomes {
                Becomes::Same => was.piece().kind == PieceKind::Empty,
                Becomes::Words(kind) => kind == PieceKind::Paragraph,
            };
        let is_there = |is: &Spot<'_>| {
            let is_empty = is.piece().kind == PieceKind::Empty;
            is_empty && found.start == self.next && is.block_start() <= line_start(text, anchor)
        };
        let Some(is) = is.filter(|is| !can_go || is_there(is)) else {
            self.gone = Some(line);
            // A marker right under text is a part of that when nothing is after it.
            if !is_blank(&text[line..line_end(text, line)]) {
                self.note_joined(was);
            }
            return can_go;
        };
        let gone = self.gone.take();
        // The marker of an item can be on a line above its text.
        let is_joined = is.block_start() < gone.unwrap_or(line);
        if is_joined {
            self.note_joined(was);
        }
        let is_own = !is_joined && is.block_start() <= line_start(text, anchor);
        let is_next = found.start == self.next;
        self.next = self.next.max(found.end);
        let mut levels = levels_after(was.piece(), block.start, &own);
        if gone.is_some() {
            start_as(&mut levels, &is.piece().levels);
        }
        let is_same = match becomes {
            Becomes::Same => {
                was.piece().kind == is.piece().kind
                    && is_like(&levels, &is.piece().levels)
                    && self.is_same_text(block, &found)
            }
            Becomes::Words(kind) => {
                is_in_levels(is, &levels) && has_kind(is, kind) && self.has_words(was, is, anchor)
            }
        };
        is_own && is_next && is_same
    }

    /// Notes that the block needs a blank line above it, if there is none.
    fn note_joined(&mut self, was: Spot<'_>) {
        if was.piece > 0 && !was.is_apart() {
            self.found.joined.insert(was.piece);
        }
    }

    /// The block of the new text that byte `at` is in, if there is one.
    fn piece_at(&self, at: usize) -> (Range<usize>, Option<Spot<'a>>) {
        let pieces = &self.split.pieces;
        let found = pieces.partition_point(|piece| (piece.range.start as usize) <= at);
        if pieces.is_empty() {
            return (0..0, None);
        }
        let found = block_around(self.split, found.saturating_sub(1));
        let spot = Spot {
            text: &self.written.text,
            split: self.split,
            piece: found.start,
            ..self.draft.at
        };
        (found, Some(spot))
    }

    /// Whether two blocks have the same text.
    fn is_same_text(&self, block: &Range<usize>, found: &Range<usize>) -> bool {
        let (before, after) = (self.draft.at.text, self.written.text.as_str());
        let was = &self.draft.at.split.pieces[block.clone()];
        let is = &self.split.pieces[found.clone()];
        let content = |text, piece: &Piece| {
            let content = piece.content;
            &str::as_bytes(text)[content.start as usize..content.end as usize]
        };
        // In a narrower item, more of a line can be its own.
        let is_same = |(was, is): (&Piece, &Piece)| {
            was.levels == is.levels && content(before, was) == content(after, is)
        };
        if was.len() == is.len() && was.iter().zip(is).all(is_same) {
            return true;
        }
        if matches!(was[0].kind, PieceKind::Paragraph | PieceKind::Heading(_)) {
            return was[0].unprefixed(before) == is[0].unprefixed(after);
        }
        // Long code can be cut at other lines. The blank lines at the end of open code can be in it or not.
        let all = |text, pieces: &[Piece]| {
            let lines = pieces.iter().flat_map(|piece| lines(text, piece));
            let mut lines: Vec<String> = lines
                .map(|line| line.trim_end_matches(is_break).to_owned())
                .collect();
            while lines.pop_if(|line| line.is_empty()).is_some() {}
            lines
        };
        all(before, was) == all(after, is)
    }

    /// Whether the piece `is`, on whose line the text of the piece `was` starts at byte `anchor`, has the words of that.
    /// What looked like the marker of an item can have become one.
    fn has_words(&self, was: Spot<'_>, is: Spot<'_>, anchor: usize) -> bool {
        let content = is.piece().content.start as usize;
        let marker = is.text.get(anchor..content).unwrap_or_default();
        if marker.is_empty() && was.piece().unprefixed(was.text) == is.piece().unprefixed(is.text) {
            return true;
        }
        let definitions = &self.draft.at.split.definitions;
        let before = letters(was.text, was.piece(), definitions);
        let after = letters(is.text, is.piece(), definitions);
        let marker = marker.chars().filter(|char| !char.is_whitespace());
        before.strip_prefix(&marker.collect::<String>()) == Some(&after)
    }

    /// The step that made the block wrong: its own, or the nearest one.
    fn culprit(&self, block: &Range<usize>, around: &[usize]) -> usize {
        let steps = &self.draft.steps;
        let own = around.iter().copied();
        own.max_by_key(|&step| steps[step].pieces.start)
            .unwrap_or_else(|| {
                let after = steps.partition_point(|step| step.pieces.start <= block.start);
                after.saturating_sub(1)
            })
    }
}

/// What the block that starts in `piece` is after the steps around it.
fn becomes(piece: usize, around: &[&Step]) -> Becomes {
    let own = around.iter().filter(|step| step.pieces.start == piece);
    let mut own = own.map(|step| step.becomes);
    own.rfind(|becomes| *becomes != Becomes::Same)
        .unwrap_or(Becomes::Same)
}

/// The levels of the piece after the steps around it, outer ones first.
fn levels_after(was: &Piece, piece: usize, around: &[&Step]) -> Vec<Level> {
    let mut levels = was.levels.clone();
    for step in around.iter().rev() {
        let Some(change) = &step.level else {
            continue;
        };
        let gone = change.lines.at..change.lines.at + change.lines.drop;
        let is_start = |level: &Level| matches!(level, Level::Item(item) if item.starts);
        let starts = if gone.is_empty() {
            piece == step.pieces.start
        } else {
            levels[gone.clone()].iter().any(is_start)
        };
        let into = change.into.map(|level| match level {
            Level::Quote => Level::Quote,
            Level::Item(item) => Level::Item(Item { starts, ..item }),
        });
        levels.splice(gone, into);
    }
    levels
}

/// Whether two levels are the same but for their number and width.
fn is_alike((a, b): (&Level, &Level)) -> bool {
    match (a, b) {
        (Level::Quote, Level::Quote) => true,
        (Level::Item(a), Level::Item(b)) => {
            a.number.is_some() == b.number.is_some() && a.task == b.task && a.starts == b.starts
        }
        _ => false,
    }
}

fn is_like(a: &[Level], b: &[Level]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(is_alike)
}

/// Whether the piece is in `levels`, and in no others but items that start with it.
fn is_in_levels(is: Spot<'_>, levels: &[Level]) -> bool {
    let own = &is.piece().levels;
    let Some((outer, inner)) = own.split_at_checked(levels.len()) else {
        return false;
    };
    // Its text can have become the box of a task too.
    let without_box = |level: &Level| match *level {
        Level::Item(item) if item.starts => Level::Item(Item { task: None, ..item }),
        level => level,
    };
    let mut outer = levels.iter().zip(outer);
    let is_item = |level: &Level| matches!(level, Level::Item(item) if item.starts);
    outer.all(|(a, b)| is_alike((a, b)) || is_alike((a, &without_box(b))))
        && inner.iter().all(is_item)
}

fn has_kind(is: Spot<'_>, kind: PieceKind) -> bool {
    let is = is.piece().kind;
    is == kind || kind == PieceKind::Paragraph && is == PieceKind::Empty
}

/// Sets which of `levels` start as in `others`.
fn start_as(levels: &mut [Level], others: &[Level]) {
    for (level, other) in levels.iter_mut().zip(others) {
        if let (Level::Item(item), Level::Item(other)) = (level, other) {
            item.starts |= other.starts;
        }
    }
}

/// What the piece shows, without its spaces.
fn letters(text: &str, piece: &Piece, definitions: &Definitions) -> String {
    let shown = read(text, piece, definitions).shown;
    let letters = shown.iter().flat_map(|shown| shown.text.chars());
    letters.filter(|char| !char.is_whitespace()).collect()
}
