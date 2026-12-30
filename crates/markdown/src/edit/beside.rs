//! Keeps formulas what they are when an edit puts text beside them. The rules for text work on a text in which each formula
//! has signs that hold whatever stands beside it. What they make of it gets the old signs back, and other ones only where
//! the parser reads no formula with those.

mod blocks;
mod formula;
mod held;
mod labels;
mod search;
mod ticks;

use std::ops::Range;

use nagira_core::newline::LineEnding;
use nagira_core::{ByteRange, Replacement};

use super::paragraph::Paragraph;
use super::signs::above;
use super::{Edited, Kept, Shifted, Spot, changed};
use crate::inline::inlines;
use crate::pieces::{Definitions, Piece, PieceKind, Split, line_start, split};

pub(super) use blocks::longer;
use blocks::{Found, back, can_be_blocks, inlines_of, usize_range};
pub(super) use held::DOLLARS;
use held::{Held, Moves, Settled};
use labels::Touched;
use search::Signed;

/// What an edit is about to do.
pub(super) struct Plan<'a> {
    /// The pieces that it can bring text together from.
    pub pieces: Range<usize>,
    /// What of the text goes.
    pub gone: ByteRange,
    /// The text that becomes a link, or that of the link that changes. What else has a label is no concern of the rule.
    pub linked: Option<ByteRange>,
    /// What it puts in.
    pub typed: &'a [&'a str],
    /// What the edit before it left.
    pub kept: &'a Kept,
    pub made: Made,
}

/// When an edit is made.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Made {
    /// Always, also if no signs keep the formulas.
    Always,
    /// If signs keep the formulas.
    IfKept,
    /// If they do, and the range that the rule gives is one more formula.
    IfOneMore,
}

/// The text that a rule works on.
pub(super) struct Ground<'a> {
    pub text: &'a str,
    pub split: &'a Split,
    pub kept: Kept,
    held: Option<&'a Held>,
    moves: Moves,
}

impl<'a> Ground<'a> {
    /// The place `at` of the document in this text.
    pub fn spot(&'a self, at: Spot<'_>) -> Spot<'a> {
        Spot {
            text: self.text,
            ending: at.ending,
            split: self.split,
            piece: at.piece,
        }
    }

    /// Where `range` of the document is in this text.
    pub fn range(&self, range: ByteRange) -> ByteRange {
        self.moves.range(range)
    }

    /// `typed` as a rule has to put it in this text.
    pub fn typed(&self, typed: &str) -> String {
        self.held
            .map_or_else(|| typed.to_owned(), |held| held.typed(typed))
    }
}

/// Makes the edit of `rule` as `plan` says. Each formula that was there is still one then, with other signs if it needs
/// some.
pub(super) fn keep_formulas(
    text: &str,
    split: &Split,
    plan: &Plan<'_>,
    rule: &dyn Fn(&Ground<'_>) -> Option<Shifted>,
) -> Option<Shifted> {
    let as_it_is = || {
        rule(&Ground {
            text,
            split,
            kept: plan.kept.clone(),
            held: None,
            moves: Moves::default(),
        })
    };
    let pieces = &split.pieces[plan.pieces.clone()];
    let has_sign =
        |piece: &Piece| has_formulas(piece.kind) && text[usize_range(piece.range)].contains('$');
    let is_typed = plan.typed.iter().any(|typed| typed.contains('$'));
    let (Some(first), Some(last)) = (pieces.first(), pieces.last()) else {
        return as_it_is();
    };
    if !is_typed && !pieces.iter().any(has_sign) {
        return as_it_is();
    }
    let lines = Lines {
        text,
        split,
        pieces,
        range: first.range.start as usize..last.range.end as usize,
    };
    let held = lines.hold(plan);
    let with_more = |made: &Shifted| {
        let pieces = lines.reached(&held, &made.edited.made, plan.pieces.clone());
        let plan = Plan { pieces, ..*plan };
        (plan.pieces.len() > lines.pieces.len()).then(|| keep_formulas(text, split, &plan, rule))
    };
    let shifted = if held.is_same() {
        let made = as_it_is()?;
        if let Some(shifted) = with_more(&made) {
            return shifted;
        }
        lines.settle(&held, (text, split), made, plan)
    } else {
        let Range { start, end } = lines.range;
        let moves = held.moves.clone().behind(start);
        let ground = Ground {
            text: &[&text[..start], &held.text, &text[end..]].concat(),
            split: &moved(split, &moves, &held.labels),
            kept: plan.kept.moved(|at| moves.at(at as usize) as u32),
            held: Some(&held),
            moves,
        };
        let made = rule(&ground)?;
        if let Some(shifted) = with_more(&made) {
            return shifted;
        }
        lines.settle(&held, (ground.text, ground.split), made, plan)
    };
    shifted.or_else(|| as_it_is().filter(|_| plan.made == Made::Always))
}

/// `made`, an edit of `text`, without the line break that it puts back at its end. What follows a fence is an edit on one
/// line then.
fn without_same_break(mut made: Replacement, text: &str) -> Replacement {
    let (start, end) = (made.range.start as usize, made.range.end as usize);
    let shorter = made.text.strip_suffix('\n');
    let shorter = shorter.zip(text[..end].strip_suffix('\n'));
    if let Some((new, old)) = shorter
        && start < end
        // Both bytes of a CRLF stay together.
        && !old.ends_with('\r')
        && !(if new.is_empty() { &text[..start] } else { new }).ends_with('\r')
    {
        made.text.truncate(new.len());
        made.range.end -= 1;
    }
    made
}

/// Whether a piece can have formulas in its text.
pub(super) fn has_formulas(kind: PieceKind) -> bool {
    kind.has_words() || kind == PieceKind::Table
}

/// The lines of the pieces that an edit can bring together.
struct Lines<'a> {
    text: &'a str,
    split: &'a Split,
    pieces: &'a [Piece],
    range: Range<usize>,
}

impl Lines<'_> {
    /// The lines with formulas that hold.
    fn hold(&self, plan: &Plan<'_>) -> Held {
        let start = self.range.start;
        let inlines = self.pieces.iter().flat_map(|piece| {
            let mut inlines = inlines_of(self.text, piece, &self.split.definitions);
            for inline in &mut inlines {
                inline.range = back(inline.range, start);
            }
            inlines
        });
        let inlines: Vec<_> = inlines.collect();
        let lines = &self.text[self.range.clone()];
        let new = plan.kept.new_formula.map(|at| at as usize);
        let new = new.and_then(|at| at.checked_sub(start));
        let here = |range: ByteRange| {
            let at = |at: u32| at.saturating_sub(start as u32);
            ByteRange::new(at(range.start), at(range.end))
        };
        let touched = plan.linked.map_or_else(
            || Touched::Text(here(plan.gone)),
            |linked| Touched::Links(here(linked)),
        );
        if plan.made == Made::Always {
            Held::without_dollars(lines, &inlines, touched, new, plan.typed)
        } else {
            Held::new(lines, &inlines, touched, plan.typed)
        }
    }

    /// `pieces`, which are these, and those around them that `made`, an edit with formulas that hold, writes again, if they
    /// have formulas or what stands for a sign here. That can be what is below in an item.
    fn reached(&self, held: &Held, made: &Replacement, pieces: Range<usize>) -> Range<usize> {
        let end = self.range.start + held.text.len();
        let below = (made.range.end as usize).saturating_sub(end);
        let (from, to) = (made.range.start as usize, self.range.end + below);
        let has_sign = |piece: &Piece| {
            let text = &self.text[usize_range(piece.range)];
            let mut stand_ins = held.stand_ins.iter();
            text.contains('$') || stand_ins.any(|(own, _)| text.contains(*own))
        };
        let all = &self.split.pieces;
        let above = all[..pieces.start].iter().rev();
        let above = above.take_while(|piece| from < piece.range.end as usize);
        let below = all[pieces.end..].iter();
        let below = below.take_while(|piece| (piece.range.start as usize) < to);
        // How many it takes to come to the last one.
        let above = (1..).zip(above).filter(|(_, piece)| has_sign(piece)).last();
        let below = (1..).zip(below).filter(|(_, piece)| has_sign(piece)).last();
        let (above, below) = (
            above.map_or(0, |(count, _)| count),
            below.map_or(0, |(count, _)| count),
        );
        pieces.start - above..pieces.end + below
    }

    /// `made`, an edit of the text `ground`, as one of the document.
    fn settle(
        &self,
        held: &Held,
        (ground, split): (&str, &Split),
        made: Shifted,
        plan: &Plan<'_>,
    ) -> Option<Shifted> {
        let Shifted { edited, range } = apart(made, ground);
        let edit = &edited.made;
        let (from, to) = (edit.range.start as usize, edit.range.end as usize);
        // The rules can write lines again that are around these.
        let start = self.range.start.min(from);
        let end = (self.range.start + held.text.len()).max(to);
        let above = self.above(start);
        let after = [&ground[start..from], &edit.text, &ground[to..end]].concat();
        let gone = plan.gone.start as usize..plan.gone.end as usize;
        let gone =
            gone.start.saturating_sub(self.range.start)..gone.end.saturating_sub(self.range.start);
        let is_in_piece = self.is_in_piece(held, ground, &edited);
        let read = |text: &str, signs, definitions: &Definitions| {
            let first = self.pieces.first();
            match first.filter(|piece| is_in_piece && !can_be_blocks(piece, text, signs)) {
                Some(piece) => Found::of(text, &longer(piece, text.len()), definitions),
                None => found_below(&above, text, definitions),
            }
        };
        let settled = held.settle(&after, &gone, plan.made == Made::Always, |text, signs| {
            read(text, signs, &self.split.definitions)
        })?;
        // A command that takes marks away can make a label that the rule did not know.
        let has_links = plan.made != Made::IfKept
            || settled.has_links(&read(&after, Signed::Other, &split.definitions).links);
        if !has_links {
            return None;
        }
        let Settled {
            text,
            moves,
            others,
            ..
        } = settled;
        let old = &self.text[start..end + self.range.len() - held.text.len()];
        let moves = moves.behind(start);
        let has_typed = plan.typed.iter().any(|typed| typed.contains('$'));
        let is_wanted = match plan.made {
            Made::Always => true,
            Made::IfKept => has_typed || others.is_empty(),
            Made::IfOneMore => {
                let new = usize_range(moves.range(range));
                matches!(&others[..], [other] if start + other.start == new.start && start + other.end == new.end)
            }
        };
        if !is_wanted {
            return None;
        }
        let caret = moves.at(edited.caret as usize);
        let edit = without_same_break(changed(old, start, &text, 0).made, self.text);
        let is_beside =
            |range: &&Range<usize>| start + range.start <= caret && caret <= start + range.end;
        let new = others.iter().find(is_beside);
        // The caret can have gone on behind it.
        let was_new = held.new.map(|at| {
            let at = edited.made.moved((self.range.start + at) as u32);
            moves.at(at as usize)
        });
        let new = new.or_else(|| {
            let mut others = others.iter();
            others.find(|range| was_new == Some(start + range.start))
        });
        Some(Shifted {
            range: moves.range(range),
            edited: Edited {
                made: edit,
                caret: caret as u32,
                kept: Kept {
                    new_formula: new.map(|range| (start + range.start) as u32),
                    ..edited.kept.moved(|at| moves.at(at as usize) as u32)
                },
            },
        })
    }

    /// Whether `edited` changes nothing but the words of one line of the only piece, and not the start of the line, which
    /// tells what block that is in, or the columns of what can be a table.
    fn is_in_piece(&self, held: &Held, ground: &str, edited: &Edited) -> bool {
        let [piece] = self.pieces else {
            return false;
        };
        if piece.kind == PieceKind::Cell {
            return true;
        }
        let edit = &edited.made;
        let start = edit.range.start as usize;
        if !ground[line_start(ground, start)..start].contains(char::is_alphabetic) {
            return false;
        }
        let behind = (piece.range.end - piece.content.end) as usize;
        let end = self.range.start + held.text.len() - behind;
        let is_inside = piece.content.start <= edit.range.start && edit.range.end as usize <= end;
        let gone = &ground[usize_range(edit.range)];
        is_inside
            && ![gone, &edit.text]
                .iter()
                .any(|text| text.contains(['\r', '\n', '|', '\\']))
    }

    /// What the parser has to read before byte `start` of the text, which can be in a block above these.
    fn above(&self, start: usize) -> String {
        let starts = |piece: &Piece| piece.range.start as usize <= start;
        let pieces = &self.split.pieces;
        let piece = pieces.partition_point(starts).saturating_sub(1);
        let own = pieces[piece].range.start as usize;
        above_piece(self.text, self.split, piece) + &self.text[own.min(start)..start]
    }
}

/// `made`, an edit of `text`, with no line break joined to another. Later, what is written again hides that they were two.
fn apart(made: Shifted, text: &str) -> Shifted {
    let Shifted { edited, range } = made;
    let at = |at| edited.made.clone().apart_at(text, at).1;
    Shifted {
        range: ByteRange::new(at(range.start), at(range.end)),
        edited: Edited {
            made: edited.made.clone().apart(text),
            caret: at(edited.caret),
            kept: edited.kept.moved(at),
        },
    }
}

/// The formulas and links of `lines`, which are right below `above`.
fn found_below(above: &str, lines: &str, definitions: &Definitions) -> Found {
    Found::below(above.len(), &[above, lines].concat(), definitions)
}

/// What the parser has to read before piece `piece`.
fn above_piece(text: &str, split: &Split, piece: usize) -> String {
    above(Spot {
        text,
        ending: LineEnding::Lf,
        split,
        piece,
    })
}

/// A paragraph for the commands that write its marks again, with formulas that hold.
pub(super) struct Own<'a> {
    held: Held,
    piece: Piece,
    before: &'a Piece,
    start: usize,
    /// What the parser has to read before the paragraph.
    above: String,
    definitions: &'a Definitions,
    /// These with the labels that the held formulas are in.
    held_definitions: Definitions,
}

impl<'a> Own<'a> {
    /// Piece `index` of `text`, of which `range` is going to change.
    pub fn new(text: &str, split: &'a Split, index: usize, range: ByteRange) -> Self {
        let before = &split.pieces[index];
        let start = before.range.start as usize;
        let mut local = before.clone();
        (local.range, local.content) = (back(local.range, start), back(local.content, start));
        let source = &text[usize_range(before.range)];
        let inlines = if source.contains('$') {
            inlines(source, &local, &split.definitions)
        } else {
            Vec::new()
        };
        let at = |at: u32| at.saturating_sub(start as u32);
        let touched = Touched::Text(ByteRange::new(at(range.start), at(range.end)));
        let held = Held::new(source, &inlines, touched, &[]);
        let piece = longer(&local, held.text.len());
        Self {
            held_definitions: split.definitions.with_labels(&held.labels),
            held,
            piece,
            before,
            start,
            above: above_piece(text, split, index),
            definitions: &split.definitions,
        }
    }

    pub fn paragraph(&self) -> Paragraph<'_> {
        Paragraph::from_source(&self.held.text, self.piece.clone(), &self.held_definitions)
    }

    /// Where `at` of the document is in the paragraph. What starts within a formula has all of it.
    pub fn place(&self, at: usize, is_start: bool) -> usize {
        let at = at as u32;
        let range = self.range(ByteRange::new(at, at + u32::from(is_start)));
        range.start as usize
    }

    /// Where `range` of the document is in the paragraph.
    pub fn range(&self, range: ByteRange) -> ByteRange {
        let at = |at: u32| at.saturating_sub(self.start as u32);
        self.held
            .moves
            .range(ByteRange::new(at(range.start), at(range.end)))
    }

    /// `written`, another form of the paragraph, as it is in the document, and where all is in it. `None` if no signs keep
    /// the formulas.
    pub fn settle(&self, written: &str) -> Option<(String, Moves)> {
        if self.held.is_same() {
            return Some((written.to_owned(), Moves::default()));
        }
        let read = |text: &str, signs, definitions: &Definitions| {
            if can_be_blocks(self.before, text, signs) {
                return found_below(&self.above, text, definitions);
            }
            Found::of(text, &longer(&self.piece, text.len()), definitions)
        };
        let settled = self.held.settle(written, &(0..0), false, |text, signs| {
            read(text, signs, self.definitions)
        })?;
        let links = read(written, Signed::Other, &self.held_definitions).links;
        let is_same = settled.others.is_empty() && settled.has_links(&links);
        is_same.then_some((settled.text, settled.moves))
    }
}

impl Kept {
    /// The same with each place where `at` puts it.
    pub(super) fn moved(&self, at: impl Fn(u32) -> u32) -> Self {
        let mut kept = self.clone();
        if let Some(above) = &mut kept.above {
            above.at = at(above.at);
        }
        if let Some(gap) = &mut kept.gap {
            gap.at = at(gap.at);
        }
        if let Some(blank) = &mut kept.blank {
            *blank = ByteRange::new(at(blank.start), at(blank.end));
        }
        kept.new_formula = kept.new_formula.map(at);
        kept
    }
}

/// `split` with its pieces where `moves` puts them, and with other `labels`.
fn moved(old: &Split, moves: &Moves, labels: &[(String, String)]) -> Split {
    let mut new = split("");
    new.definitions = old.definitions.with_labels(labels);
    new.pieces = old
        .pieces
        .iter()
        .map(|piece| Piece {
            range: moves.range(piece.range),
            content: moves.range(piece.content),
            ..piece.clone()
        })
        .collect();
    new
}
