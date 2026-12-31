//! Putting several blocks in one quote or code block, and taking them out.

use super::super::Spot;
use super::super::levels::{Relevel, starts};
use super::draft::{Becomes, Change, Part, Step};
use super::{block_around, is_front_matter, items, nearest, own_start, words};
use crate::indent::{CODE_INDENT, Walk};
use crate::pieces::{Level, Piece, PieceKind, line_end, line_start, starts_item, trim_break};

/// The marks of a fence, unless there are as many in the text.
const FENCE_LENGTH: usize = 3;

/// Pieces that a quote or code block goes around.
struct Extent {
    first: usize,
    last: usize,
    /// How many of the levels around the first piece hold all of them.
    levels: usize,
}

impl Extent {
    /// From the first of `blocks` to the last.
    fn of(at: Spot<'_>, blocks: &[Spot<'_>]) -> Option<Self> {
        let first = blocks.first()?.piece;
        let last = block_around(at.split, blocks.last()?.piece).end - 1;
        let mut levels = at.split.pieces[first].levels.len();
        for piece in first + 1..=last {
            levels = levels.min(at.at_piece(piece).shared_with_above());
        }
        // Nothing fits between a box and its text.
        if at.at_piece(first).starting_task().is_some() {
            levels = levels.min(at.split.pieces[first].levels.len() - 1);
        }
        Some(Self {
            first,
            last,
            levels,
        })
    }

    /// The same with all of the items and quotes that it has only a part of.
    fn whole(self, at: Spot<'_>) -> Self {
        let (first, last) = around(at, self.first, self.last, self.levels);
        Self {
            first,
            last,
            ..self
        }
    }

    /// The innermost level that is a quote around all of it.
    fn quote(&self, at: Spot<'_>) -> Option<usize> {
        let levels = &at.split.pieces[self.first].levels[..self.levels];
        levels.iter().rposition(|level| *level == Level::Quote)
    }
}

/// The first and last piece that are in the same item or quote at `level` as those from `first` to `last`.
fn around(at: Spot<'_>, mut first: usize, mut last: usize, level: usize) -> (usize, usize) {
    while first > 0 && at.at_piece(first).shared_with_above() > level {
        first -= 1;
    }
    while last + 1 < at.split.pieces.len() && at.at_piece(last + 1).shared_with_above() > level {
        last += 1;
    }
    (first, last)
}

/// Whether all of `blocks` are in one quote.
pub(super) fn is_quoted(at: Spot<'_>, blocks: &[Spot<'_>]) -> bool {
    Extent::of(at, blocks).is_some_and(|extent| extent.quote(at).is_some())
}

/// Puts a quote around `blocks` and what is between them, or takes the quote off that all of them are in.
pub(super) fn switch_quote(at: Spot<'_>, blocks: &[Spot<'_>]) -> Option<Step> {
    let extent = Extent::of(at, blocks)?;
    if let Some(level) = extent.quote(at) {
        let (first, last) = around(at, extent.first, extent.last, level);
        return Some(quote_step(first, last, level, None));
    }
    let extent = extent.whole(at);
    Some(quote_step(
        extent.first,
        extent.last,
        extent.levels,
        Some(Level::Quote),
    ))
}

fn quote_step(first: usize, last: usize, level: usize, into: Option<Level>) -> Step {
    let marker = if into.is_some() { "> " } else { "" };
    Step {
        pieces: first..last + 1,
        level: Some(Change {
            lines: Relevel {
                at: level,
                drop: usize::from(into.is_none()),
                first: marker.to_owned(),
                rest: marker.to_owned(),
            },
            into,
            is_same: false,
        }),
        parts: Vec::new(),
        becomes: Becomes::Same,
    }
}

/// Whether the piece is code that is no front matter and not drawn.
pub(super) fn is_code(at: Spot<'_>) -> bool {
    matches!(at.piece().kind, PieceKind::Code(_))
        && !is_front_matter(at)
        && !at.piece().is_drawn(at.text)
}

/// Puts fences around `blocks` and what is between them. When all of them are code, makes text of them.
pub(super) fn switch_code(at: Spot<'_>, blocks: &[Spot<'_>]) -> Vec<Step> {
    if blocks.iter().all(|block| is_code(*block)) {
        return blocks.iter().map(|block| as_markdown(*block)).collect();
    }
    // By itself a diagram stays a drawing.
    if let [block] = blocks
        && block.piece().is_diagram(block.text)
    {
        return Vec::new();
    }
    if let [block] = blocks
        && let Some(step) = without_marker(*block)
    {
        return vec![step];
    }
    let Some(extent) = Extent::of(at, blocks).map(|extent| extent.whole(at)) else {
        return Vec::new();
    };
    let mut parts = whole_lines(at, &extent);
    parts.extend(fences(at, &extent));
    vec![Step {
        pieces: extent.first..extent.last + 1,
        level: None,
        parts,
        becomes: Becomes::Source {
            end: extent.last + 1,
            levels: extent.levels,
        },
    }]
}

/// Makes code of a heading or item without its marker. `None` for another block.
fn without_marker(at: Spot<'_>) -> Option<Step> {
    let levels = at.piece().levels.len();
    let is_heading = matches!(at.piece().kind, PieceKind::Heading(_));
    let (mut step, levels) = if is_heading {
        (words::paragraph(at)?, levels)
    } else {
        let level = levels
            .checked_sub(1)
            .filter(|&level| starts(at.piece(), level))?;
        (items::without_marker(at, level), level)
    };
    let extent = Extent {
        first: at.piece,
        last: block_around(at.split, at.piece).end - 1,
        levels,
    };
    step.parts.extend(fences(at, &extent));
    step.becomes = Becomes::Source {
        end: extent.last + 1,
        levels,
    };
    Some(step)
}

/// The two lines with fences around the pieces.
fn fences(at: Spot<'_>, extent: &Extent) -> [Part; 2] {
    let (first, last) = (at.at_piece(extent.first), at.at_piece(extent.last));
    let levels = &first.piece().levels[..extent.levels];
    // The text of an item can be on a line below the marker, which stays alone there.
    let start = if starts_item(levels) && first.piece().kind != PieceKind::Empty {
        line_start(at.text, own_start(first))
    } else {
        first.block_start()
    };
    let mut walk = Walk::new(&at.text[start..line_end(at.text, start)]);
    let has_marker = first.piece().has_marker() && start == first.block_start();
    let has_gap = walk.levels(levels.iter().copied(), has_marker);
    let gap = if has_gap { "" } else { " " };
    let end = end_of_source(last, extent.levels);
    let fence = fence_for(first, &at.text[start..end]);
    let prefix = first.piece().level_prefix(at.text, extent.levels);
    let line_break = at.ending.as_str();
    let start = start + walk.bytes();
    [
        Part::new(start..start, [gap, &fence, line_break, &prefix].concat()),
        Part::after(end, [line_break, &prefix, &fence].concat()),
    ]
}

/// Where the last line of the piece ends that is not blank in its first `levels` levels. A `>` alone, at the end of a
/// quote that goes in code, is text there.
fn end_of_source(at: Spot<'_>, levels: usize) -> usize {
    let levels = &at.piece().levels[..levels];
    let mut end = trim_break(at.text, at.block_end());
    let mut line = line_end(at.text, end);
    while line < at.piece().range.end as usize {
        let next = line_end(at.text, line);
        let source = &at.text[line..next];
        let mut walk = Walk::new(source);
        walk.levels(levels.iter().copied(), false);
        if !walk.rest(source).trim().is_empty() {
            end = trim_break(at.text, next);
        }
        line = next;
    }
    end
}

/// A fence longer than any in `text`, with the mark of the nearest one.
fn fence_for(at: Spot<'_>, text: &str) -> String {
    let mark = nearest(at, |near| {
        let language = near.piece().language(near.text)?;
        near.text[..language.start as usize].chars().next_back()
    });
    let mark = mark.unwrap_or('`');
    let runs = text.split(|char| char != mark).map(str::len);
    let length = runs.max().map_or(0, |longest| longest + 1);
    String::from(mark).repeat(length.max(FENCE_LENGTH))
}

/// Gives the lines of paragraphs the markers and indent that they lack: in code, they would end it.
fn whole_lines(at: Spot<'_>, extent: &Extent) -> Vec<Part> {
    let levels = &at.split.pieces[extent.first].levels[..extent.levels];
    let prefix = at.split.pieces[extent.first].level_prefix(at.text, extent.levels);
    let mut parts = Vec::new();
    let mut line = line_end(at.text, at.at_piece(extent.first).block_start());
    let end = at.at_piece(extent.last).block_end();
    while line < end {
        let next = line_end(at.text, line);
        let source = &at.text[line..next];
        let mut walk = Walk::new(source);
        if !walk.levels(levels.iter().copied(), false) && !source.trim().is_empty() {
            parts.push(Part::new(line..line + walk.bytes(), prefix.clone()));
        }
        line = next;
    }
    parts
}

/// Takes the fences or the indent of code off, so that it is read as Markdown.
pub(super) fn as_markdown(at: Spot<'_>) -> Step {
    let pieces = block_around(at.split, at.piece);
    let last = at.at_piece(pieces.end - 1);
    let parts = match at.piece().kind {
        PieceKind::Code(None) => without_indent(at, last.block_end()),
        _ => without_fences(at, last),
    };
    Step {
        pieces,
        level: None,
        parts,
        becomes: Becomes::Markdown,
    }
}

fn without_fences(at: Spot<'_>, last: Spot<'_>) -> Vec<Part> {
    let (start, end) = (own_start(at), last.block_end());
    let first_line = at.piece().content.start as usize;
    let is_empty = at.piece().content.is_empty() && last.piece == at.piece;
    if is_empty || first_line != line_start(at.text, first_line) {
        return vec![Part::new(start..end, "")];
    }
    // The indent of the fence stays in the lines, since it is not in the way of the text.
    let plain = Piece {
        kind: PieceKind::Paragraph,
        ..at.piece().clone()
    };
    let first = first_line + plain.line_prefix(at.text, first_line);
    let closing = (last.piece().content.end as usize).max(first);
    let mut parts = vec![Part::new(start..first, "")];
    if closing < end {
        parts.push(Part::new(closing..end, ""));
    }
    parts
}

fn without_indent(at: Spot<'_>, end: usize) -> Vec<Part> {
    let mut parts = Vec::new();
    let start = at.block_start();
    let mut line = start;
    while line < end {
        let next = line_end(at.text, line);
        let source = &at.text[line..next];
        let mut walk = Walk::new(source);
        let levels = at.piece().levels.iter().copied();
        if walk.levels(levels, line == start && at.piece().has_marker()) {
            let from = walk.bytes();
            walk.indent(CODE_INDENT);
            // What is left of a tab is spaces.
            let rest = walk.rest(source);
            let own = rest.trim_start_matches([' ', '\t']).len();
            let tail = source.len() - own;
            parts.push(Part::new(
                line + from..line + tail,
                &rest[..rest.len() - own],
            ));
        }
        line = next;
    }
    parts.retain(|part| at.text[part.range.clone()] != part.new);
    parts
}
