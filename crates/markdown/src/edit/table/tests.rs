use nagira_core::newline::dominant;

use super::*;
use crate::split;

/// What `edit` makes at the cell with the caret, `^`.
fn after(source: &str, edit: TableEdit) -> Option<String> {
    let at = source.find('^').expect("a caret") as u32;
    let text = source.replace('^', "");
    let split = split(&text);
    let ending = dominant(&text);
    let table = Spot::find(&text, ending, &split, at).expect("a piece");
    let grid = Grid::of(&text, table.piece()).expect("a table");
    let cell = grid.cell_at(at).expect("a cell");
    let edited = change_table(table, &grid, cell, edit)?.edited;
    let mut new = edited.made.apply(&text).expect("it fits");
    new.insert(edited.caret as usize, '^');
    Some(new)
}

fn check(edit: TableEdit, cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        assert_eq!(
            after(source, edit).as_deref(),
            Some(*expected),
            "{source:?}"
        );
    }
}

#[test]
fn a_new_table_is_one() {
    let split = split(NEW_TABLE);
    let grid = Grid::of(NEW_TABLE, &split.pieces[0]).expect("a table");
    assert_eq!((split.pieces.len(), grid.rows(), grid.columns()), (1, 3, 3));
}

#[test]
fn rows_come_beside_the_cell() {
    check(
        TableEdit::RowBelow,
        &[
            ("|a|b^|\n|-|-|\n|c|d|", "|a|b|\n|-|-|\n|  | ^ |\n|c|d|"),
            ("|a|b|\n|-|-|\n|c^|d|", "|a|b|\n|-|-|\n|c|d|\n| ^ |  |"),
            ("|a^|\r\n|-|\r\n\r\nx", "|a|\r\n|-|\r\n| ^ |\r\n\r\nx"),
            ("> - |a^|\n>   |-|\n", "> - |a|\n>   |-|\n>   | ^ |\n"),
        ],
    );
    check(
        TableEdit::RowAbove,
        &[("|a|\n|-|\n|b^|\n", "|a|\n|-|\n| ^ |\n|b|\n")],
    );
    assert_eq!(after("|a^|\n|-|", TableEdit::RowAbove), None);
}

#[test]
fn rows_go() {
    check(
        TableEdit::DeleteRow,
        &[
            ("|a|\n|-|\n|b^|\n|c|\n", "|a|\n|-|\n|^c|\n"),
            ("|a|\n|-|\n|b|\n|c^|", "|a|\n|-|\n|^b|"),
            ("|a|\n|-|\n|b^|\n\nx", "|^a|\n|-|\n\nx"),
        ],
    );
    assert_eq!(after("|a^|\n|-|\n|b|", TableEdit::DeleteRow), None);
}

#[test]
fn columns_come_beside_the_cell() {
    check(
        TableEdit::ColumnLeft,
        &[
            ("|a^|b|\n|-|-|\n|c|d|", "| ^ |a|b|\n| --- |-|-|\n|  |c|d|"),
            ("|a|b^|\n|-|:-|\n|c|", "|a| ^ |b|\n|-| --- |:-|\n|c|  |"),
            (
                "a^ | b\n--|--\nc | d",
                "| ^ | a | b\n| --- | --|--\n|  | c | d",
            ),
        ],
    );
    check(
        TableEdit::ColumnRight,
        &[
            (
                "|a|b^|\n|-|-|\n|c|d|e|",
                "|a|b| ^ |\n|-|-| --- |\n|c|d|  |e|",
            ),
            ("a | b^\n--|--\nc", "a | b | ^ |\n--|-- | --- |\nc"),
            ("- |a^|\r\n  |-|\r\n", "- |a| ^ |\r\n  |-| --- |\r\n"),
        ],
    );
}

#[test]
fn columns_go() {
    check(
        TableEdit::DeleteColumn,
        &[
            ("|a^|b|\n|-|-|\n|c|d|", "|^b|\n|-|\n|d|"),
            ("|a|b^|\n|-|-|\n|c|", "|^a|\n|-|\n|c|"),
            ("a | b^\n--|--\nc | d", "| ^a  |\n| -- |\nc "),
            ("|a^|b|\n|-|-|\n|c|", "|^b|\n|-|\n|  |"),
            ("a^ | b | c\n-|-|-\nd |  | e", "^b | c\n-|-\n| | e |"),
        ],
    );
    assert_eq!(after("|a^|\n|-|", TableEdit::DeleteColumn), None);
}
