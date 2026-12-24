//! Adding and deleting rows and columns of a table. What stays keeps its bytes.

use nagira_core::newline::is_break;

use super::{Edited, Spot};
use crate::pieces::{Piece, PieceKind, line_end, split};
use crate::table::{Cell, DASHES, Grid, GridLine, MAX_COLUMNS, SPACES};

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
    /// Whether it can be made at `cell`. The header is always the first row, and a table has a column, but not
    /// more of them than are read.
    #[must_use]
    pub fn can_apply(self, grid: &Grid, cell: Cell) -> bool {
        match self {
            Self::RowAbove | Self::DeleteRow => cell.row > 0,
            Self::DeleteColumn => grid.columns() > 1,
            Self::ColumnLeft | Self::ColumnRight => grid.columns() < MAX_COLUMNS,
            Self::RowBelow => true,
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
            let changed = finish(at, grid, without_row(at, grid, row), size, target)?;
            let caret = changed.edited.caret;
            let last = without_last_row(at, grid, caret).filter(|_| row + 1 == rows);
            Some(ChangedTable {
                edited: last.unwrap_or(changed.edited),
                ..changed
            })
        }
        TableEdit::ColumnLeft | TableEdit::ColumnRight => {
            let line = |index| with_column(at.text, grid, index, target.1);
            with_columns(at, grid, line, size, target)
        }
        TableEdit::DeleteColumn => {
            let line = |index: usize| without_column(at.text, &grid.lines[index], column);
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
    let pad = grid.pad(at.text, Grid::line_of(row));
    let cells = ["|", &[pad, pad, "|"].concat().repeat(grid.columns())].concat();
    lines.insert(line, (before, cells));
    lines
}

/// The lines without `row`. It goes with the line break after it, so that the line above keeps its own.
fn without_row(at: Spot<'_>, grid: &Grid, row: usize) -> Vec<(String, String)> {
    let mut lines = lines_of(at, grid);
    let line = Grid::line_of(row);
    let (above, _) = lines.remove(line);
    if let Some((before, _)) = lines.get_mut(line) {
        let line_break = above.len() - above.trim_start_matches(is_break).len();
        *before = [&above[..line_break], before.trim_start_matches(is_break)].concat();
    }
    lines
}

/// The edit that deletes the last row with the line break after it, which is not in the table. `None` if there is no
/// line break.
fn without_last_row(at: Spot<'_>, grid: &Grid, caret: u32) -> Option<Edited> {
    let [.., above, last] = grid.lines.as_slice() else {
        return None;
    };
    let (start, end) = (line_end(at.text, above.stop), line_end(at.text, last.stop));
    (end > last.stop).then(|| Edited {
        caret,
        ..at.changed(start..end, "", 0)
    })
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

/// The edit that changes each line as `change` does, which gets its index.
fn with_columns<'a>(
    at: Spot<'a>,
    grid: &Grid,
    change: impl Fn(usize) -> Option<Changed<'a>>,
    size: (usize, usize),
    target: (usize, usize),
) -> Option<ChangedTable> {
    let mut lines = lines_of(at, grid);
    let mut first = Vec::new();
    for (index, (_, text)) in lines.iter_mut().enumerate() {
        let Some(changed) = change(index) else {
            continue;
        };
        let is_first = index <= DASHES;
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
    if !is_header(at, &lines[0].1, &lines[DASHES].1) {
        for (changed, (_, text)) in first.iter().zip(&mut lines) {
            *text = changed.enclosed();
        }
    }
    finish(at, grid, lines, size, target)
}

/// Line `index` with a new cell before column `column`. `None` if the line lacks cells before that, as it then
/// lacks the new one too.
fn with_column<'a>(text: &'a str, grid: &Grid, index: usize, column: usize) -> Option<Changed<'a>> {
    let line = &grid.lines[index];
    let mut texts = line.texts(text);
    if column > texts.len() || column == texts.len() && column < grid.columns() {
        return None;
    }
    let content = if index == DASHES {
        dashes_like(texts[column.min(texts.len() - 1)])
    } else {
        ""
    };
    let pad = grid.pad(text, index);
    let cell = [pad, content, pad].concat();
    let is_last = column == texts.len();
    let (place, new) = match column {
        _ if is_last && line.has_trail => (line.last, [&cell, "|"].concat()),
        _ if is_last => {
            let space = space_before_end(&text[line.start..line.last], pad);
            (line.last, [space, "|", &cell, "|"].concat())
        }
        0 if !line.has_lead => (line.start, ["|", &cell, "|", pad].concat()),
        _ => (line.slots[column].start, [&cell, "|"].concat()),
    };
    texts.insert(column, content);
    Some(Changed {
        line: [&text[line.start..place], &new, &text[place..line.stop]].concat(),
        texts,
        has_lead: line.has_lead || column == 0,
        has_trail: line.has_trail || is_last,
    })
}

/// The dashes of a new column beside the one with `dashes`: as many, but at most three, and without its alignment.
fn dashes_like(dashes: &str) -> &'static str {
    match dashes.matches('-').count() {
        1 => "-",
        2 => "--",
        _ => "---",
    }
}

/// What goes between `before` and the `|` that ends its cell. After a backslash the `|` would be text.
pub(super) fn space_before_end(before: &str, pad: &'static str) -> &'static str {
    if before.ends_with('\\') { " " } else { pad }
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
    let is_kept = |index: usize| {
        let line = &grid.lines[index];
        lines[index].1 == at.text[line.start..line.stop]
    };
    // A header that stays is one, also if it needs the definition above it for that.
    let is_table = is_kept(0) && is_kept(DASHES) || stands(&lines[0].1, Some(&lines[DASHES].1));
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

/// Whether `line` with `dashes` below it is still the header of the table at `at`, after what is before it there.
pub(super) fn is_header(at: Spot<'_>, line: &str, dashes: &str) -> bool {
    !is_other_in_item(at, line) && !is_title(at, line, dashes) && stands(line, Some(dashes))
}

/// Whether `line` is read as the title of the link definition right above the table, or as the start of one.
fn is_title(at: Spot<'_>, line: &str, dashes: &str) -> bool {
    if !line.starts_with(['"', '\'', '(']) || at.piece().has_marker() {
        return false;
    }
    let above = at.piece.checked_sub(1);
    let Some(above) = above.map(|above| &at.split.pieces[above]) else {
        return false;
    };
    let is_right_above = line_end(at.text, above.content.end as usize) == above.range.end as usize;
    if above.kind != PieceKind::Source || !is_right_above {
        return false;
    }
    let source = [&above.unprefixed(at.text), "\n", line, "\n", dashes].concat();
    let pieces = split(&source).pieces;
    pieces
        .last()
        .is_none_or(|last| last.kind != PieceKind::Table)
}

/// Whether `line`, as the header of the table at `at`, can be something else after the marker of an item: `- |` is read
/// as the dashes of a table when text is right above, and `- --` as a line across the page.
fn is_other_in_item(at: Spot<'_>, line: &str) -> bool {
    if line.trim_matches(SPACES) == "|" {
        return true;
    }
    let before = &at.text[..at.piece().content.start as usize];
    let before = &before[before.rfind(is_break).map_or(0, |found| found + 1)..];
    // The marks of a line across the page are all the same, that of the item included.
    ['-', '*'].into_iter().any(|mark| {
        let is_other = |c: char| c != mark && !SPACES.contains(&c);
        let marker = before.rfind(is_other).map_or(before, |at| &before[at..]);
        !line.contains(is_other) && [marker, line].concat().matches(mark).count() >= 3
    })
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
