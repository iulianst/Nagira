//! The changes of one command to many blocks. They are made together in one new text, which is then read once.
//! A change that does harm there is left out, and a blank line is put where two blocks would run together.

use std::collections::BTreeSet;
use std::ops::Range;

use nagira_core::newline::{is_break, push_break_safe};
use nagira_core::{ByteRange, Replacement};

use super::super::between::shared_with;
use super::super::levels::{Relevel, starts};
use super::super::{Edited, Kept, Shifted, Spot, edited};
use super::check::check;
use crate::indent::Walk;
use crate::pieces::{Item, Level, PieceKind, line_end, starts_item};

/// How often the text is written again, with more blank lines or without the changes that did harm.
const ROUNDS: usize = 48;

/// After this many rounds, more changes than those that did harm are left out: also those below them, twice as many
/// each time, so that the rounds always end. One change can hide that the next one below it needs a blank line or does
/// harm, so that each needs a round of its own.
const EXACT_ROUNDS: usize = 16;

/// A replacement in the text of a block.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::edit) struct Part {
    pub range: Range<usize>,
    pub new: String,
    /// Set for text that comes after the end of a block: a caret there stays before it.
    pub is_after: bool,
}

impl Part {
    pub fn new(range: Range<usize>, new: impl Into<String>) -> Self {
        Self {
            range,
            new: new.into(),
            is_after: false,
        }
    }

    pub fn after(at: usize, new: String) -> Self {
        Self {
            range: at..at,
            new,
            is_after: true,
        }
    }
}

/// A change of one level around pieces.
#[derive(Clone, Debug)]
pub(in crate::edit) struct Change {
    pub lines: Relevel,
    /// What is there then, if anything.
    pub into: Option<Level>,
    /// Set where the lines stay as they are, and only the box of a task changes.
    pub is_same: bool,
}

/// What the block in the first piece of a step is after it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::edit) enum Becomes {
    /// What it was.
    Same,
    /// A paragraph or heading with the text it had.
    Words(PieceKind),
    /// Whatever its text is as Markdown.
    Markdown,
    /// Fenced code of all up to the piece at `end`, in as many levels.
    Source { end: usize, levels: usize },
}

/// A change that is made whole or not at all.
#[derive(Clone, Debug)]
pub(in crate::edit) struct Step {
    pub pieces: Range<usize>,
    pub level: Option<Change>,
    /// The changes in the text of its blocks, in order.
    pub parts: Vec<Part>,
    pub becomes: Becomes,
}

impl Step {
    /// Makes of `levels`, those around one of its pieces, what they are after the step.
    pub(super) fn change_levels(&self, levels: &mut Vec<Level>, piece: usize) {
        let Some(change) = &self.level else {
            return;
        };
        let gone = change.lines.at..change.lines.at + change.lines.drop;
        let starts = if gone.is_empty() {
            piece == self.pieces.start
        } else {
            starts_item(&levels[gone.clone()])
        };
        let into = change.into.map(|level| match level {
            Level::Quote => Level::Quote,
            Level::Item(item) => Level::Item(Item { starts, ..item }),
        });
        levels.splice(gone, into);
    }

    fn level_at(&self) -> usize {
        self.level
            .as_ref()
            .map_or(usize::MAX, |level| level.lines.at)
    }
}

/// The steps around a piece, for pieces in document order.
pub(super) struct Sweep<'a> {
    steps: &'a [Step],
    next: usize,
    /// The steps around the piece, outer ones first.
    pub open: Vec<usize>,
}

impl<'a> Sweep<'a> {
    pub fn new(steps: &'a [Step]) -> Self {
        Self {
            steps,
            next: 0,
            open: Vec::new(),
        }
    }

    pub fn go_to(&mut self, piece: usize) {
        while let Some(step) = self.steps.get(self.next)
            && step.pieces.start <= piece
        {
            self.open.push(self.next);
            self.next += 1;
        }
        self.open
            .retain(|&step| self.steps[step].pieces.end > piece);
    }
}

/// Steps that are made together.
pub(in crate::edit) struct Draft<'a> {
    pub(super) at: Spot<'a>,
    /// In order, and outer levels before inner ones.
    pub(super) steps: Vec<Step>,
    /// The pieces that get a blank line above them.
    blanks: BTreeSet<usize>,
    /// Set when no step can be left out.
    is_whole: bool,
}

impl<'a> Draft<'a> {
    pub fn new(at: Spot<'a>, mut steps: Vec<Step>) -> Self {
        steps.sort_by_key(|step| (step.pieces.start, step.level_at()));
        Self {
            at,
            steps,
            blanks: BTreeSet::new(),
            is_whole: false,
        }
    }

    /// Steps that are made all or not at all.
    pub fn whole(at: Spot<'a>, steps: Vec<Step>) -> Self {
        Self {
            is_whole: true,
            ..Self::new(at, steps)
        }
    }

    /// Makes the steps, without those that do harm. The text that is selected in `range` stays selected. `None` if
    /// nothing changes.
    pub fn make(mut self, range: ByteRange) -> Option<Shifted> {
        for round in 0..ROUNDS {
            if self.steps.is_empty() {
                return None;
            }
            let written = self.write()?;
            let found = check(&self, &written)?;
            if found.is_fine() {
                return Some(written.shifted(range));
            }
            let blanks = self.blanks.len();
            self.blanks.extend(found.joined);
            let late = round.saturating_sub(EXACT_ROUNDS);
            if self.blanks.len() > blanks && late == 0 {
                continue;
            }
            if self.is_whole {
                return None;
            }
            self.leave_out(&found.harmful, 1 << late);
        }
        None
    }

    /// Takes `reach` steps out from each of those at `harmful` on, and the blank lines beside them, which may be there
    /// only for them. A blank line with no other step beside it goes too.
    fn leave_out(&mut self, harmful: &BTreeSet<usize>, reach: usize) {
        let beside = |blanks: &BTreeSet<usize>, step: &Step| -> Vec<usize> {
            let pieces = step.pieces.start..=step.pieces.end;
            blanks.range(pieces).copied().collect()
        };
        let mut index = 0_usize;
        let blanks = &mut self.blanks;
        self.steps.retain(|step| {
            let near = (index + 1).saturating_sub(reach)..=index;
            let stays = harmful.range(near).next().is_none();
            index += 1;
            if !stays {
                for piece in beside(blanks, step) {
                    blanks.remove(&piece);
                }
            }
            stays
        });
        let steps = self.steps.iter();
        self.blanks = steps.flat_map(|step| beside(&self.blanks, step)).collect();
    }

    /// The text with the steps made. `None` if they change nothing.
    fn write(&self) -> Option<Written> {
        let mut parts: Vec<Part> = self.blanks.iter().map(|&piece| self.blank(piece)).collect();
        parts.extend(self.lines());
        parts.extend(
            self.steps
                .iter()
                .flat_map(|step| step.parts.iter().cloned()),
        );
        // At the same place, what is only put in comes first: a blank line, then the levels, then the text.
        parts.sort_by_key(|part| (part.range.start, !part.range.is_empty()));
        Written::of(self.at.text, &parts)
    }

    /// The blank line above a piece, in the levels that it shares with the one before it.
    fn blank(&self, piece: usize) -> Part {
        let at = self.at.at_piece(piece);
        let levels = &at.piece().levels;
        let own = (0..levels.len()).find(|&level| starts(at.piece(), level));
        let above = &self.at.split.pieces[piece - 1];
        let shared = shared_with(above, at.piece(), above.levels.len());
        let start = at.block_start();
        Part::new(
            start..start,
            at.line_above(own.unwrap_or(levels.len()).min(shared)),
        )
    }

    /// The changes at the starts of the lines.
    fn lines(&self) -> Vec<Part> {
        let mut parts = Vec::new();
        let mut sweep = Sweep::new(&self.steps);
        let is_level = |step: &&Step| step.level.is_some();
        let first = self.steps.first().map_or(0, |step| step.pieces.start);
        let ends = self.steps.iter().filter(is_level);
        let end = ends.map(|step| step.pieces.end).max().unwrap_or(first);
        for piece in first..end {
            sweep.go_to(piece);
            let at = self.at.at_piece(piece);
            let block_end = at.block_end();
            let (start, opening) = (at.block_start(), at.opening_line());
            // Blank lines above and below a new quote or item are not in it.
            let is_in = |step: &Step, change: &Change, line: usize| {
                let is_above = piece == step.pieces.start && line < start;
                let is_below = piece + 1 == step.pieces.end && line >= block_end;
                change.lines.drop > 0 || !is_above && !is_below
            };
            // The inner levels change first, since where they are is read from the outer ones.
            let mut levels = at.piece().levels.clone();
            let mut changes = Vec::new();
            for step in sweep.open.iter().rev().map(|&step| &self.steps[step]) {
                if let Some(change) = &step.level {
                    if !change.is_same {
                        changes.push((step, change, levels.clone()));
                    }
                    step.change_levels(&mut levels, piece);
                }
            }
            let mut line = at.piece().range.start as usize;
            while line < at.piece().range.end as usize {
                let next = line_end(at.text, line);
                let source = &at.text[line..next];
                let mut new = None;
                for (step, change, levels) in &changes {
                    if is_in(step, change, line) {
                        let old = new.as_deref().unwrap_or(source);
                        new = Some(at.relevel_line(
                            old,
                            levels,
                            &change.lines,
                            opening == Some(line),
                        ));
                    }
                }
                let outer = changes.last().map_or(0, |(_, change, _)| {
                    let outer = at.piece().levels[..change.lines.at].iter().copied();
                    let mut walk = Walk::new(source);
                    walk.levels(outer, line == start && at.piece().has_marker());
                    walk.bytes()
                });
                parts.extend(new.and_then(|new| difference(source, line, &new, outer)));
                line = next;
            }
        }
        parts
    }
}

/// The change from `old`, which starts at byte `start`, to `new`. It is as far to the left as it can be, so that it
/// stays in the markers of a line, but not before byte `outer` of it if something only goes.
fn difference(old: &str, start: usize, new: &str, outer: usize) -> Option<Part> {
    if old == new {
        return None;
    }
    let ends = old.chars().rev().zip(new.chars().rev());
    let after: usize = ends
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let line = old;
    let (old, new) = (&old[..old.len() - after], &new[..new.len() - after]);
    let starts = old.chars().zip(new.chars());
    let before: usize = starts
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let (mut from, mut to) = (before, old.len());
    // Of two markers that are the same, the one in the changed level goes.
    let line = line.as_bytes();
    while new.len() == before && from < outer && from < to && line.get(from) == line.get(to) {
        from += 1;
        to += 1;
    }
    Some(Part::new(start + from..start + to, &new[before..]))
}

/// A text with changes made, and where they are.
pub(super) struct Written {
    pub text: String,
    pub made: Replacement,
    /// The ranges that changed: before, after, and as [`Part::is_after`]. Also where a break was put in so that two
    /// that met stay two.
    places: Vec<(Range<usize>, Range<usize>, bool)>,
}

impl Written {
    fn of(text: &str, parts: &[Part]) -> Option<Self> {
        let start = parts.first()?.range.start;
        let mut out = String::new();
        let mut end = start;
        let mut places = Vec::with_capacity(parts.len());
        let mut last = start;
        for part in parts {
            // The markers of a line that goes are gone with it. On one line, a new marker can replace some of what
            // the next change is for.
            if part.range.start < end && text[last..end].contains(is_break) {
                continue;
            }
            let own = part.range.start.max(end)..part.range.end.max(end);
            let same = &text[end..own.start];
            let from = start + out.len();
            push_break_safe(&mut out, &text[..start], same);
            let more = start + out.len() - same.len();
            if more > from {
                places.push((end..end, from..more, true));
            }
            let from = start + out.len();
            push_break_safe(&mut out, &text[..start], &part.new);
            last = own.start;
            end = own.end;
            places.push((own, from..start + out.len(), part.is_after));
        }
        let new_end = start + out.len();
        let made = Replacement {
            range: ByteRange::new(start as u32, end as u32),
            text: out,
        }
        .apart(text);
        let more = start + made.text.len();
        if more > new_end {
            let is_after = places.last().is_some_and(|(_, _, is_after)| *is_after);
            places.push((end..end, new_end..more, is_after));
        }
        let text = made.apply(text)?;
        Some(Self { text, made, places })
    }

    /// Where byte `at` is now.
    pub fn place(&self, at: usize) -> usize {
        let is_before = |(old, _, is_after): &(Range<usize>, Range<usize>, bool)| {
            old.end < at || (old.end == at && !(*is_after && old.is_empty()))
        };
        let count = self.places.partition_point(is_before);
        if let Some((old, new, _)) = self.places.get(count)
            && old.start < at
        {
            return new.end;
        }
        let before = count.checked_sub(1).map(|index| &self.places[index]);
        before.map_or(at, |(old, new, _)| new.end + (at - old.end))
    }

    fn shifted(self, range: ByteRange) -> Shifted {
        let place = |at: u32| self.place(at as usize) as u32;
        let range = ByteRange::new(place(range.start), place(range.end));
        Shifted {
            edited: Edited {
                caret: range.end,
                ..edited(self.made.range, self.made.text, Kept::default())
            },
            range,
        }
    }
}
