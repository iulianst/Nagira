//! Adding and deleting rows and columns of a table. What stays keeps its bytes.

use nagira_core::newline::is_break;

use super::{Edited, Spot};
use crate::pieces::{Piece, PieceKind, split};
use crate::table::{Cell, Grid, GridLine, SPACES};

/// A new table: a header with three columns, and two rows.
pub const NEW_TABLE: &str = "|  |  |  |\n| --- | --- | --- |\n|  |  |  |\n|  |  |  |";

/// A change of the rows or columns of a table, beside one of its cells or of that.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TableEdit {
    /// Puts an empty row above the cell.
    RowAbove,
    /// Puts an empty row below it.
    RowBelow,
    /// Puts an empty column before it.
    ColumnLeft,
    /// Puts an empty column after it.
    ColumnRight,
    /// Deletes its row.
    DeleteRow,
    /// Deletes its column.
    DeleteColumn,
}

impl TableEdit {
    /// Whether it can be made at `cell`. The header is always the first row, and a table has a column.
    #[must_use]
    pub fn can_apply(self, grid: &Grid, cell: Cell) -> bool {
        match self {
            Self::RowAbove | Self::DeleteRow => cell.row > 0,
            Self::DeleteColumn => grid.columns() > 1,
            Self::RowBelow | Self::ColumnLeft | Self::ColumnRight => true,
        }
    }
}

/// A table with a row or column more or less.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChangedTable {
    /// The edit that makes it.
    pub edited: Edited,
    /// The row that the caret goes to. The place of the caret does not say it: the cells that a row lacks are all
    /// at its end.
    pub row: usize,
    /// The column that the caret goes to.
    pub column: usize,
}

/// Makes `edit` at `cell` of `grid`, the cells of the piece of `at`. The caret goes to the new row or column, or
/// to the cell in the place of the one that went. `None` if the edit cannot be made.
#[must_use]
pub fn change_table(
    at: Spot<'_>,
    grid: &Grid,
    cell: Cell,
    edit: TableEdit,
) -> Option<ChangedTable> {
    if !edit.can_apply(grid, cell) {
        return None;
    }
    let Cell { row, column, .. } = cell;
    let (rows, columns) = (grid.rows(), grid.columns());
    let (size, target) = match edit {
        TableEdit::RowAbove => ((rows + 1, columns), (row, column)),
        TableEdit::RowBelow => ((rows + 1, columns), (row + 1, column)),
        TableEdit::ColumnLeft => ((rows, columns + 1), (row, column)),
        TableEdit::ColumnRight => ((rows, columns + 1), (row, column + 1)),
        TableEdit::DeleteRow => ((rows - 1, columns), (row.min(rows - 2), column)),
        TableEdit::DeleteColumn => ((rows, columns - 1), (row, column.min(columns - 2))),
    };
    match edit {
        TableEdit::RowAbove => finish(at, grid, with_row(at, grid, row - 1), size, target),
        TableEdit::RowBelow => finish(at, grid, with_row(at, grid, row), size, target),
        TableEdit::DeleteRow => {
            let mut lines = lines_of(at, grid);
            lines.remove(Grid::line_of(row));
            finish(at, grid, lines, size, target)
        }
        TableEdit::ColumnLeft | TableEdit::ColumnRight => {
            let line = |line: &GridLine, cell| with_column(at.text, line, target.1, cell);
            with_columns(at, grid, line, size, target)
        }
        TableEdit::DeleteColumn => {
            let line = |line: &GridLine, _| without_column(at.text, line, column);
            with_columns(at, grid, line, size, target)
        }
    }
}

/// The lines of a table, each with what is before it: the line break, and the syntax around the table.
fn lines_of(at: Spot<'_>, grid: &Grid) -> Vec<(String, String)> {
    let mut last = at.piece().content.start as usize;
    let lines = grid.lines.iter().map(|line| {
        let before = at.text[last..line.start].to_owned();
        last = line.stop;
        (before, at.text[line.start..line.stop].to_owned())
    });
    lines.collect()
}

/// The lines with an empty row below `row`.
fn with_row(at: Spot<'_>, grid: &Grid, row: usize) -> Vec<(String, String)> {
    let mut lines = lines_of(at, grid);
    // The first row is below the dashes.
    let line = if row == 0 { 2 } else { Grid::line_of(row) + 1 };
    // It starts as the line of dashes does, with the tabs that are there.
    let prefix = lines[1].0.trim_start_matches(is_break);
    let before = [at.ending.as_str(), prefix].concat();
    let cells = ["|", &"  |".repeat(grid.columns())].concat();
    lines.insert(line, (before, cells));
    lines
}

/// A line with a column more or less, what its cells hold then, and whether a `|` starts and ends it.
struct Changed<'a> {
    line: String,
    texts: Vec<&'a str>,
    has_lead: bool,
    has_trail: bool,
}

impl Changed<'_> {
    fn enclosed(&self) -> String {
        enclosed(&self.line, self.has_lead, self.has_trail)
    }

    fn holds(&self, line: &str) -> bool {
        GridLine::read(line, 0..line.len()).is(line, &self.texts, self.has_lead)
    }
}

/// The edit that changes each line as `change` does. It gets what a new cell of the line holds.
fn with_columns<'a>(
    at: Spot<'a>,
    grid: &Grid,
    change: impl Fn(&GridLine, &'static str) -> Option<Changed<'a>>,
    size: (usize, usize),
    target: (usize, usize),
) -> Option<ChangedTable> {
    let mut lines = lines_of(at, grid);
    let mut first = Vec::new();
    for (index, (line, (_, text))) in grid.lines.iter().zip(&mut lines).enumerate() {
        let cell = if index == 1 { " --- " } else { "  " };
        let Some(changed) = change(line, cell) else {
            continue;
        };
        let is_first = index < 2;
        *text = if changed.holds(&changed.line) && (is_first || stands(&changed.line, None)) {
            changed.line.clone()
        } else {
            changed.enclosed()
        };
        if is_first {
            first.push(changed);
        }
    }
    // Without a `|` at its ends, the header and its dashes can be something else.
    if !stands(&lines[0].1, Some(&lines[1].1)) {
        for (changed, (_, text)) in first.iter().zip(&mut lines) {
            *text = changed.enclosed();
        }
    }
    finish(at, grid, lines, size, target)
}

/// `line` with a new cell with `cell` before column `column`. `None` if it ends before that.
fn with_column<'a>(
    text: &'a str,
    line: &GridLine,
    column: usize,
    cell: &'static str,
) -> Option<Changed<'a>> {
    let mut texts = line.texts(text);
    if column > texts.len() {
        return None;
    }
    let is_last = column == texts.len();
    let (place, new) = match column {
        _ if is_last && line.has_trail => (line.last, [cell, "|"].concat()),
        _ if is_last => (line.last, [" |", cell, "|"].concat()),
        0 if !line.has_lead => (line.start, ["|", cell, "| "].concat()),
        _ => (line.slots[column].start, [cell, "|"].concat()),
    };
    texts.insert(column, cell.trim());
    Some(Changed {
        line: [&text[line.start..place], &new, &text[place..line.stop]].concat(),
        texts,
        has_lead: line.has_lead || column == 0,
        has_trail: line.has_trail || is_last,
    })
}

/// `line` without its cell in column `column`. `None` if it has none there.
fn without_column<'a>(text: &'a str, line: &GridLine, column: usize) -> Option<Changed<'a>> {
    let mut texts = line.texts(text);
    if column >= texts.len() {
        return None;
    }
    if texts.len() == 1 {
        return Some(Changed {
            line: "|  |".to_owned(),
            texts: vec![""],
            has_lead: true,
            has_trail: true,
        });
    }
    let slot = &line.slots[column];
    let has_next = column + 1 < texts.len() || line.has_trail;
    let gone = if has_next {
        // A line does not start with the space that was after a `|`.
        let rest = &text[slot.end + 1..line.stop];
        let is_first = column == 0 && !line.has_lead;
        let spaces = rest.len() - rest.trim_start_matches(SPACES).len();
        slot.start..slot.end + 1 + if is_first { spaces } else { 0 }
    } else {
        slot.start - 1..slot.end
    };
    texts.remove(column);
    Some(Changed {
        line: [&text[line.start..gone.start], &text[gone.end..line.stop]].concat(),
        texts,
        has_lead: line.has_lead,
        has_trail: line.has_trail,
    })
}

/// The edit that makes the table `lines`, with the caret in the cell `target`. `None` if that is not a table with
/// `size` rows and columns.
fn finish(
    at: Spot<'_>,
    grid: &Grid,
    lines: Vec<(String, String)>,
    (rows, columns): (usize, usize),
    (row, column): (usize, usize),
) -> Option<ChangedTable> {
    let is_table = stands(&lines[0].1, Some(&lines[1].1));
    let start = at.piece().content.start as usize;
    let end = grid.lines.last()?.stop;
    let new: String = lines
        .into_iter()
        .flat_map(|(before, line)| [before, line])
        .collect();
    let content = nagira_core::ByteRange::new(0, new.len() as u32);
    let table = Piece {
        range: content,
        content,
        ..at.piece().clone()
    };
    let made = Grid::of(&new, &table)?;
    let caret = made.cell(row, column)?.content.start as usize;
    let is_whole = is_table && made.rows() == rows && made.columns() == columns;
    is_whole.then(|| ChangedTable {
        edited: at.changed(start..end, &new, caret),
        row,
        column,
    })
}

/// `line` with a `|` at both ends, where it has none yet.
pub(super) fn enclosed(line: &str, has_lead: bool, has_trail: bool) -> String {
    let lead = if has_lead { "" } else { "| " };
    let trail = if has_trail { "" } else { " |" };
    [lead, line, trail].concat()
}

/// Whether `line` is read as a row of a table, or with `dashes`, those of the table, as its header. Without a `|`
/// at the start it can be a block of its own, such as an item.
pub(super) fn stands(line: &str, dashes: Option<&str>) -> bool {
    if line.starts_with('|') && dashes.is_none_or(|dashes| dashes.starts_with('|')) {
        return true;
    }
    // After the marker of an item, spaces would move its text.
    if line.starts_with(SPACES) {
        return false;
    }
    // The line break keeps dashes from being front matter.
    let (table, rows) = match dashes {
        Some(dashes) => (["\n", line, "\n", dashes].concat(), 1),
        None => (["\n| a |\n| - |\n", line].concat(), 2),
    };
    let pieces = split(&table).pieces;
    let [piece] = pieces.as_slice() else {
        return false;
    };
    piece.kind == PieceKind::Table
        && Grid::of(&table, piece).is_some_and(|grid| grid.rows() == rows)
}

#[cfg(test)]
mod tests;
