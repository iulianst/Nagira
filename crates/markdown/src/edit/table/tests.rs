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
            ("|a|b^|\n|-|-|\n|c|d|", "|a|b|\n|-|-|\n||^|\n|c|d|"),
            ("a | b^\n--|--", "a | b\n--|--\n|  | ^ |"),
            ("--^\n|-|\n|b|", "--\n|-|\n|^|\n|b|"),
            ("|a|b|\n|-|-|\n|c^|d|", "|a|b|\n|-|-|\n|c|d|\n|^||"),
            ("|a^|\r\n|-|\r\n\r\nx", "|a|\r\n|-|\r\n|^|\r\n\r\nx"),
            ("> - |a^|\n>   |-|\n", "> - |a|\n>   |-|\n>   |^|\n"),
            // By itself, the header would be an item.
            ("[r]: u\n2. a^|b\n-|-", "[r]: u\n2. a|b\n-|-\n|^||"),
        ],
    );
    check(
        TableEdit::RowAbove,
        &[("| a |\n|-|\n|b^|\n", "| a |\n|-|\n| ^ |\n|b|\n")],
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
            // Each other line keeps its own line break.
            ("|a|\n|-|\r\n|b^|\n|c|\r\n", "|a|\n|-|\r\n|^c|\r\n"),
            ("> |a|\n> |-|\r\n>  |b^|\n>|c|\n", "> |a|\n> |-|\r\n>|^c|\n"),
            ("|a|\n|-|\r\n|b^|\n", "|^a|\n|-|\r\n"),
            ("> |a|\n> |-|\r\n> |b^|\n>\n> x", "> |^a|\n> |-|\r\n>\n> x"),
        ],
    );
    assert_eq!(after("|a^|\n|-|\n|b|", TableEdit::DeleteRow), None);
}

#[test]
fn columns_come_beside_the_cell() {
    check(
        TableEdit::ColumnLeft,
        &[
            ("|a^|b|\n|-|-|\n|c|d|", "|^|a|b|\n|-|-|-|\n||c|d|"),
            ("|a|b^|\n|-|:-|\n|c|", "|a|^|b|\n|-|-|:-|\n|c|"),
            ("a^ | b\n--|--\nc | d", "| ^ | a | b\n|--|--|--\n|  | c | d"),
        ],
    );
    check(
        TableEdit::ColumnRight,
        &[
            ("|a|b^|\n|-|-|\n|c|d|e|", "|a|b|^|\n|-|-|-|\n|c|d||e|"),
            ("a | b^\n--|--\nc", "a | b | ^ |\n--|--|--|\nc"),
            ("- |a^|\r\n  |-|\r\n", "- |a|^|\r\n  |-|-|\r\n"),
        ],
    );
}

#[test]
fn a_new_column_looks_like_the_others() {
    check(
        TableEdit::ColumnRight,
        &[
            (
                "| a^ | b |\n| - | :----- |\n| c | d |",
                "| a | ^ | b |\n| - | --- | :----- |\n| c |  | d |",
            ),
            ("a|b^\n-|:-:\nc|d", "a|b|^|\n-|:-:|-|\nc|d||"),
            // Without the space, the `|` would be text.
            ("a|b^\n-|-\nc|d\\", "a|b|^|\n-|-|-|\nc|d\\ ||"),
        ],
    );
}

#[test]
fn a_table_has_no_more_columns_than_are_read() {
    let wide = |columns| {
        let row = |cell: &str| [&cell.repeat(columns), "|\n"].concat();
        [&row("|a"), &*row("|-")].concat().replacen('a', "a^", 1)
    };
    for edit in [TableEdit::ColumnLeft, TableEdit::ColumnRight] {
        let made = after(&wide(MAX_COLUMNS - 1), edit).expect("it has room");
        assert_eq!(
            split(&made.replace('^', "")).pieces[0].kind,
            PieceKind::Table
        );
        assert_eq!(
            split(&wide(MAX_COLUMNS).replace('^', "")).pieces[0].kind,
            PieceKind::Table
        );
        assert_eq!(after(&wide(MAX_COLUMNS), edit), None);
    }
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
            // `- |` would be the dashes of a table with the header `x`.
            ("x\n- ||a^\n  |-|-|", "x\n- | ^|\n  |-|"),
            // `- -- ` would be a line across the page.
            ("- -- | a^\n  |-|-|", "- | ^--  |\n  |-|"),
            // `(b)` would be the title of the definition.
            ("[r]: u\na^|(b)\n-|-", "[r]: u\n| ^(b) |\n| - |"),
        ],
    );
    assert_eq!(after("|a^|\n|-|", TableEdit::DeleteColumn), None);
}
