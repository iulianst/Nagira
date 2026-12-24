//! Finds what a command did to blocks that it should not have.

use std::collections::BTreeSet;
use std::ops::Range;

use super::super::levels::starts;
use super::super::shown::read;
use super::super::{Spot, is_blank};
use super::draft::{Becomes, Draft, Step, Sweep, Written};
use super::{block_around, own_start};
use crate::indent::Walk;
use crate::pieces::{
    Definitions, Item, Level, Piece, PieceKind, Split, line_end, line_start, starts_item,
    trim_break,
};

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
        is_after_wrong: false,
        is_joined: false,
        has_other_definitions: changed.definitions_changed,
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
    while piece < changed.removed.end {
        let block = block_around(old, piece);
        sweep.go_to(block.start);
        let (is_right, end) = comparison.is_right(&block, &sweep.open);
        let is_wrong = !is_right;
        // A block in one with a wrong one above it is most often wrong because of that.
        if is_wrong && !(comparison.is_after_wrong && comparison.is_joined) {
            let step = comparison.culprit(&block, &sweep.open);
            comparison.found.harmful.insert(step);
        }
        comparison.is_after_wrong = is_wrong;
        piece = end;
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
    /// Whether the block before was wrong. More or fewer pieces can be there then.
    is_after_wrong: bool,
    /// Whether the last block that was compared is in one with a block above it.
    is_joined: bool,
    /// Whether the links of the document go elsewhere.
    has_other_definitions: bool,
    found: Found,
}

impl<'a> Comparison<'a> {
    /// Whether the block is in the new text as it should be. Also gives the piece after it, or after all that is
    /// in one block with it now.
    fn is_right(&mut self, block: &Range<usize>, around: &[usize]) -> (bool, usize) {
        let draft = self.draft;
        let own: Vec<&Step> = around.iter().map(|&step| &draft.steps[step]).collect();
        self.is_joined = false;
        match becomes(block.start, &own) {
            Becomes::Same => (self.is_same_block(block, &own, None), block.end),
            Becomes::Words(kind) => (self.is_same_block(block, &own, Some(kind)), block.end),
            Becomes::Markdown => (self.is_markdown(block, &own), block.end),
            Becomes::Source { end, levels } => {
                let is_right = self.is_source(block.start..end, &own, levels);
                (is_right, end)
            }
        }
    }

    /// Whether the text of the block, which is read as Markdown now, is apart from the blocks around it.
    fn is_markdown(&mut self, block: &Range<usize>, own: &[&Step]) -> bool {
        let at = self.draft.at;
        let (was, last) = (at.at_piece(block.start), at.at_piece(block.end - 1));
        let end = self.written.place(last.piece().range.end as usize);
        let pieces = &self.split.pieces;
        let end = pieces.partition_point(|piece| (piece.range.start as usize) < end);
        let first = self.written.place(own_start(was));
        let text = &self.written.text;
        let after = self.written.place(last.block_end()).max(first);
        let blank = text[first..after].find(|char: char| !char.is_whitespace());
        if let Some(blank) = blank
            && let (_, Some(is)) = self.piece_at(first + blank)
            && is.block_start() < line_start(text, self.written.place(was.block_start()))
        {
            self.note_joined(was, own);
            self.is_joined = true;
            return false;
        }
        let new = &pieces[self.next.min(end)..end];
        self.next = self.next.max(end);
        let has_source = new.iter().any(|piece| piece.kind == PieceKind::Source);
        !(has_source && self.has_other_definitions)
    }

    /// Whether the pieces are in one code block, in the first `levels` levels that are around them now.
    fn is_source(&mut self, pieces: Range<usize>, around: &[&Step], levels: usize) -> bool {
        let at = self.draft.at;
        let (was, last) = (at.at_piece(pieces.start), at.at_piece(pieces.end - 1));
        let end = self.written.place(trim_break(at.text, last.block_end()));
        let (found, is) = self.piece_at(self.written.place(own_start(was)));
        let mut around = levels_after(was.piece(), pieces.start, around);
        self.pass_marker(was, &found, &mut around);
        let is_next = found.start == self.next || self.is_after_wrong;
        self.next = self.next.max(found.end);
        if let Some(is) = is
            && self.gone.take().is_some()
        {
            start_as(&mut around, &is.piece().levels);
        }
        is.is_some_and(|is| {
            let is_closed = matches!(is.piece().kind, PieceKind::Code(Some(fence)) if fence.closed);
            let content = self.split.pieces[found.end - 1].content;
            is_closed
                && is_next
                && is_like(&around[..levels.min(around.len())], &is.piece().levels)
                && content.end as usize >= end
        })
    }

    /// Whether the block is in the new text with the same text, as `kind` or what it was.
    fn is_same_block(
        &mut self,
        block: &Range<usize>,
        own: &[&Step],
        kind: Option<PieceKind>,
    ) -> bool {
        let was = self.draft.at.at_piece(block.start);
        let text = &self.written.text;
        let line = line_start(text, self.written.place(was.block_start()));
        let can_go = was.piece().content.is_empty()
            && match kind {
                None => was.piece().kind == PieceKind::Empty,
                Some(kind) => kind == PieceKind::Paragraph,
            };
        let mut anchor = self.written.place(match kind {
            None => own_start(was),
            Some(_) => was.piece().content.start as usize,
        });
        if can_go {
            // After a box without a space, it is on the next line, which is in the next block.
            anchor = anchor.min(trim_break(text, line_end(text, line)));
        }
        let (found, is) = self.piece_at(anchor);
        let is_there = |is: &Spot<'_>| {
            let is_empty = is.piece().kind == PieceKind::Empty;
            is_empty && found.start == self.next && is.block_start() <= line_start(text, anchor)
        };
        let Some(is) = is.filter(|is| !can_go || is_there(is)) else {
            self.gone = Some(line);
            return can_go && !self.is_marker_text(line, was, own);
        };
        let gone = self.gone.take();
        let mut levels = levels_after(was.piece(), block.start, own);
        // The marker of an item can be on a line above its text, but not that of an item it should not be in.
        let is_in_other = starts(is.piece(), levels.len())
            && is
                .marker(levels.len())
                .is_some_and(|marker| marker.line < line);
        if is_in_other || is.block_start() < gone.unwrap_or(line) {
            // The words are not compared: many blocks can be in this one, and each would read all of it.
            self.note_joined(was, own);
            self.is_joined = true;
            self.next = self.next.max(found.end);
            return false;
        }
        let is_own = is.block_start() <= line_start(text, anchor);
        self.pass_marker(was, &found, &mut levels);
        let is_next = found.start == self.next || self.is_after_wrong;
        self.next = self.next.max(found.end);
        if gone.is_some() {
            start_as(&mut levels, &is.piece().levels);
        }
        let is_same = match kind {
            None => {
                is_kind(was.piece().kind, is.piece().kind)
                    && is_like(&levels, &is.piece().levels)
                    && self.is_same_text(block, &found)
            }
            Some(kind) => {
                is_in_levels(is, &levels) && has_kind(is, kind) && self.has_words(was, is, anchor)
            }
        };
        is_own && is_next && is_same
    }

    /// Whether the marker on `line`, of a block without text, is not one now, so that it shows.
    fn is_marker_text(&mut self, line: usize, was: Spot<'_>, own: &[&Step]) -> bool {
        let text = &self.written.text;
        let end = line_end(text, line);
        let source = &text[line..end];
        let (_, Some(is)) = self.piece_at(line) else {
            return false;
        };
        if is.block_start() >= line {
            return is.piece().kind != PieceKind::Empty
                && (is.piece().content.start as usize) < end;
        }
        self.is_joined = true;
        // A marker right under text is a part of that when nothing is after it.
        if !is_blank(source) {
            self.note_joined(was, own);
        }
        let mut walk = Walk::new(source);
        walk.levels(is.piece().levels.iter().copied(), false);
        matches!(is.piece().kind, PieceKind::Code(_) | PieceKind::Html)
            && !walk.rest(source).trim().is_empty()
    }

    /// Goes past the marker of the item that started in the piece `was`, if that is in a piece of its own now: the text
    /// on the line below it is in a quote or code then. `levels` are those of the text.
    fn pass_marker(&mut self, was: Spot<'_>, found: &Range<usize>, levels: &mut [Level]) {
        let marker = self.split.pieces.get(self.next);
        let Some(marker) = marker.filter(|marker| marker.kind == PieceKind::Empty) else {
            return;
        };
        if found.start != self.next + 1 || line_start(was.text, own_start(was)) == was.block_start()
        {
            return;
        }
        self.next += 1;
        for level in levels.iter_mut().take(marker.levels.len()) {
            if let Level::Item(item) = level {
                item.starts = false;
            }
        }
    }

    /// Notes that the block needs a blank line above it, if there is none.
    fn note_joined(&mut self, was: Spot<'_>, own: &[&Step]) {
        // An item below another one of its list is apart once that one is.
        let level = (0..was.piece().levels.len()).find(|&level| starts(was.piece(), level));
        let is_below_item = level.is_some_and(|level| {
            let before = was.item_before(level);
            let levels = levels_after(was.piece(), was.piece, own);
            before.is_some_and(|before| self.found.joined.contains(&before))
                && levels.get(..=level).is_some_and(starts_item)
        });
        if was.piece > 0 && !was.is_apart() && !is_below_item {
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
            let mut whole = pieces[0].clone();
            whole.content.end = pieces[pieces.len() - 1].content.end;
            let mut lines: Vec<String> = lines(text, &whole).collect();
            while lines.pop_if(|line| line.is_empty()).is_some() {}
            lines
        };
        all(before, was) == all(after, is)
    }

    /// Whether the piece `is`, on whose line the text of the piece `was` starts at byte `anchor`, has the words of
    /// that. What looked like the marker of an item can have become one.
    fn has_words(&self, was: Spot<'_>, is: Spot<'_>, anchor: usize) -> bool {
        let content = is.piece().content.start as usize;
        let marker = is.text.get(anchor..content).unwrap_or_default();
        if marker.is_empty() && was.piece().unprefixed(was.text) == is.piece().unprefixed(is.text) {
            return true;
        }
        let definitions = &self.draft.at.split.definitions;
        let before = letters(was.text, was.piece(), definitions);
        let after = letters(is.text, is.piece(), definitions);
        let marker = marker.chars();
        let marker = marker.filter(|char| !char.is_whitespace() && *char != '>');
        before.strip_prefix(&marker.collect::<String>()) == Some(&after)
    }

    /// Whether the block, which was compared last, has text now that was below it.
    fn has_more_below(&self, block: &Range<usize>) -> bool {
        let last = self.draft.at.at_piece(block.end - 1);
        let was_end = self.written.place(last.block_end());
        let is = self
            .next
            .checked_sub(1)
            .map(|last| &self.split.pieces[last]);
        let more = is.and_then(|is| self.written.text.get(was_end..is.content.end as usize));
        more.is_some_and(|more| !more.trim().is_empty())
    }

    /// The step that made the block wrong: its own, or the nearest one. That is the one below if text from there is in the
    /// block now.
    fn culprit(&self, block: &Range<usize>, around: &[usize]) -> usize {
        let steps = &self.draft.steps;
        let own = around.iter().copied();
        own.max_by_key(|&step| steps[step].pieces.start)
            .unwrap_or_else(|| {
                let after = steps.partition_point(|step| step.pieces.start <= block.start);
                let is_below = after < steps.len() && !self.is_joined && self.has_more_below(block);
                if is_below {
                    after
                } else {
                    after.saturating_sub(1)
                }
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
        step.change_levels(&mut levels, piece);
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

/// Whether two kinds are the same but for the indent of a fence, which can be a part of a new marker.
fn is_kind(a: PieceKind, b: PieceKind) -> bool {
    match (a, b) {
        (PieceKind::Code(Some(a)), PieceKind::Code(Some(b))) => a.closed == b.closed,
        _ => a == b,
    }
}

/// The lines of code, HTML or source, without their prefix and their breaks. What is left of a tab is spaces.
fn lines(text: &str, piece: &Piece) -> impl Iterator<Item = String> {
    let content = piece.content.end as usize;
    let mut at = piece.content.start as usize;
    std::iter::from_fn(move || {
        if at >= content {
            return None;
        }
        let start = line_start(text, at);
        let end = line_end(text, at).min(content);
        let line = &text[start..trim_break(text, end).max(at)];
        let mut walk = Walk::new(line);
        walk.levels(piece.levels.iter().copied(), start < at);
        walk.indent(piece.code_indent());
        at = end;
        let own = walk.rest_in_spaces(line, walk.column());
        Some(if own.trim().is_empty() {
            String::new()
        } else {
            own
        })
    })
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
