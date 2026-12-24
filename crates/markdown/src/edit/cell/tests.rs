use nagira_core::newline::{LineEnding, dominant};

use super::*;
use crate::split;

/// What `edit` makes of the cell with the caret, `^`, or with the text between two of them selected.
fn after(
    source: &str,
    edit: impl FnOnce(&CellSpot<'_>, ByteRange) -> Option<(Replacement, ByteRange)>,
) -> Option<String> {
    let start = source.find('^').expect("a caret");
    let text = source.replacen('^', "", 1);
    let end = text.find('^').unwrap_or(start);
    let text = text.replace('^', "");
    let split = split(&text);
    let ending = dominant(&text);
    let table = Spot::find(&text, ending, &split, start as u32).expect("a piece");
    let grid = Grid::of(&text, table.piece()).expect("a table");
    let cell = grid.cell_at(end as u32).expect("a cell");
    let range = ByteRange::new(start as u32, end as u32);
    let (made, range) = edit(&CellSpot::new(table, &grid, cell), range)?;
    let mut new = made.apply(&text).expect("it fits");
    new.insert(range.end as usize, '^');
    if !range.is_empty() {
        new.insert(range.start as usize, '^');
    }
    Some(new)
}

fn caret(edited: Edited) -> (Replacement, ByteRange) {
    (edited.made, ByteRange::new(edited.caret, edited.caret))
}

fn typed(source: &str, new: &str) -> Option<String> {
    after(source, |cell, range| {
        cell.insert(range, new, &Kept::default()).map(caret)
    })
}

fn deleted(source: &str) -> Option<String> {
    after(source, |cell, range| {
        cell.delete(range, &Kept::default()).map(caret)
    })
}

fn formatted(source: &str, format: Format) -> Option<String> {
    after(source, |cell, range| {
        let Shifted { edited, range } = cell.set_format(range, format)?;
        Some((edited.made, range))
    })
}

#[test]
fn text_goes_in_its_cell_only() {
    for (source, new, expected) in [
        ("| a^ | b |\n|--|--|", "x", "| ax^ | b |\n|--|--|"),
        ("| ^ | b |\n|--|--|", "x", "| x^ | b |\n|--|--|"),
        ("| ^ |\n|--|", "x", "| x^ |\n|--|"),
        ("|^|\n|--|\n|a|", "x", "|x^|\n|--|\n|a|"),
        ("| **a^** |\n|--|", "x", "| **ax^** |\n|--|"),
        ("| a^ |\n|--|", " ", "| a ^ |\n|--|"),
        ("| a ^ |\n|--|", "b", "| a b^ |\n|--|"),
        (
            "|a|b|\r\n|-|-|\r\n|c^|d|\r\n",
            "é",
            "|a|b|\r\n|-|-|\r\n|cé^|d|\r\n",
        ),
        (
            "> - |a|\n>   |-|\n>   |b^|",
            "x",
            "> - |a|\n>   |-|\n>   |bx^|",
        ),
        ("a | b\n--|--\nc^ | d", "x", "a | b\n--|--\ncx^ | d"),
    ] {
        assert_eq!(typed(source, new).as_deref(), Some(expected), "{source:?}");
    }
    assert_eq!(typed("| ^ |\n|--|", " "), None);
}

#[test]
fn a_pipe_stays_in_the_cell() {
    for (source, new, expected) in [
        ("| a^ |\n|--|", "|", "| a\\|^ |\n|--|"),
        ("| `a^b` |\n|--|", "|", "| `a\\|^b` |\n|--|"),
        ("| a^ |\n|--|", "x|y", "| ax\\|y^ |\n|--|"),
        ("| a\\|^b |\n|--|", "c", "| a\\|c^b |\n|--|"),
        ("|a^|\n|-|", "\\", "|a\\^ |\n|-|"),
    ] {
        assert_eq!(typed(source, new).as_deref(), Some(expected), "{source:?}");
    }
    assert_eq!(
        deleted("| a^\\|^b |\n|--|").as_deref(),
        Some("| a^b |\n|--|")
    );
}

#[test]
fn pasted_lines_become_one() {
    let source = "| a^ |\n|--|";
    let expected = Some("| ax y z^ |\n|--|".to_owned());
    assert_eq!(typed(source, "x\r\n  y\n\nz\n"), expected);
}

#[test]
fn a_cell_that_the_row_lacks_is_added() {
    let head = "|a|b|c|\n|-|-|-|\n";
    for (row, column, expected) in [
        ("| x |", 1, "| x | n^ |"),
        ("| x |", 2, "| x | | n^ |"),
        ("x", 1, "x | n^ |"),
        ("| x", 2, "| x | | n^ |"),
    ] {
        let text = [head, row].concat();
        let split = split(&text);
        let table = Spot::find(&text, LineEnding::Lf, &split, 0).expect("a piece");
        let grid = Grid::of(&text, table.piece()).expect("a table");
        let cell = grid.cell(1, column).expect("a cell");
        let spot = CellSpot::new(table, &grid, cell);
        let edited = spot
            .insert(cell.content, "n", &Kept::default())
            .expect("an edit");
        let mut new = edited.made.apply(&text).expect("it fits");
        new.insert(edited.caret as usize, '^');
        assert_eq!(new, [head, expected].concat());
        assert_eq!(spot.delete(cell.content, &Kept::default()), None);
    }
}

#[test]
fn a_row_that_would_be_another_block_gets_pipes() {
    for (source, expected) in [
        ("a | b\n--|--\n^c^ | d", "a | b\n--|--\n| ^ | d |"),
        ("a | b\n--|--\nc | ^d^", "a | b\n--|--\n| c | ^ |"),
        ("^a^ | b\n--|--", "| ^ | b |\n--|--"),
    ] {
        assert_eq!(deleted(source).as_deref(), Some(expected), "{source:?}");
    }
    let item = typed("a | b\n--|--\n-^c | d", " ");
    assert_eq!(item.as_deref(), Some("a | b\n--|--\n| - ^c | d |"));
}

#[test]
fn all_text_of_a_cell_can_go() {
    assert_eq!(
        deleted("| ^a^ | b |\n|--|--|").as_deref(),
        Some("| ^ | b |\n|--|--|")
    );
    assert_eq!(deleted("| **^a^** |\n|--|").as_deref(), Some("| ^ |\n|--|"));
}

#[test]
fn a_cell_takes_formats_and_links() {
    let bold = |source| formatted(source, Format::Strong);
    assert_eq!(
        bold("| ^a^ b |\n|--|").as_deref(),
        Some("| **^a^** b |\n|--|")
    );
    assert_eq!(
        bold("| **^a^** b |\n|--|").as_deref(),
        Some("| ^a^ b |\n|--|")
    );
    let nearby = bold("__x__\n\n| ^a^ b |\n|--|");
    assert_eq!(nearby.as_deref(), Some("__x__\n\n| __^a^__ b |\n|--|"));
    let code = formatted("| ^a\\|b^ |\n|--|", Format::Code);
    assert_eq!(code.as_deref(), Some("| `^a\\|b^` |\n|--|"));
    for (source, expected) in [
        ("| ^a^ |\n|--|", "| [^l^](u) |\n|--|"),
        ("| ^ |\n|--|", "| [l^](u) |\n|--|"),
    ] {
        let linked = after(source, |cell, range| {
            let Shifted { edited, range } = cell.set_link(range, "l", "u")?;
            Some((edited.made, range))
        });
        assert_eq!(linked.as_deref(), Some(expected), "{source:?}");
    }
}
