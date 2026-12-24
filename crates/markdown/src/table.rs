//! Where the cells of a table are in its source, and the text of one as Markdown reads it.

use std::ops::Range;

use nagira_core::ByteRange;

use crate::pieces::{Piece, PieceKind, Place, line_end, trim_break};

/// The cells of a table. The parser reads the lines of a table the same way.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Grid {
    /// The header, the line of dashes below it, and the other rows.
    pub(crate) lines: Vec<GridLine>,
}

/// A cell of a table, by its place in the grid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Cell {
    /// Its row. The header is row 0.
    pub row: usize,
    /// Its column.
    pub column: usize,
    /// Its text in the document, without the spaces around it. A row can lack its last cells: then it is
    /// empty, at the end of the row.
    pub content: ByteRange,
}

/// A line of a table.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct GridLine {
    /// Where it starts, after the quotes and items around the table and its own indent.
    pub start: usize,
    /// Where its text ends.
    pub last: usize,
    /// Where it stops, before its line break.
    pub stop: usize,
    /// What is between its `|`s, spaces included.
    pub slots: Vec<Range<usize>>,
    /// The text in each of these. That of an empty one is where its first letter goes.
    pub contents: Vec<Range<usize>>,
    /// Whether a `|` starts it.
    pub has_lead: bool,
    /// Whether a `|` ends it.
    pub has_trail: bool,
}

/// The lines between the header and the first row.
pub(crate) const DASHES: usize = 1;

/// The most columns of a table that the parser reads as one.
pub(crate) const MAX_COLUMNS: usize = 1024;

impl Grid {
    /// The cells of `piece` of `text`. `None` if it is no table.
    #[must_use]
    pub fn of(text: &str, piece: &Piece) -> Option<Self> {
        if piece.kind != PieceKind::Table {
            return None;
        }
        let (mut at, end) = (piece.content.start as usize, piece.content.end as usize);
        let mut lines = Vec::new();
        while at < end {
            let next = line_end(text, at).min(end);
            let prefix = if lines.is_empty() {
                0
            } else {
                piece.line_prefix(text, at)
            };
            lines.push(GridLine::read(text, at + prefix..trim_break(text, next)));
            at = next;
        }
        (lines.len() > DASHES).then_some(Self { lines })
    }

    /// The table by itself, without what is before its lines in `text`. A row that lacks a `|` at its start gets one:
    /// without its indent, `# a` would be a heading.
    #[must_use]
    pub fn source(&self, text: &str) -> String {
        let mut source = String::new();
        for (index, line) in self.lines.iter().enumerate() {
            if index > DASHES && !line.has_lead {
                source.push('|');
            }
            source.push_str(&text[line.start..line.stop]);
            source.push('\n');
        }
        source
    }

    /// How many columns the table has.
    #[must_use]
    pub fn columns(&self) -> usize {
        self.lines[DASHES].slots.len()
    }

    /// How many rows it has, the header included.
    #[must_use]
    pub fn rows(&self) -> usize {
        self.lines.len() - DASHES
    }

    /// The line of `row`.
    pub(crate) fn line_of(row: usize) -> usize {
        if row == 0 { 0 } else { row + DASHES }
    }

    /// The cell in `row` and `column`, if the table has those.
    #[must_use]
    pub fn cell(&self, row: usize, column: usize) -> Option<Cell> {
        if row >= self.rows() || column >= self.columns() {
            return None;
        }
        let line = &self.lines[Self::line_of(row)];
        let own = line.contents.get(column).cloned();
        let content = own.unwrap_or(line.last..line.last);
        Some(Cell {
            row,
            column,
            content: byte_range(&content),
        })
    }

    /// The space around the text of a new cell in line `index`: one if the cells there have any. A line without a
    /// `|` does not tell, and then the header does.
    pub(crate) fn pad(&self, text: &str, index: usize) -> &'static str {
        let own = &self.lines[index];
        let line = if own.has_lead || own.slots.len() > 1 {
            own
        } else {
            &self.lines[0]
        };
        let is_padded = |slot: &Range<usize>| {
            let slot = &text[slot.clone()];
            slot.starts_with(SPACES) || slot.ends_with(SPACES)
        };
        if line.slots.iter().any(is_padded) {
            " "
        } else {
            ""
        }
    }

    /// The cells in reading order.
    pub fn cells(&self) -> impl DoubleEndedIterator<Item = Cell> + '_ {
        let columns = self.columns();
        (0..self.rows() * columns)
            .filter_map(move |index| self.cell(index / columns, index % columns))
    }

    /// Whether `caret` is in the line of dashes, which is in no cell.
    #[must_use]
    pub fn is_in_dashes(&self, caret: u32) -> bool {
        let line = &self.lines[DASHES];
        (line.start..=line.stop).contains(&(caret as usize))
    }

    /// The cell that `caret` is in. Spaces before the caret belong to its text then, as they were just typed. After
    /// a row that lacks cells it is in the first of those.
    #[must_use]
    pub fn cell_at(&self, caret: u32) -> Option<Cell> {
        let at = caret as usize;
        let index = self.lines.partition_point(|line| line.start <= at);
        let index = index.checked_sub(1).filter(|index| *index != DASHES)?;
        let line = &self.lines[index];
        let is_in = |slot: &Range<usize>| slot.start <= at && at <= slot.end;
        let is_after = line.last <= at && at <= line.stop;
        let column = line.slots.iter().position(is_in);
        let column = column.or(is_after.then_some(line.slots.len()))?;
        let mut cell = self.cell(index.saturating_sub(DASHES), column)?;
        if !cell.content.is_empty() {
            cell.content.end = cell.content.end.max(caret);
        }
        Some(cell)
    }
}

impl GridLine {
    /// The line in `range` of `text`. A `|` after a backslash is text.
    pub fn read(text: &str, range: Range<usize>) -> Self {
        let line = &text[range.clone()];
        let start = range.end - line.trim_start_matches(SPACES).len();
        let last = start + text[start..range.end].trim_end_matches(SPACES).len();
        let bytes = text.as_bytes();
        let has_lead = text[start..last].starts_with('|');
        let first = start + usize::from(has_lead);
        let is_end = |at: usize| bytes[at] == b'|' && !(at > first && bytes[at - 1] == b'\\');
        let has_trail = last > first && is_end(last - 1);
        let end = last - usize::from(has_trail);
        let mut slots = Vec::new();
        let mut from = first;
        for at in (first..end).filter(|&at| is_end(at)) {
            slots.push(from..at);
            from = at + 1;
        }
        slots.push(from..if has_trail { end } else { range.end });
        Self {
            contents: slots.iter().map(|slot| content_in(text, slot)).collect(),
            slots,
            start,
            last,
            stop: range.end,
            has_lead,
            has_trail,
        }
    }

    /// Whether its cells hold `texts`, and a `|` starts it or not, as `has_lead` says.
    pub fn is(&self, text: &str, texts: &[&str], has_lead: bool) -> bool {
        self.has_lead == has_lead && self.texts(text) == texts
    }

    /// What its cells hold.
    pub fn texts<'a>(&self, text: &'a str) -> Vec<&'a str> {
        let contents = self.contents.iter().cloned();
        contents.map(|content| &text[content]).collect()
    }
}

/// What does not count at the edges of a cell.
pub(crate) const SPACES: [char; 2] = [' ', '\t'];

fn content_in(text: &str, slot: &Range<usize>) -> Range<usize> {
    let words = text[slot.clone()].trim_start_matches(SPACES);
    if words.is_empty() {
        // After one space, so that the text gets one on each side.
        let at = slot.start + slot.len().min(1);
        return at..at;
    }
    let start = slot.end - words.len();
    start..start + words.trim_end_matches(SPACES).len()
}

/// The text of a cell as its formats are read: a `|` is written `\|` in a table.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CellText {
    /// The text, with `|` for each `\|`.
    pub text: String,
    start: usize,
}

impl CellText {
    /// The text of the cell with `content` in `text`.
    #[must_use]
    pub fn new(text: &str, content: ByteRange) -> Self {
        let (start, end) = (content.start as usize, content.end as usize);
        Self {
            text: text[start..end].replace("\\|", "|"),
            start,
        }
    }

    /// The text as a piece of its own.
    #[must_use]
    pub fn piece(&self) -> Piece {
        let whole = ByteRange::new(0, self.text.len() as u32);
        Piece {
            range: whole,
            content: whole,
            kind: PieceKind::Cell,
            levels: Vec::new(),
            place: Place::Only,
        }
    }

    /// The place in the document of byte `at` of the text.
    #[must_use]
    pub fn outer(&self, at: u32) -> u32 {
        let before = &self.text[..at as usize];
        (self.start + before.len() + before.matches('|').count()) as u32
    }

    /// The byte of the text that place `at` of the document is at, or before if it is inside a `\|`.
    #[must_use]
    pub fn inner(&self, at: u32) -> u32 {
        let mut place = self.start;
        for (inner, character) in self.text.char_indices() {
            let length = character.len_utf8() + usize::from(character == '|');
            if (at as usize) < place + length {
                return inner as u32;
            }
            place += length;
        }
        self.text.len() as u32
    }
}

/// `text` as it is written in a cell.
pub(crate) fn escaped(text: &str) -> String {
    text.replace('|', "\\|")
}

fn byte_range(range: &Range<usize>) -> ByteRange {
    ByteRange::new(range.start as u32, range.end as u32)
}

#[cfg(test)]
mod tests;
