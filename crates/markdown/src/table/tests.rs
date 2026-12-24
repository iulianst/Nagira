use super::*;
use crate::split;

fn grid(text: &str) -> Grid {
    let split = split(text);
    let table = split.pieces.iter().find_map(|piece| Grid::of(text, piece));
    table.expect("a table")
}

fn texts(text: &str) -> Vec<Vec<&str>> {
    let grid = grid(text);
    let row = |row| {
        let cells = (0..grid.columns()).filter_map(|column| grid.cell(row, column));
        let texts = cells.map(|cell| &text[cell.content.start as usize..cell.content.end as usize]);
        texts.collect()
    };
    (0..grid.rows()).map(row).collect()
}

#[test]
fn the_cells_are_where_their_text_is() {
    for (text, expected) in [
        ("| a | b |\n|---|---|\n| c | d |", [["a", "b"], ["c", "d"]]),
        ("a | b\n--|--\nc|d  ", [["a", "b"], ["c", "d"]]),
        ("> | a | b\n> |-|-\n> c | d |", [["a", "b"], ["c", "d"]]),
        (
            "- | a | b |\r\n  |-|-|\r\n  |c\t||",
            [["a", "b"], ["c", ""]],
        ),
        ("|a|b|\n|-|-|\n|c|", [["a", "b"], ["c", ""]]),
        ("|a|b|\n|-|-|\n|c|d|e|", [["a", "b"], ["c", "d"]]),
    ] {
        assert_eq!(texts(text), expected, "{text:?}");
    }
    let escaped = "| a\\|b | `c\\|d` |\n|-|-|\n| e\\\\| f |";
    assert_eq!(texts(escaped), [["a\\|b", "`c\\|d`"], ["e\\\\| f", ""]]);
}

#[test]
fn the_caret_is_in_the_cell_around_it() {
    let text = "| ab |  |\n|---|---|\n| c   |";
    let grid = grid(text);
    let found = |at: u32| grid.cell_at(at).map(|cell| (cell.row, cell.column));
    assert_eq!(found(0), None);
    assert_eq!(found(1), Some((0, 0)));
    assert_eq!(found(5), Some((0, 0)));
    assert_eq!(found(6), Some((0, 1)));
    assert_eq!(found(12), None);
    let last = text.len() as u32;
    assert_eq!(found(last - 1), Some((1, 0)));
    assert_eq!(found(last), Some((1, 1)));
}

#[test]
fn a_space_before_the_caret_is_text() {
    let text = "| a   |\n|---|";
    let content = |at| grid(text).cell_at(at).expect("a cell").content;
    assert_eq!(content(2), ByteRange::new(2, 3));
    assert_eq!(content(4), ByteRange::new(2, 4));
}

#[test]
fn a_place_in_a_cell_and_in_the_document_match() {
    let text = "x a\\|é|";
    let cell = CellText::new(text, ByteRange::new(2, 7));
    assert_eq!(cell.text, "a|é");
    for (inner, outer) in [(0, 2), (1, 3), (2, 5), (4, 7)] {
        assert_eq!((cell.outer(inner), cell.inner(outer)), (outer, inner));
    }
    assert_eq!(cell.inner(4), 1);
}
