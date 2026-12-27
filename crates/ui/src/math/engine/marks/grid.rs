//! Where the cells of a grid are in which nothing is found, such as one with only a `\color{red}`.
//!
//! The line of each row and the left edge of each column come from all cells that are found, so each other cell has a
//! place in its row and column.

use nagira_markdown::tex::{BoxId, BoxName, Part};

use super::{Finder, Line, Sides, TO_MIDDLE, join};

/// What is found of a row or of a column.
#[derive(Clone, Copy, Default)]
struct Found {
    sides: Option<Sides>,
    /// The line that its letters stand on.
    line: Option<Line>,
}

impl Finder<'_> {
    /// Gives each cell of the grid `part` a place in which nothing is found. `own` is what is drawn of the grid. Says
    /// whether it is a grid.
    pub(super) fn fill_grid(&mut self, part: &Part, own: Option<Sides>) -> bool {
        let of_cell = |id: BoxId| match self.read.boxes()[id.index()].name {
            BoxName::Cell { row, column } => Some((id.index(), row as usize, column as usize)),
            _ => None,
        };
        let cells: Vec<_> = part.boxes.iter().copied().filter_map(of_cell).collect();
        let Some(&(_, last, _)) = cells.last() else {
            return false;
        };
        let count = cells.iter().map(|(_, _, column)| column + 1).max();
        let mut rows = vec![Found::default(); last + 1];
        let mut columns = vec![Found::default(); count.unwrap_or(0)];
        for &(id, row, column) in &cells {
            rows[row].sides = join(rows[row].sides, self.boxes[id]);
            columns[column].sides = join(columns[column].sides, self.boxes[id]);
            let line = self.lines[id].filter(|_| self.is_on_line[id]);
            rows[row].line = rows[row].line.or(line);
        }
        let around = self.lines[part.within.index()].unwrap_or((0.0, 1.0));
        let lines = lines(&rows, own, around);
        let edge = own.map(|[left, _, right, _]| f64::midpoint(left, right));
        let edge = edge.or_else(|| self.edge_before(part, 0));
        let within = self.boxes[part.within.index()];
        let edges = edges(&columns, edge.or(within.map(|[left, ..]| left)));
        for (id, row, column) in cells {
            if self.boxes[id].is_none() {
                let (baseline, x) = (lines[row].0, edges[column]);
                self.boxes[id] = Some([x, baseline, x, baseline]);
                self.lines[id] = Some(lines[row]);
            }
        }
        true
    }
}

/// The line with its middle at `middle`.
fn line_around(middle: f64, size: f64) -> Line {
    (middle + TO_MIDDLE * size, size)
}

/// The line of each row. One in which nothing is found is between those beside it, or right beside the only one. If nothing is found in any, they are
/// around the middle of `own`, or of the line `around` that the grid is on.
fn lines(rows: &[Found], own: Option<Sides>, around: Line) -> Vec<Line> {
    let found = |row: usize| rows[row].sides.map(|sides| (row, sides, rows[row].line));
    // The next one with something in it, from each row on.
    let mut next = vec![None; rows.len()];
    let mut below = None;
    for row in (0..rows.len()).rev() {
        below = found(row).or(below);
        next[row] = below;
    }
    let mut above = None;
    let mut lines = Vec::with_capacity(rows.len());
    for (row, below) in next.into_iter().enumerate() {
        above = found(row).or(above);
        let size = above.or(below).and_then(|(.., line)| line);
        let size = size.map_or(around.1, |(_, size)| size);
        let distance = |other: usize| row.abs_diff(other) as f64;
        lines.push(match (above, below) {
            (Some((at, [_, top, _, bottom], line)), _) if at == row => {
                line.unwrap_or_else(|| line_around(f64::midpoint(top, bottom), size))
            }
            (Some((first, [.., bottom], _)), Some((last, [_, top, ..], _))) => {
                let share = distance(first) / (last - first) as f64;
                line_around(bottom + (top - bottom) * share, size)
            }
            (Some((first, [.., bottom], _)), None) => {
                line_around(bottom + (distance(first) - 0.5) * size, size)
            }
            (None, Some((last, [_, top, ..], _))) => {
                line_around(top - (distance(last) - 0.5) * size, size)
            }
            (None, None) => {
                let middle = own.map_or(around.0 - TO_MIDDLE * size, |[_, top, _, bottom]| {
                    f64::midpoint(top, bottom)
                });
                let from_middle = row as f64 - (rows.len() - 1) as f64 / 2.0;
                line_around(middle + from_middle * size, size)
            }
        });
    }
    lines
}

/// The left edge of each column. One in which nothing is found is behind all columns before it, or else before those
/// behind it. If nothing is found in any, all are at `edge`.
fn edges(columns: &[Found], edge: Option<f64>) -> Vec<f64> {
    let lefts = columns.iter().filter_map(|column| column.sides);
    let first = lefts.map(|sides| sides[0]).reduce(f64::min).or(edge);
    let mut before = first.unwrap_or(0.0);
    let mut edges = Vec::with_capacity(columns.len());
    for column in columns {
        edges.push(column.sides.map_or(before, |sides| sides[0]));
        before = column.sides.map_or(before, |sides| sides[2].max(before));
    }
    edges
}
