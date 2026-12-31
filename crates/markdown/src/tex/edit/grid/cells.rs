//! Where the rows and cells of a grid are in the TeX.

use std::ops::Range;

use nagira_core::ByteRange;

use crate::tex::edit::find::slice;
use crate::tex::scan::Scanner;
use crate::tex::{BoxId, BoxName, PartId, Tex};

/// A grid whose cells are boxes.
pub(super) struct Grid<'a> {
    pub tex: &'a str,
    pub read: &'a Tex,
    pub part: PartId,
    pub rows: Vec<Row>,
    /// Where the letters for the columns of an `array` are, such as those of `{lcr}`.
    pub letters: Vec<u32>,
    /// Whether the engine keeps a last row that has nothing in it, as it does for a small matrix.
    pub keeps_last_row: bool,
}

/// A row. It has at least one cell.
pub(super) struct Row {
    /// Where the blanks before its first cell start.
    pub start: u32,
    pub cells: Vec<Cell>,
    /// Where the line break behind it ends, such as `\\` or `\\[2pt]`. The last row can lack it.
    pub break_end: Option<u32>,
    /// Where it ends, with a comment on the line of that line break.
    pub end: u32,
}

#[derive(Clone, Copy)]
pub(super) struct Cell {
    pub id: BoxId,
    /// Where the blanks and comments before it start.
    pub from: u32,
    pub start: u32,
    /// Behind what can be seen, and never within a line break.
    pub end: u32,
    /// Behind the blanks and comments after that.
    pub close: u32,
}

impl Row {
    pub(super) fn last(&self) -> &Cell {
        // `Grid::new` makes a row only with a cell.
        &self.cells[self.cells.len() - 1]
    }
}

impl<'a> Grid<'a> {
    /// `None` if the cells of the part are no boxes.
    pub(super) fn new(tex: &'a str, read: &'a Tex, part: PartId) -> Option<Self> {
        let grid = read.parts.get(part.index())?;
        let mut scan = Scanner::new(tex);
        scan.at = grid.range.start as usize;
        scan.take_command();
        let name = braces(&mut scan)?;
        let mut letters = Vec::new();
        if slice(tex, name) == "array" {
            let columns = braces(&mut scan)?;
            let is_letter = |at: &u32| tex.as_bytes()[*at as usize].is_ascii_alphabetic();
            letters = (columns.start..columns.end).filter(is_letter).collect();
        }
        let mut rows: Vec<Row> = Vec::new();
        for &id in &grid.boxes {
            let within = &read.boxes[id.index()];
            let BoxName::Cell { column, .. } = within.name else {
                return None;
            };
            let from = scan.at as u32;
            if column == 0 {
                rows.push(Row {
                    start: from,
                    cells: Vec::new(),
                    break_end: None,
                    end: from,
                });
            }
            let row = rows.last_mut()?;
            let (_, last) = read.ends_of(id)?;
            let ByteRange { start, end: close } = within.range;
            let end = read.stops[last].place.at;
            // The first half of a line break can be of a `\ `.
            let (before, behind) = tex.split_at(end as usize);
            let is_within_break = end > start && before.ends_with('\r') && behind.starts_with('\n');
            row.cells.push(Cell {
                id,
                from,
                start,
                end: end + u32::from(is_within_break),
                close,
            });
            row.end = close;
            scan.at = close as usize;
            if !scan.take('&') && scan.take_command() == Some(r"\\") {
                scan.take_gap()?;
                row.break_end = Some(scan.at as u32);
                scan.at += length_of_comment(&tex[scan.at..]);
                row.end = scan.at as u32;
            }
        }
        (!rows.is_empty()).then_some(Self {
            tex,
            read,
            part,
            rows,
            letters,
            keeps_last_row: slice(tex, name) == "smallmatrix",
        })
    }

    /// The numbers of the stops in the cells.
    pub(super) fn stops(&self) -> Range<usize> {
        let ends = |cell: &Cell| self.read.ends_of(cell.id).unwrap_or_default();
        let last = &self.rows[self.rows.len() - 1];
        ends(&self.rows[0].cells[0]).0..ends(last.last()).1 + 1
    }

    /// How many cells the longest row has.
    pub(super) fn columns(&self) -> usize {
        let lengths = self.rows.iter().map(|row| row.cells.len());
        lengths.max().unwrap_or(0)
    }

    /// What can be seen of the cell.
    pub(super) fn content(&self, cell: &Cell) -> &'a str {
        slice(self.tex, ByteRange::new(cell.start, cell.end))
    }

    /// The blanks and comments before the cell.
    pub(super) fn lead(&self, cell: &Cell) -> &'a str {
        slice(self.tex, ByteRange::new(cell.from, cell.start))
    }

    /// The blanks and comments behind it.
    pub(super) fn tail(&self, cell: &Cell) -> &'a str {
        slice(self.tex, ByteRange::new(cell.end, cell.close))
    }

    /// The blanks in a new cell that is written like `cell`: those before that one, from their last line break on, or
    /// else those behind it.
    pub(super) fn blanks_like(&self, cell: &Cell) -> &'a str {
        let (lead, tail) = (self.lead(cell), self.tail(cell));
        if lead.is_empty() && !has_break(tail) {
            tail
        } else {
            &lead[last_break(lead)..]
        }
    }

    /// Whether only comments are between the line break before `row` and the byte `at`. A `[` there would begin the room
    /// below the row above.
    pub(super) fn is_behind_break(&self, row: usize, at: u32) -> bool {
        let above = row.checked_sub(1).map(|above| &self.rows[above]);
        above.and_then(|above| above.break_end).is_some_and(|end| {
            let mut scan = Scanner::new(self.tex);
            scan.at = end as usize;
            scan.skip_comments();
            scan.at == at as usize
        })
    }

    /// Whether a `[` is next at the byte `at`, if comments do not count.
    pub(super) fn has_bracket_at(&self, at: u32) -> bool {
        let mut scan = Scanner::new(self.tex);
        scan.at = at as usize;
        scan.skip_comments();
        scan.next() == Some('[')
    }

    /// The same once `before` stands right before `at`. If that ends a line, the rest of an empty line goes, as in
    /// `Change::made`.
    pub(super) fn has_bracket_behind(&self, before: &str, at: u32) -> bool {
        let rest = &self.tex[at as usize..];
        let behind = rest.trim_start_matches([' ', '\t']);
        if before.is_empty() || !ends_comment(behind) {
            return self.has_bracket_at(at);
        }
        let line_break = behind.find('\n').map_or(0, |end| end + 1);
        self.has_bracket_at(at + (rest.len() - behind.len() + line_break) as u32)
    }
}

/// Reads what is in the braces that are next.
fn braces(scan: &mut Scanner<'_>) -> Option<ByteRange> {
    scan.skip_blanks();
    let start = scan.at as u32 + 1;
    let inside = scan.take_braces()?;
    Some(ByteRange::new(start, start + inside.len() as u32))
}

/// How long a comment is on the line that `rest` begins with, with the blanks before it but not its line break.
fn length_of_comment(rest: &str) -> usize {
    // Looked for first, so that rows on one line do not each go over all of it.
    if !rest.trim_start_matches([' ', '\t']).starts_with('%') {
        return 0;
    }
    let line = rest.split('\n').next().unwrap_or_default();
    line.trim_end_matches('\r').len()
}

/// Whether `rest` begins with what ends a comment before it. A `\r` by itself does not.
pub(super) fn ends_comment(rest: &str) -> bool {
    rest.starts_with('\n') || rest.starts_with("\r\n")
}

pub(super) fn has_break(blanks: &str) -> bool {
    blanks.contains(['\r', '\n'])
}

/// Where the last line break of `blanks` starts, or 0.
pub(super) fn last_break(blanks: &str) -> usize {
    blanks.rfind(['\r', '\n']).map_or(0, |last| {
        let is_second = blanks[..=last].ends_with("\r\n");
        last - usize::from(is_second)
    })
}

/// What goes before a `\\` or a `&`, if `tail` is behind a cell like the one there.
pub(super) fn before_break(tail: &str) -> &'static str {
    if tail.is_empty() { "" } else { " " }
}
