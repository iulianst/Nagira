//! Checks of the edits of rows and columns: all other cells keep their bytes and their places.

use nagira_markdown::tex::GridEdit::{
    self, ColumnLeft, ColumnRight, DeleteColumn, DeleteRow, RowAbove, RowBelow,
};
use nagira_markdown::tex::{BoxId, BoxName, Place, Tex, change_grid, delete_part};
use proptest::prelude::*;

use super::{check_part, comments, made, slice};

pub(super) const EDITS: [GridEdit; 6] = [
    RowAbove,
    RowBelow,
    ColumnLeft,
    ColumnRight,
    DeleteRow,
    DeleteColumn,
];

/// What can be seen of each cell of a grid, row by row.
type Cells = Vec<Vec<String>>;

/// The number of the innermost part around `place` that has cells, with the row and the column.
fn grid_around(read: &Tex, place: Place) -> Option<(usize, usize, usize)> {
    let mut within = place.within;
    loop {
        let mut parts = read.parts().iter();
        let owner = parts.position(|part| part.boxes.contains(&within))?;
        if let BoxName::Cell { row, column } = read.boxes()[within.index()].name {
            return Some((owner, row as usize, column as usize));
        }
        within = read.parts()[owner].within;
    }
}

/// `None` if the part with this number has no cells.
fn cells_of(tex: &str, read: &Tex, part: usize) -> Option<Cells> {
    let mut cells = Cells::new();
    let seen = |id: BoxId| {
        let start = read.boxes()[id.index()].range.start;
        let last = read.places().filter(|place| place.within == id).last();
        slice(tex, start, last.map_or(start, |last| last.at)).to_owned()
    };
    for &id in &read.parts().get(part)?.boxes {
        let BoxName::Cell { row, column } = read.boxes()[id.index()].name else {
            return None;
        };
        if column == 0 {
            cells.push(Vec::new());
        }
        assert_eq!(cells.len(), row as usize + 1);
        cells.last_mut()?.push(seen(id));
        assert_eq!(cells.last()?.len(), column as usize + 1);
    }
    Some(cells)
}

/// The cells after `edit`, and where the caret is then. `None` if the grid goes.
fn expected(
    mut cells: Cells,
    (row, column): (usize, usize),
    edit: GridEdit,
) -> Option<(Cells, (usize, usize))> {
    let columns = cells.iter().map(Vec::len).max()?;
    let mut caret = (row, column);
    match edit {
        RowAbove => cells.insert(row, vec![String::new(); columns]),
        RowBelow => {
            caret.0 += 1;
            cells.insert(row + 1, vec![String::new(); columns]);
        }
        ColumnLeft | ColumnRight => {
            caret.1 += usize::from(edit == ColumnRight);
            for row in cells.iter_mut().filter(|row| row.len() > column) {
                row.insert(caret.1, String::new());
            }
        }
        DeleteRow => {
            cells.remove(row);
        }
        DeleteColumn => {
            for row in cells.iter_mut().filter(|row| row.len() > column) {
                row.remove(column);
            }
            if cells.iter().all(Vec::is_empty) {
                return None;
            }
            // A row that is not the last one still has a cell.
            let last = cells.len() - 1;
            for row in cells[..last].iter_mut().filter(|row| row.is_empty()) {
                row.push(String::new());
            }
        }
    }
    (!cells.is_empty()).then_some((cells, caret))
}

/// Whether `more` has all signs of `less` in the same order.
fn is_within(less: &str, more: &str) -> bool {
    let mut more = more.chars();
    less.chars().all(|sign| more.any(|other| other == sign))
}

fn lines_of_comments(tex: &str) -> Vec<String> {
    let comments = comments(tex);
    let lines = comments.lines().filter(|line| !line.is_empty());
    lines.map(str::to_owned).collect()
}

fn blank_lines(tex: &str) -> usize {
    let tex = tex.replace("\r\n", "\n");
    let lines = tex.split(['\n', '\r']);
    lines.filter(|line| line.trim().is_empty()).count()
}

pub(super) fn check_grid(
    tex: &str,
    read: &Tex,
    place: Place,
    edit: GridEdit,
) -> Result<(), String> {
    let edited = change_grid(tex, read, place, edit);
    // A line can end for Markdown and not for a comment.
    if edited.is_none() && tex.contains('\n') && tex.replace("\r\n", "").contains('\r') {
        return Ok(());
    }
    let Some((part, row, column)) = grid_around(read, place) else {
        return if edited.is_none() {
            Ok(())
        } else {
            Err("there is no grid".to_owned())
        };
    };
    let cells = cells_of(tex, read, part).ok_or("no cells")?;
    let Some((mut cells, (row, column))) = expected(cells, (row, column), edit) else {
        let ids = read.boxes().iter().flat_map(|within| &within.parts);
        let id = ids.copied().find(|id| id.index() == part);
        let id = id.ok_or("the grid is in no box")?;
        return if delete_part(tex, read, id) == edited {
            check_part(tex, read, id)
        } else {
            Err("not only the grid goes".to_owned())
        };
    };
    let edited = edited.ok_or("it is not made")?;
    let (after, now) = made(tex, &edited)?;
    let fail = |what: &str| Err(format!("{after:?}: {what}"));
    let range = read.parts()[part].range;
    if edited.made.range.start < range.start || range.end < edited.made.range.end {
        return fail("something beside the grid changed");
    }
    let is_kept = matches!(edit, RowAbove | RowBelow | ColumnLeft | ColumnRight);
    // One can end with the line break of the row beside it.
    let texts = |tex: &str| comments(tex).replace('\r', "");
    if is_kept && texts(tex) != texts(&after) {
        return fail("a comment changed");
    }
    if is_kept && !is_within(tex, &after) {
        return fail("something went");
    }
    let mut old: Vec<_> = lines_of_comments(tex);
    for comment in lines_of_comments(&after) {
        let Some(at) = old.iter().position(|old| *old == comment) else {
            return fail("a comment is not what it was");
        };
        old.swap_remove(at);
    }
    if blank_lines(&after) > blank_lines(tex) {
        return fail("a blank line would end the formula");
    }
    let new = cells_of(&after, &now, part).ok_or("no cells are left")?;
    // A last row can keep its line break, and is empty then.
    let has_more =
        edit == DeleteColumn && new.len() == cells.len() && cells.last() == Some(&Vec::new());
    if has_more {
        cells.last_mut().ok_or("no row")?.push(String::new());
    } else if cells.last().is_some_and(Vec::is_empty) {
        cells.pop();
    }
    if new != cells {
        return fail(&format!("{new:?}, not {cells:?}"));
    }
    let row = row.min(cells.len() - 1);
    let caret = (part, row, column.min(cells[row].len() - 1));
    let is_at_start = now.boxes()[edited.place.within.index()].range.start == edited.place.at;
    if grid_around(&now, edited.place) != Some(caret) || !is_at_start {
        return fail("the caret is somewhere else");
    }
    Ok(())
}

/// Some grids, with blanks, comments and line breaks between all of their pieces.
pub(super) fn grids(
    cell: impl Strategy<Value = String> + Clone + 'static,
) -> BoxedStrategy<String> {
    let blank = || {
        prop::sample::select(vec![
            "", "", " ", " ", "  ", "\t", "\n ", "\r\n", "\r", "\n\n", " % c\n ", "%c\n",
            " % d\r\n", "%c\n\n",
        ])
    };
    let gap = prop::sample::select(vec![
        "",
        "",
        "",
        "[2pt]",
        "%c\n[1em]",
        " % e\n[1em]",
        " [",
        "[ 1 pt ]",
    ]);
    let cell = prop_oneof![2 => cell, 1 => Just(String::new())];
    let cell = (blank(), cell, blank()).prop_map(|(before, cell, behind)| {
        let is_name = cell
            .trim_end_matches(|sign: char| sign.is_ascii_alphabetic())
            .ends_with('\\');
        let blank = if is_name { " " } else { "" };
        [before, &cell, blank, behind].concat()
    });
    let row = prop::collection::vec(cell, 1..4);
    let rows = prop::collection::vec((row, gap), 1..5);
    let name = prop::sample::select(vec![
        "matrix",
        "pmatrix",
        "Vmatrix",
        "smallmatrix",
        "cases",
        "aligned",
        "array",
    ]);
    let grid = (name, rows, any::<bool>()).prop_map(|(name, rows, has_break)| {
        let mut tex = format!(r"\begin{{{name}}}");
        if name == "array" {
            tex += "{l cr}";
        }
        let count = rows.len();
        for (index, (cells, gap)) in rows.into_iter().enumerate() {
            tex += &cells.join("&");
            if has_break || index + 1 < count {
                tex += r"\\";
                tex += gap;
            }
        }
        tex + &format!(r"\end{{{name}}}")
    });
    grid.boxed()
}
