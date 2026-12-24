//! Edits of tables: the cells are those the parser finds, and an edit of one leaves the others as they are.

use nagira_core::newline::dominant;
use nagira_core::{ByteRange, Replacement};
use nagira_markdown::edit::{CellSpot, Format, Kept, Spot, TableEdit, change_table};
use nagira_markdown::{CellText, Grid, PieceKind, Split, split};
use proptest::prelude::*;
use rune_markdown::{Event, Options, Parser, Tag};

const CELLS: [&str; 24] = [
    "a", "é b", "", " ", "**x** y", "`c`", "a\\|b", "`c\\|d`", "\\\\", "\\", "- a", "# a", "1. a",
    "> a", "---", ":-", "[a](b)", "~~~", "```", "<b>", "a\\", "*", "[ ] a", "=",
];
const TYPED: [&str; 14] = [
    "a", " ", "|", "\\", "*", "`", "-", "#", ">", "a|b", "x\ny", "\t", "[", "é",
];
const EDITS: [TableEdit; 6] = [
    TableEdit::RowAbove,
    TableEdit::RowBelow,
    TableEdit::ColumnLeft,
    TableEdit::ColumnRight,
    TableEdit::DeleteRow,
    TableEdit::DeleteColumn,
];

/// The lines of a table, some of them without a `|` at an end, or with a cell more or less.
fn table() -> impl Strategy<Value = String> {
    let columns = 1..4_usize;
    let cells = prop::collection::vec(prop::sample::select(CELLS.to_vec()), 20);
    let shapes =
        prop::collection::vec((any::<bool>(), any::<bool>(), any::<bool>(), 0..5_usize), 5);
    let prefix = prop::sample::select(vec![
        ("", ""),
        ("> ", "> "),
        ("- ", "  "),
        ("> 1. ", ">    "),
    ]);
    let ending = prop::sample::select(vec!["\n", "\r\n", "\r"]);
    let around = prop::sample::select(vec![("", ""), ("x\n\n", "\n\ny"), ("", "\n")]);
    (columns, 0..4_usize, cells, shapes, prefix, ending, around).prop_map(
        |(columns, rows, cells, shapes, (first, rest), ending, (above, below))| {
            let mut cells = cells.into_iter();
            let mut lines = Vec::new();
            for (row, (lead, trail, spaces, count)) in shapes.into_iter().take(rows + 2).enumerate()
            {
                let count = if row < 2 || count == 4 {
                    columns
                } else {
                    count.max(1)
                };
                let gap = if spaces { " " } else { "" };
                let texts: Vec<_> = (0..count)
                    .map(|_| {
                        if row == 1 {
                            "--"
                        } else {
                            cells.next().unwrap_or("a")
                        }
                    })
                    .map(|text| format!("{gap}{text}{gap}"))
                    .collect();
                let is_open = |is_open: bool| if is_open { "" } else { "|" };
                lines.push([is_open(lead), &texts.join("|"), is_open(trail)].concat());
            }
            // Spaces after the marker of an item would put the other lines outside of it.
            let indent = lines[0].len() - lines[0].trim_start().len();
            lines[0].drain(..indent);
            let between = ["\n", rest].concat();
            [above, first, &lines.join(&between), below]
                .concat()
                .replace('\n', ending)
        },
    )
}

/// What the cells of a grid hold.
fn texts<'a>(text: &'a str, grid: &Grid) -> Vec<Vec<&'a str>> {
    let holds = |row, column| {
        let content = grid.cell(row, column).expect("a cell").content;
        &text[content.start as usize..content.end as usize]
    };
    let rows = (0..grid.rows()).map(|row| {
        (0..grid.columns())
            .map(|column| holds(row, column))
            .collect()
    });
    rows.collect()
}

/// The same from the parser, for a table by itself.
fn parsed(text: &str) -> Vec<Vec<&str>> {
    let mut rows = Vec::new();
    for (event, range) in Parser::new_ext(text, Options::ENABLE_TABLES).into_offset_iter() {
        match event {
            Event::Start(Tag::TableHead | Tag::TableRow) => rows.push(Vec::new()),
            Event::Start(Tag::TableCell) => {
                let row = rows.last_mut().expect("a row");
                row.push(text[range].trim_matches([' ', '\t']));
            }
            _ => {}
        }
    }
    rows
}

/// The first table of `text`.
fn first(split: &Split) -> Option<usize> {
    let is_table = |piece: &nagira_markdown::Piece| piece.kind == PieceKind::Table;
    split.pieces.iter().position(is_table)
}

/// The table that is piece `piece` after `made`.
fn after(text: &str, made: &Replacement, piece: usize) -> Result<(String, Grid), TestCaseError> {
    let new = made.apply(text).expect("it fits");
    let split = split(&new);
    let grid = split
        .pieces
        .get(piece)
        .and_then(|piece| Grid::of(&new, piece));
    let grid =
        grid.ok_or_else(|| TestCaseError::fail(format!("no table in {new:?} from {text:?}")))?;
    Ok((new, grid))
}

/// Whether nothing but the lines of the table changed.
fn is_around(text: &str, new: &str, range: ByteRange) -> bool {
    new.starts_with(&text[..range.start as usize]) && new.ends_with(&text[range.end as usize..])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn the_cells_are_those_of_the_parser(text in table()) {
        let split = split(&text);
        for piece in &split.pieces {
            let Some(grid) = Grid::of(&text, piece) else { continue };
            // The line break keeps dashes from being front matter.
            let alone = ["\n", &piece.unprefixed(&text)].concat();
            let parsed = parsed(&alone);
            // Below a table `<b>` can be the header of the next one, but by itself it is HTML.
            if !(parsed.is_empty() && alone.starts_with("\n<b>")) {
                prop_assert_eq!(texts(&text, &grid), parsed, "{:?}", text);
            }
        }
    }

    #[test]
    fn an_edit_of_a_cell_changes_no_other(
        text in table(),
        (row, column, from, to) in (0..5_usize, 0..4_usize, 0..9_usize, 0..9_usize),
        new in prop::sample::select(TYPED.to_vec()),
        act in 0..3_usize,
    ) {
        let split = split(&text);
        let Some(piece) = first(&split) else { return Ok(()) };
        let at = Spot { text: &text, ending: dominant(&text), split: &split, piece };
        let grid = Grid::of(&text, &split.pieces[piece]).expect("a table");
        let (row, column) = (row % grid.rows(), column % grid.columns());
        let cell = grid.cell(row, column).expect("a cell");
        let inner = CellText::new(&text, cell.content);
        let place = |at: usize| inner.outer(inner.text.floor_char_boundary(at.min(inner.text.len())) as u32);
        let range = ByteRange::new(place(from.min(to)), place(from.max(to)));
        let spot = CellSpot::new(at, &grid, cell);
        let edited = match act {
            0 => spot.insert(range, new, &Kept::default()),
            1 if !range.is_empty() => spot.delete(range, &Kept::default()),
            _ => spot.set_format(range, Format::Strong).map(|shifted| shifted.edited),
        };
        let Some(edited) = edited else { return Ok(()) };
        let (after, now) = after(&text, &edited.made, piece)?;
        let mut expected = texts(&text, &grid);
        let is = texts(&after, &now);
        prop_assert_eq!((now.rows(), now.columns()), (grid.rows(), grid.columns()));
        expected[row][column] = is[row][column];
        prop_assert_eq!(&is, &expected, "{:?} became {:?}", text, after);
        prop_assert!(is_around(&text, &after, split.pieces[piece].content));
        let caret = now.cell_at(edited.caret).map(|cell| (cell.row, cell.column));
        prop_assert_eq!(caret, Some((row, column)), "{:?} became {:?} at {}", text, after, edited.caret);
        if act == 0 && new == "a" {
            prop_assert!(after[..edited.caret as usize].trim_end_matches(['*', '`']).ends_with('a'));
        }
    }

    #[test]
    fn rows_and_columns_come_and_go_alone(
        text in table(),
        (row, column) in (0..5_usize, 0..4_usize),
        edit in prop::sample::select(EDITS.to_vec()),
    ) {
        let split = split(&text);
        let Some(piece) = first(&split) else { return Ok(()) };
        let at = Spot { text: &text, ending: dominant(&text), split: &split, piece };
        let grid = Grid::of(&text, &split.pieces[piece]).expect("a table");
        let (row, column) = (row % grid.rows(), column % grid.columns());
        let cell = grid.cell(row, column).expect("a cell");
        let edited = change_table(at, &grid, cell, edit);
        prop_assert_eq!(edited.is_some(), edit.can_apply(&grid, cell), "{:?} in {:?}", edit, text);
        let Some(edited) = edited.map(|changed| changed.edited) else { return Ok(()) };
        let (after, now) = after(&text, &edited.made, piece)?;
        let mut expected = texts(&text, &grid);
        let blank = vec![""; grid.columns()];
        match edit {
            TableEdit::RowAbove => expected.insert(row, blank),
            TableEdit::RowBelow => expected.insert(row + 1, blank),
            TableEdit::DeleteRow => { expected.remove(row); }
            TableEdit::ColumnLeft => expected.iter_mut().for_each(|row| row.insert(column, "")),
            TableEdit::ColumnRight => expected.iter_mut().for_each(|row| row.insert(column + 1, "")),
            TableEdit::DeleteColumn => expected.iter_mut().for_each(|row| { row.remove(column); }),
        }
        let is = texts(&after, &now);
        // A cell that a row has too many can come into view when a column goes.
        for (is, expected) in is.iter().zip(&expected) {
            let is_last = |column: usize| edit == TableEdit::DeleteColumn && column + 1 == expected.len();
            for (column, (is, expected)) in is.iter().zip(expected).enumerate() {
                prop_assert!(is == expected || is_last(column), "{:?} became {:?}", text, after);
            }
        }
        prop_assert_eq!((is.len(), is[0].len()), (expected.len(), expected[0].len()));
        prop_assert!(is_around(&text, &after, split.pieces[piece].content));
        prop_assert!(now.cell_at(edited.caret).is_some());
    }
}
