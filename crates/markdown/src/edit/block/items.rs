//! Making items of blocks, and taking the markers of items off.

use nagira_core::newline::is_break;

use super::super::Spot;
use super::super::between::shared_with;
use super::super::levels::{Relevel, starts};
use super::draft::{Becomes, Change, Part, Step};
use super::words::{is_plain_alone, without_marks};
use super::{BlockType, nearest, own_start};
use crate::indent::{TAB, Walk};
use crate::pieces::{Item, Level, PieceKind, line_end};

/// What comes before the text of a task.
const BOX: &str = "[ ] ";

/// The type of an item. A numbered task is a task.
fn type_of(item: Item) -> BlockType {
    match item {
        Item { task: Some(_), .. } => BlockType::TaskList,
        Item {
            number: Some(_), ..
        } => BlockType::NumberedList,
        _ => BlockType::BulletList,
    }
}

/// Whether the text of the piece is right in an item of type `to`.
pub(super) fn is_in(at: Spot<'_>, to: BlockType) -> bool {
    at.item().is_some_and(|(_, item)| type_of(item) == to)
}

/// Takes the marker off the item at `level`, which starts in the piece. What is nested in it comes out with it.
pub(super) fn without_marker(at: Spot<'_>, level: usize) -> Step {
    let is_own = level + 1 == at.piece().levels.len();
    Step {
        pieces: at.item_pieces(level),
        level: Some(Change {
            lines: Relevel {
                at: level,
                drop: 1,
                ..Relevel::default()
            },
            into: None,
            is_same: false,
        }),
        parts: without_box(at).filter(|_| is_own).into_iter().collect(),
        becomes: if is_own && is_plain(at) {
            Becomes::Words(PieceKind::Paragraph)
        } else {
            Becomes::Same
        },
    }
}

/// Gives the item at `level`, which starts in the piece, another number. `None` for an item without one.
pub(in crate::edit) fn numbered(at: Spot<'_>, level: usize, number: u64) -> Option<Step> {
    let Level::Item(was) = *at.piece().levels.get(level)? else {
        return None;
    };
    let token = token(Some(number), at.marker(level)?.sign);
    let (first, width) = OwnMarker::of(at, level)?.with(&token, was.width);
    let into = Item {
        number: Some(number),
        width,
        ..was
    };
    Some(Step {
        pieces: at.item_pieces(level),
        level: Some(Change {
            lines: Relevel {
                at: level,
                drop: 1,
                first,
                rest: " ".repeat(width),
            },
            into: Some(Level::Item(into)),
            is_same: false,
        }),
        parts: Vec::new(),
        becomes: Becomes::Same,
    })
}

/// Takes the box of a task that starts in the piece out.
fn without_box(at: Spot<'_>) -> Option<Part> {
    at.starting_task()?;
    let (start, content) = (at.block_start(), at.piece().content.start as usize);
    let boxed = start + at.text[start..content].rfind('[')?;
    Some(Part::new(boxed..content, ""))
}

fn is_plain(at: Spot<'_>) -> bool {
    matches!(at.piece().kind, PieceKind::Paragraph | PieceKind::Empty)
}

fn has_words(at: Spot<'_>) -> bool {
    is_plain(at) || matches!(at.piece().kind, PieceKind::Heading(_))
}

/// An item that is there, or a block that becomes one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Unit {
    /// The piece it starts in.
    first: usize,
    level: usize,
    /// The piece after it.
    end: usize,
    item: Option<Item>,
}

/// Makes each of `blocks`, or the item that it is right in, an item of type `to`. When all are that, their markers are
/// taken off.
pub(super) fn switch(at: Spot<'_>, blocks: &[Spot<'_>], to: BlockType) -> Vec<Step> {
    let mut units: Vec<Unit> = blocks.iter().map(|block| Unit::of(*block)).collect();
    units.sort_by_key(|unit| (unit.first, unit.level));
    units.dedup();
    if blocks.iter().all(|block| is_in(*block, to)) {
        let steps = units.iter();
        return steps
            .map(|unit| without_marker(at.at_piece(unit.first), unit.level))
            .collect();
    }
    let Some(first) = units.first().map(|unit| at.at_piece(unit.first)) else {
        return Vec::new();
    };
    let is_numbered = to == BlockType::NumberedList;
    let default = if is_numbered { "." } else { "-" };
    let mut lists = Lists {
        to,
        sign: near_sign(first, is_numbered).unwrap_or(default),
        items: Vec::new(),
    };
    let units = units.into_iter();
    units
        .filter_map(|unit| lists.step(at.at_piece(unit.first), unit))
        .collect()
}

/// The marker of an item of type `to` right below `above`, in the levels that a row with `prefix` has.
pub(super) fn marker_on_row(above: Option<Spot<'_>>, prefix: &str, to: BlockType) -> String {
    let is_numbered = to == BlockType::NumberedList;
    let default = if is_numbered { "." } else { "-" };
    let (level, _) = levels_of_row(above, prefix);
    let sibling = above.and_then(|above| sibling_in(above, level, is_numbered));
    let near = || above.and_then(|above| near_sign(above, is_numbered));
    let (number, sign) = sibling.unwrap_or_else(|| (1, near().unwrap_or(default)));
    let boxed = if to == BlockType::TaskList { BOX } else { "" };
    token(is_numbered.then_some(number), sign) + " " + boxed
}

/// How many of the levels of the block above a row with `prefix` go on in it, and what is behind them.
pub(super) fn levels_of_row<'a>(above: Option<Spot<'_>>, prefix: &'a str) -> (usize, Walk<'a>) {
    let levels = above.map_or(&[][..], |above| &above.piece().levels);
    let behind = |count: usize| {
        let mut walk = Walk::new(prefix);
        walk.levels(levels[..count].iter().copied(), false)
            .then_some((count, walk))
    };
    let mut counts = (0..=levels.len()).rev();
    counts.find_map(behind).unwrap_or((0, Walk::new(prefix)))
}

fn token(number: Option<u64>, sign: &str) -> String {
    number.map_or(String::new(), |number| number.to_string()) + sign
}

/// The bullet of the nearest list, or what follows its numbers.
fn near_sign(at: Spot<'_>, is_numbered: bool) -> Option<&str> {
    nearest(at, |near| {
        let levels = near.piece().levels.iter();
        let level = levels
            .enumerate()
            .rev()
            .find_map(|(index, level)| match level {
                Level::Item(item) if item.starts && item.number.is_some() == is_numbered => {
                    Some(index)
                }
                _ => None,
            })?;
        near.marker(level).map(|marker| marker.sign)
    })
}

/// The number and sign of an item after the one at `level` around the piece `above`, if they can be in one list.
fn sibling_in(above: Spot<'_>, level: usize, is_numbered: bool) -> Option<(u64, &str)> {
    let Level::Item(item) = above.piece().levels.get(level)? else {
        return None;
    };
    if item.number.is_some() != is_numbered {
        return None;
    }
    let marker = above
        .at_piece(above.item_pieces(level).start)
        .next_marker(level)?;
    Some((marker.number.unwrap_or(1), marker.sign))
}

impl Unit {
    fn of(at: Spot<'_>) -> Self {
        match at.item() {
            Some((level, item)) => {
                let pieces = at.item_pieces(level);
                Self {
                    first: pieces.start,
                    level,
                    end: pieces.end,
                    item: Some(Item {
                        starts: true,
                        ..item
                    }),
                }
            }
            None => Self {
                first: at.piece,
                level: at.piece().levels.len(),
                end: super::block_around(at.split, at.piece).end,
                item: None,
            },
        }
    }
}

/// An item as it is after the command.
struct Written<'a> {
    unit: Unit,
    number: Option<u64>,
    sign: &'a str,
}

/// The lists that the command makes.
struct Lists<'a> {
    to: BlockType,
    /// What new markers have when they are in no list that is there.
    sign: &'a str,
    /// The last item of each list that can go on, outer ones first.
    items: Vec<Written<'a>>,
}

impl<'a> Lists<'a> {
    fn step(&mut self, at: Spot<'a>, unit: Unit) -> Option<Step> {
        let is_task = self.to == BlockType::TaskList;
        let is_own = unit.level + 1 >= at.piece().levels.len();
        // A box is only before text.
        if is_task && !(is_own && has_words(at)) {
            return None;
        }
        // The heading of an item that is there stays one, except in a task.
        if (is_task || unit.item.is_none()) && !is_plain_alone(at) {
            return None;
        }
        let (number, sign) = self.next(at, unit);
        let is_numbered = self.to == BlockType::NumberedList;
        let written = match unit.item {
            Some(item) if is_task || item.number.is_some() == is_numbered => {
                let marker = at.marker(unit.level)?;
                Written {
                    unit,
                    number: marker.number,
                    sign: marker.sign,
                }
            }
            _ => Written {
                unit,
                number: is_numbered.then_some(number),
                sign,
            },
        };
        let step = match unit.item {
            Some(item) => self.changed(at, item, &written),
            None => Some(self.new_item(at, &written)),
        };
        self.items.push(written);
        step
    }

    /// The number and sign of a new marker for `unit`: those of the list right above it, if there is one.
    fn next(&mut self, at: Spot<'a>, unit: Unit) -> (u64, &'a str) {
        let items = &mut self.items;
        items.truncate(items.partition_point(|item| item.unit.level <= unit.level));
        let is_numbered = self.to == BlockType::NumberedList;
        let above = self
            .items
            .pop_if(|above| above.unit.level == unit.level)
            .filter(|above| above.unit.end == unit.first);
        let has_outer = (0..unit.level).any(|level| starts(at.piece(), level));
        if let Some(above) = above.filter(|_| !has_outer) {
            if above.number.is_some() == is_numbered {
                return (above.number.map_or(1, |number| number + 1), above.sign);
            }
            return (1, self.sign);
        }
        let sibling = unit.first.checked_sub(1).and_then(|above| {
            let above = at.at_piece(above);
            let count = unit.level.min(above.piece().levels.len());
            let is_same = shared_with(above.piece(), at.piece(), count) == unit.level;
            sibling_in(above, unit.level, is_numbered).filter(|_| is_same)
        });
        sibling.unwrap_or((1, self.sign))
    }

    /// Gives an item another marker or box.
    fn changed(&self, at: Spot<'_>, was: Item, now: &Written<'_>) -> Option<Step> {
        let level = now.unit.level;
        let is_own = level + 1 == at.piece().levels.len();
        let task = (self.to == BlockType::TaskList).then(|| was.task.unwrap_or(false));
        let marker = OwnMarker::of(at, level)?;
        let token = token(now.number, now.sign);
        let is_same = token == marker.token;
        let mut parts = Vec::new();
        if is_own && task.is_none() {
            parts.extend(without_box(at));
        }
        if task.is_some() && was.task.is_none() {
            parts.extend(without_marks(at));
            parts.push(new_box(at));
        }
        if is_same && parts.is_empty() {
            return None;
        }
        let (first, width) = marker.with(&token, was.width);
        let into = Level::Item(Item {
            number: now.number,
            task,
            width,
            ..was
        });
        Some(Step {
            pieces: now.unit.first..now.unit.end,
            level: Some(Change {
                lines: Relevel {
                    at: level,
                    drop: 1,
                    first,
                    rest: " ".repeat(width),
                },
                into: Some(into),
                is_same,
            }),
            becomes: if is_own && (is_plain(at) || task.is_some()) {
                Becomes::Words(PieceKind::Paragraph)
            } else {
                Becomes::Same
            },
            parts,
        })
    }

    /// Puts a block in an item of its own.
    fn new_item(&self, at: Spot<'_>, now: &Written<'_>) -> Step {
        let is_task = self.to == BlockType::TaskList;
        let token = token(now.number, now.sign) + " ";
        let rest = " ".repeat(token.len());
        let into = Item {
            number: now.number,
            task: is_task.then_some(false),
            width: token.len(),
            starts: true,
        };
        let has_words = has_words(at);
        Step {
            pieces: now.unit.first..now.unit.end,
            level: Some(Change {
                lines: Relevel {
                    at: now.unit.level,
                    drop: 0,
                    first: token + if is_task { BOX } else { "" },
                    rest,
                },
                into: Some(Level::Item(into)),
                is_same: false,
            }),
            parts: if has_words { as_text(at) } else { Vec::new() },
            becomes: if has_words {
                Becomes::Words(PieceKind::Paragraph)
            } else {
                Becomes::Same
            },
        }
    }
}

/// Takes what is around the text of a paragraph or heading out: the marks of the heading, and the indent, which
/// would be a part of the new marker.
fn as_text(at: Spot<'_>) -> Vec<Part> {
    let content = at.piece().content;
    let start = content.start as usize;
    let own = [
        own_start(at).min(start)..start,
        content.end as usize..at.block_end(),
    ];
    let own = own.into_iter().filter(|range| !range.is_empty());
    own.map(|range| Part::new(range, "")).collect()
}

fn new_box(at: Spot<'_>) -> Part {
    let start = at.piece().content.start as usize;
    let is_bare = !at.text[..start].ends_with([' ', '\t', '\r', '\n']);
    let gap = if is_bare { " " } else { "" };
    Part::new(start..start, [gap, BOX].concat())
}

/// The marker of an item as it is written.
struct OwnMarker {
    /// What is before it in the item, in columns from the start of the line.
    column: usize,
    indent: String,
    token: String,
    gap: String,
}

impl OwnMarker {
    /// The marker of the item at `level`, which starts in the piece. `None` if it is not on the first line.
    fn of(at: Spot<'_>, level: usize) -> Option<Self> {
        let start = at.block_start();
        let line = &at.text[start..line_end(at.text, start)];
        let levels = &at.piece().levels;
        let mut walk = Walk::new(line);
        walk.levels(levels[..level].iter().copied(), true);
        let outer = walk;
        walk.levels([levels[level]], true);
        let own = outer.taken_to(walk, line);
        let marker = own.trim_start_matches([' ', '\t']);
        let end = marker.find([' ', '\t']).unwrap_or(marker.len());
        let is_marker = marker[..end].ends_with(['-', '*', '+', '.', ')']);
        is_marker.then(|| Self {
            column: outer.column(),
            indent: own[..own.len() - marker.len()].to_owned(),
            token: marker[..end].trim_end_matches(is_break).to_owned(),
            gap: marker[end..].to_owned(),
        })
    }

    /// The marker, which is `width` wide, with another token, and how wide it is then. The gap stays as it is written.
    fn with(&self, token: &str, width: usize) -> (String, usize) {
        let before = self.indent.len() + token.len();
        let marker = [self.indent.as_str(), token, &self.gap].concat();
        let line = " ".repeat(self.column) + &marker;
        let mut walk = Walk::new(&line);
        walk.go_to(line.len());
        // A marker alone is as wide as with a space.
        let now = walk.column() - self.column + usize::from(self.gap.is_empty());
        if now <= before + TAB {
            return (marker, now);
        }
        // The gap of a tab got so wide that the text would be code.
        let gap = width
            .saturating_sub(self.indent.len() + self.token.len())
            .max(1);
        let marker = [self.indent.as_str(), token, &" ".repeat(gap)].concat();
        (marker, before + gap)
    }
}
