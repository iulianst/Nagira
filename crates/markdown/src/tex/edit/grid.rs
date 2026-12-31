//! Changes the rows and columns of a grid: a matrix, cases, or lines aligned at a sign.
//!
//! What is in the other cells keeps its bytes. The TeX that comes out is read again, and an edit is made only if each of
//! these cells is where it has to be then, and all beside the grid is as it was.

mod cells;
#[cfg(test)]
mod tests;

use nagira_core::{ByteRange, Replacement};

use self::cells::{Cell, Grid, Row, before_break, ends_comment, has_break, last_break};
use super::attempt::Attempt;
use super::find::slice;
use super::{TexEdited, delete_part};
use crate::tex::scan::is_blank;
use crate::tex::{BoxId, BoxName, PartId, Place, Tex};

/// An edit of the rows and columns, at the cell with the caret.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GridEdit {
    /// A new row above the one of the cell.
    RowAbove,
    /// A new row below it.
    RowBelow,
    /// A new column on the left of the one of the cell.
    ColumnLeft,
    /// A new column on the right of it.
    ColumnRight,
    /// Deletes the row of the cell.
    DeleteRow,
    /// Deletes its column.
    DeleteColumn,
}

/// Makes `edit` at the innermost grid around `place`. The caret goes to the new row or column, or to the cell in the
/// place of the one that went. The last row or column that goes takes the grid along.
///
/// `None` where no grid with cells is around, and where the TeX could not be read as it has to be. Also where a line of
/// the TeX can end for Markdown but not for a comment: with a `\r` by itself and a `\n` in one formula.
#[must_use]
pub fn change_grid(tex: &str, read: &Tex, place: Place, edit: GridEdit) -> Option<TexEdited> {
    read.position(place)?;
    if tex.contains('\n') && tex.replace("\r\n", "").contains('\r') {
        return None;
    }
    let (part, row, column) = grid_around(read, place.within)?;
    let grid = Grid::new(tex, read, part)?;
    let changes = match edit {
        GridEdit::RowAbove => grid.with_row(row, column),
        GridEdit::RowBelow if row + 1 < grid.rows.len() => grid.with_row(row + 1, column),
        GridEdit::RowBelow => grid.with_last_row(column),
        GridEdit::ColumnLeft => vec![grid.with_column(row, column, column)],
        GridEdit::ColumnRight => vec![grid.with_column(row, column, column + 1)],
        GridEdit::DeleteRow if grid.rows.len() == 1 => return delete_part(tex, read, part),
        GridEdit::DeleteRow => grid.without_row(row, column),
        GridEdit::DeleteColumn if grid.columns() == 1 => return delete_part(tex, read, part),
        GridEdit::DeleteColumn => grid.without_column(row, column),
    };
    changes.into_iter().find_map(|change| change.edit(&grid))
}

/// The grid around the box, with the row and the column of the cell that has it.
fn grid_around(read: &Tex, mut within: BoxId) -> Option<(PartId, usize, usize)> {
    loop {
        let has_box = |part: &crate::tex::Part| part.boxes.contains(&within);
        let owner = read.parts.iter().position(has_box)?;
        if let BoxName::Cell { row, column } = read.boxes[within.index()].name {
            return Some((PartId(owner as u32), row as usize, column as usize));
        }
        within = read.parts[owner].within;
    }
}

/// A change of a grid that is not made yet.
struct Change {
    /// What is written in the place of what, in the order of the source.
    pieces: Vec<(ByteRange, String)>,
    /// The old cells where they are then, and `None` for each new one.
    cells: Vec<Vec<Option<Cell>>>,
    /// The row and the column of the caret. It goes to the last ones if there are not so many.
    caret: (usize, usize),
}

impl Change {
    /// `None` if a cell or something beside the grid is not what it has to be.
    fn edit(&self, grid: &Grid<'_>) -> Option<TexEdited> {
        let (made, after) = self.made(grid.tex)?;
        if blank_lines(&after) > blank_lines(grid.tex) {
            // It would end a formula in Markdown.
            return None;
        }
        let now = Tex::read(&after)?;
        let new = Grid::new(&after, &now, grid.part)?;
        if !self.is(grid, &new) {
            return None;
        }
        let row = &new.rows[self.caret.0.min(new.rows.len() - 1)];
        let cell = row.cells[self.caret.1.min(row.cells.len() - 1)];
        let place = Place {
            at: cell.start,
            within: cell.id,
        };
        let stops = now.stops[new.stops()].iter();
        let attempt = Attempt {
            made,
            gone: grid.stops(),
            stops: stops.map(|stop| stop.place.at).collect(),
            caret: place.at,
        };
        attempt
            .keeps_what_is_beside(grid.read, &now)
            .then_some(TexEdited {
                made: attempt.made,
                place,
            })
    }

    /// The replacement for all pieces, and the TeX after it. A line that has only blanks left goes with its line break,
    /// but none where nothing is taken away.
    fn made(&self, tex: &str) -> Option<(Replacement, String)> {
        let start = self.pieces.first()?.0.start;
        let mut after = tex[..start as usize].to_owned();
        let mut at = start;
        for (gone, new) in &self.pieces {
            after += slice(tex, ByteRange::new(at, gone.start.max(at)));
            after += new;
            at = gone.end.max(at);
            if gone.start == gone.end {
                continue;
            }
            let rest = &tex[at as usize..];
            let behind = rest.trim_start_matches([' ', '\t']);
            let line_break = ["\r\n", "\n", "\r"]
                .into_iter()
                .find(|&line_break| behind.starts_with(line_break));
            if let Some(line_break) = line_break
                && after.trim_end_matches([' ', '\t']).ends_with(['\n', '\r'])
            {
                at += (rest.len() - behind.len() + line_break.len()) as u32;
            }
        }
        let made = Replacement {
            range: ByteRange::new(start, at),
            text: after[start as usize..].to_owned(),
        };
        after += &tex[at as usize..];
        Some((made, after))
    }

    /// Whether `new` has these cells, with the bytes that they have in `old`.
    fn is(&self, old: &Grid<'_>, new: &Grid<'_>) -> bool {
        let is_cell = |(was, now): (&Option<Cell>, &Cell)| {
            let was = was.map_or("", |was| old.content(&was));
            was == new.content(now)
        };
        let is_row = |(was, now): (&Vec<Option<Cell>>, &Row)| {
            was.len() == now.cells.len() && was.iter().zip(&now.cells).all(is_cell)
        };
        self.cells.len() == new.rows.len() && self.cells.iter().zip(&new.rows).all(is_row)
    }
}

/// Counts them as Markdown does, where a `\r` by itself is a line break too.
fn blank_lines(tex: &str) -> usize {
    let is_blank = |line: &&str| line.trim_ascii().is_empty();
    let lines = tex.split('\n');
    let lines = lines.flat_map(|line| line.strip_suffix('\r').unwrap_or(line).split('\r'));
    lines.filter(is_blank).count()
}

impl Grid<'_> {
    fn old_cells(&self) -> Vec<Vec<Option<Cell>>> {
        let rows = self.rows.iter();
        rows.map(|row| row.cells.iter().copied().map(Some).collect())
            .collect()
    }

    /// The cells of a new row that is written like `row`.
    fn row_like(&self, row: &Row) -> String {
        let cells = (0..self.columns()).map(|column| match row.cells.get(column) {
            Some(cell) => self.blanks_like(cell),
            None => " ",
        });
        cells.collect::<Vec<_>>().join("&")
    }

    /// A new row right before the one with the number `row`.
    fn with_row(&self, row: usize, column: usize) -> Vec<Change> {
        let below = &self.rows[row];
        let at = below.start;
        // Right behind a line break, a `[` would begin the room below the row.
        let blank = if self.has_bracket_at(at) { " " } else { "" };
        let mut cells = self.old_cells();
        cells.insert(row, vec![None; self.columns()]);
        let change = |pieces| Change {
            pieces,
            cells: cells.clone(),
            caret: (row, column),
        };
        let new = (
            ByteRange::new(at, at),
            format!(r"{}\\{blank}", self.row_like(below)),
        );
        let end = below.last().end;
        vec![
            change(vec![new.clone()]),
            // The last row can have only an empty cell, as in a matrix without anything.
            change(vec![new, (ByteRange::new(end, end), r"\\".to_owned())]),
        ]
    }

    /// A new row behind all others. The engine leaves out a last row without a sign or a `&`, so such a one needs a
    /// line break behind it.
    fn with_last_row(&self, column: usize) -> Vec<Change> {
        let count = self.rows.len();
        let last = &self.rows[count - 1];
        let new = self.row_like(last);
        let mut cells = self.old_cells();
        cells.push(vec![None; self.columns()]);
        let change = |pieces| Change {
            pieces,
            cells: cells.clone(),
            caret: (count, column),
        };
        if last.break_end.is_some() {
            let line_break = if ends_comment(&new) {
                ""
            } else {
                self.break_of_comment(last)
            };
            let at = last.end + line_break.len() as u32;
            let at = ByteRange::new(at, at);
            return vec![change(vec![(at, new + r"\\")])];
        }
        let cell = last.last();
        let tail = self.tail(cell);
        // The line break goes before a comment on the last row, and the new row behind it.
        let comment = tail.rfind('%').map_or(0, |comment| {
            let rest = &tail[comment..];
            let end = rest.find('\n').map_or(rest.len(), |end| end + 1);
            comment
                + if ends_comment(&new) {
                    rest[..end].trim_end_matches(['\r', '\n']).len()
                } else {
                    end
                }
        });
        let above = count.checked_sub(2).map(|above| self.rows[above].last());
        let blank = before_break(self.tail(above.unwrap_or(cell)));
        let end = ByteRange::new(cell.end, cell.end);
        let at = cell.end + comment as u32;
        let at = ByteRange::new(at, at);
        let mut short = new.as_str();
        // Its own last line break or blank is there already.
        if tail[comment..].starts_with(is_blank) {
            let blanks = new.trim_end_matches(is_blank).len();
            let line_break = new[blanks..].find(['\r', '\n']);
            short = &new[..line_break.map_or(new.len(), |at| blanks + at)];
        }
        if tail[comment..].starts_with([' ', '\t']) {
            short = short.trim_end_matches([' ', '\t']);
        }
        [short.to_owned(), new.clone() + r"\\"]
            .into_iter()
            .map(|new| change(vec![(end, format!(r"{blank}\\")), (at, new)]))
            .collect()
    }

    fn without_row(&self, row: usize, column: usize) -> Vec<Change> {
        let gone = &self.rows[row];
        let mut cells = self.old_cells();
        cells.remove(row);
        let change = |pieces| Change {
            pieces,
            cells: cells.clone(),
            caret: (row, column),
        };
        if gone.break_end.is_some() {
            let all = ByteRange::new(gone.start, gone.end);
            return vec![change(vec![(all, self.break_before(row, all))])];
        }
        // It is the last one, so the line break above it goes too.
        let above = &self.rows[row - 1];
        let (cell, kept) = (gone.last(), above.last());
        let mut end = cell.end + last_break(self.tail(cell)) as u32;
        let break_end = above.break_end.unwrap_or(above.end);
        let tail = self.tail(kept);
        let comments = tail.rfind('%').map_or(0, |comment| {
            tail[comment..]
                .find('\n')
                .map_or(tail.len(), |end| comment + end + 1)
        });
        if comments > 0 && above.end == break_end {
            // Their line break is enough.
            end = cell.close;
        }
        // A comment before the room below that row stays, with the blanks before the line break.
        let room = slice(self.tex, ByteRange::new(kept.close, break_end));
        let own = room.find('%').zip(room.rfind('\n'));
        let own = own.map_or("", |(start, end)| &room[start..=end]);
        let start = if own.is_empty() {
            kept.end + comments as u32
        } else {
            kept.close
        };
        let sign = ByteRange::new(start, break_end);
        let rest = ByteRange::new(gone.start, end);
        let line_break = self.break_before(row, rest);
        vec![
            change(vec![(sign, own.to_owned()), (rest, line_break.clone())]),
            // A row without a sign or a `&` would be left out if the line break behind it went.
            change(vec![(rest, line_break)]),
        ]
    }

    /// The line break of the comment that is behind the one of `row`, or nothing. Without it all behind it would be in the
    /// comment.
    fn break_of_comment(&self, row: &Row) -> &str {
        if row.break_end.is_none_or(|end| end == row.end) {
            return "";
        }
        let rest = &self.tex[row.end as usize..];
        rest.find('\n').map_or("", |end| &rest[..=end])
    }

    /// What has to be in the place of `gone`, from the start of the row with this number on: the line break of a comment
    /// before it, if no other one is behind, and a blank before a `[`, which would begin the room below the row above.
    fn break_before(&self, row: usize, gone: ByteRange) -> String {
        let Some(above) = row.checked_sub(1).map(|above| &self.rows[above]) else {
            return String::new();
        };
        let line_break = self.break_of_comment(above);
        let is_bracket = self.has_bracket_behind(line_break, gone.end);
        let is_there = ends_comment(&self.tex[gone.end as usize..]);
        if is_there && !is_bracket {
            return String::new();
        }
        line_break.to_owned() + if is_bracket { " " } else { "" }
    }

    /// A new column with the number `new`, right beside `column`. A row without a cell there gets none.
    fn with_column(&self, row: usize, column: usize, new: usize) -> Change {
        let mut pieces: Vec<_> = self.letter_like(column).into_iter().collect();
        let mut cells = self.old_cells();
        for (row, cells) in self.rows.iter().zip(&mut cells) {
            if row.cells.len() <= column {
                continue;
            }
            cells.insert(new, None);
            let (at, text) = if let Some(next) = row.cells.get(new) {
                let like = row.cells.get(new.max(1)).unwrap_or(next);
                let lead = self.lead(like);
                let blank = if has_break(lead) { " " } else { lead };
                (next.start, format!("&{blank}"))
            } else {
                let last = row.last();
                let (lead, tail) = (self.lead(last), self.tail(last));
                let is_empty = last.start == last.end;
                let before = match column.checked_sub(1) {
                    // The blanks before an empty cell are there already.
                    _ if is_empty => "",
                    Some(before) => before_break(self.tail(&row.cells[before])),
                    None => before_break(tail),
                };
                let is_apart = tail.starts_with([' ', '\t']) || lead.is_empty();
                (
                    last.end,
                    format!("{before}&{}", if is_apart { "" } else { " " }),
                )
            };
            pieces.push((ByteRange::new(at, at), text));
        }
        Change {
            pieces,
            cells,
            caret: (row, new),
        }
    }

    /// The letter for a new column of an `array`: that of the column beside it once more.
    fn letter_like(&self, column: usize) -> Option<(ByteRange, String)> {
        let letter = *self.letters.get(column)?;
        let at = ByteRange::new(letter, letter);
        let text = slice(self.tex, ByteRange::new(letter, letter + 1));
        Some((at, text.to_owned()))
    }

    fn without_column(&self, row: usize, column: usize) -> Vec<Change> {
        let mut pieces = Vec::new();
        if let Some(&letter) = self.letters.get(column) {
            pieces.push((ByteRange::new(letter, letter + 1), String::new()));
        }
        let mut cells = self.old_cells();
        for (number, (row, cells)) in self.rows.iter().zip(&mut cells).enumerate() {
            let Some(cell) = row.cells.get(column) else {
                continue;
            };
            if row.cells.len() > 1 {
                cells.remove(column);
                pieces.push(self.without_cell(number, column));
                continue;
            }
            // It is the only one of its row. As the last row it is left out then.
            cells[0] = None;
            let (lead, tail) = (self.lead(cell), self.tail(cell));
            if row.break_end.is_none() && !self.keeps_last_row {
                cells.clear();
                let gone = ByteRange::new(cell.from, cell.end + last_break(tail) as u32);
                pieces.push((gone, self.break_before(number, gone)));
                continue;
            }
            let end = if lead.is_empty() || has_break(tail) {
                cell.end
            } else {
                cell.close
            };
            pieces.push((ByteRange::new(cell.start, end), String::new()));
        }
        cells.retain(|row| !row.is_empty());
        let change = |pieces| Change {
            pieces,
            cells: cells.clone(),
            caret: (row, column),
        };
        let mut with_break = pieces.clone();
        if let Some((_, text)) = with_break.last_mut() {
            // The engine leaves out a last row that has only an empty cell, but not with a line break behind it.
            *text += r"\\";
        }
        vec![change(pieces), change(with_break)]
    }

    /// Takes a cell out of a row that has others, with the `&` beside it. The comments of the others stay.
    fn without_cell(&self, number: usize, column: usize) -> (ByteRange, String) {
        let row = &self.rows[number];
        let cell = &row.cells[column];
        let Some(before) = column.checked_sub(1).map(|before| &row.cells[before]) else {
            let next = &row.cells[1];
            let end = if self.lead(next).contains('%') {
                next.from
            } else {
                next.start
            };
            let is_bracket = self.is_behind_break(number, cell.start)
                && self.has_bracket_behind(self.lead(cell), end);
            let blank = if is_bracket { " " } else { "" };
            return (ByteRange::new(cell.start, end), blank.to_owned());
        };
        let range = if !self.tail(before).contains('%') {
            ByteRange::new(before.end, cell.end)
        } else if self.tail(cell).contains('%') {
            ByteRange::new(before.close, cell.end)
        } else {
            // The line break of the comment is enough.
            ByteRange::new(before.close, cell.close)
        };
        (range, String::new())
    }
}
