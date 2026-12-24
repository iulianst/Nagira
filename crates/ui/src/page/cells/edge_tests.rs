//! Cells and tables that are not like most: images alone, short rows, a selection that comes back, HTML next to it.

use nagira_core::BlockId;
use nagira_markdown::edit::{BlockType, TableEdit};
use rune::{Key, Runtime};

use super::tests::{goes_back, open, shown, types};
use crate::State;
use crate::commands::Command;
use crate::page::commands::tests::{can_apply, run};
use crate::page::keys::tests::{press, press_with, shift};
use crate::page::tests::{assert_focused, page, rect_of, text};
use crate::page::{CellPlace, Where};
use crate::tests::helpers::{primary, settle};

fn column_of(rt: &Runtime<State>) -> usize {
    match page(rt).active.place {
        Where::Cell(CellPlace { column, .. }) => column,
        place => panic!("the caret is in {place:?}"),
    }
}

#[test]
fn a_cell_left_with_an_image_alone_keeps_the_caret() {
    let mut rt = open("| a¦ ![x](u) | b |\n|---|---|\n| c | d |");
    for _ in 0..4 {
        press(&mut rt, Key::Backspace);
        assert_eq!(column_of(&rt), 0);
        assert_focused(&rt, "in the cell");
    }
    assert_eq!(shown(&rt), "| ¦![x](u) | b |\n|---|---|\n| c | d |");
    types(&mut rt, "z|");
    assert!(text(&rt).contains("z\\|"), "{}", text(&rt));
    assert!(text(&rt).ends_with("| b |\n|---|---|\n| c | d |"));
}

#[test]
fn an_image_typed_in_a_cell_keeps_the_caret() {
    for source in [
        "| ¦ | b |\n|---|---|\n| c | d |",
        "| ¦ |\n|---|\n| c |",
        "| ¦ |\n|---|",
    ] {
        let mut rt = open(source);
        types(&mut rt, "![x](u)|");
        let after = source.replace('¦', "![x](u)\\|");
        assert_eq!(text(&rt), after);
        assert_focused(&rt, &after);
    }
}

#[test]
fn text_typed_after_a_table_in_a_new_quote_is_not_in_its_syntax() {
    let mut rt = open("| a¦ | b |\n|---|---|\n| c | d |");
    rt.key(primary('a'));
    settle(&mut rt);
    run(&mut rt, Command::Block(BlockType::Quote));
    press(&mut rt, Key::Escape);
    types(&mut rt, "z");
    let table = "> | a | b |\n> |---|---|\n> | c | d |";
    assert!(
        text(&rt).starts_with(&format!("{table}\n")),
        "{}",
        text(&rt)
    );
}

#[test]
fn a_table_in_a_quote_with_tabs_takes_text() {
    let mut rt = open(">\t| a¦ | b |\n>\t|---|---|\n>\t| c | d |\n");
    assert_focused(&rt, "in the table");
    types(&mut rt, "x");
    press(&mut rt, Key::Tab);
    types(&mut rt, "y");
    let after = ">\t| ax | by¦ |\n>\t|---|---|\n>\t| c | d |\n";
    assert_eq!(shown(&rt), after);
}

#[test]
fn a_command_in_a_short_row_goes_to_the_right_column() {
    for (source, moves, edit, column) in [
        ("|a|b|c|\n|-|-|-|\n|d¦|\n", 2, TableEdit::ColumnRight, 3),
        ("|a|b|c|\n|-|-|-|\n|d¦|\n", 2, TableEdit::ColumnLeft, 2),
        (
            "|a|b|c|\n|-|-|-|\n|x|y|z¦|\n|d|\n",
            0,
            TableEdit::DeleteRow,
            2,
        ),
    ] {
        let mut rt = open(source);
        for _ in 0..moves {
            press(&mut rt, Key::Right);
        }
        run(&mut rt, Command::Table(edit));
        assert_eq!(column_of(&rt), column, "{edit:?}");
        types(&mut rt, "n");
        assert_eq!(column_of(&rt), column, "{edit:?}, then text");
        assert_focused(&rt, "in the cell");
    }
}

#[test]
fn a_ticked_box_leaves_the_caret_in_its_cell() {
    let mut rt = open("- [ ] t\n\n  |a|b|c|\n  |-|-|-|\n  |d¦|\n");
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Right);
    let id: BlockId = page(&rt).ids[0];
    rt.update(move |s: &mut State, _| {
        s.on_page(|page, doc| page.toggle_box(doc, id));
    });
    assert!(text(&rt).starts_with("- [x] t"));
    assert_eq!(column_of(&rt), 2);
}

#[test]
fn a_letter_typed_and_deleted_before_html_below_a_table_changes_nothing() {
    let source = "| a | b |\n|---|---|\n| c | d¦ |\n<div>\n*x*\n</div>";
    let mut rt = open(source);
    press(&mut rt, Key::Right);
    types(&mut rt, "x");
    press(&mut rt, Key::Backspace);
    assert_eq!(text(&rt), source.replace('¦', ""));
}

#[test]
fn tab_adds_the_row_below_rows_of_images() {
    let mut rt = open("| a |\n|---|\n| b¦ |\n| ![x](u) |\n");
    press(&mut rt, Key::Tab);
    types(&mut rt, "n");
    assert_eq!(shown(&rt), "| a |\n|---|\n| b |\n| ![x](u) |\n| n¦ |\n");
}

#[test]
fn a_selection_that_took_the_table_comes_back_to_the_cell() {
    let source = "p\n\n| a¦ | b |\n|---|---|\n| c | d |\n\nq\n";
    for (out, back) in [(Key::Right, Key::Left), (Key::Down, Key::Up)] {
        let mut rt = open(source);
        press_with(&mut rt, out.clone(), shift());
        let whole = "p\n\n«| a | b |\n|---|---|\n| c | d |¦\n\nq\n";
        assert_eq!(shown(&rt), whole);
        press_with(&mut rt, back.clone(), shift());
        assert_eq!(shown(&rt), source, "{back:?}");
        press_with(&mut rt, out.clone(), shift());
        press_with(&mut rt, out, shift());
        assert_ne!(shown(&rt), whole);
        while shown(&rt) != whole {
            assert!(shown(&rt).starts_with("p\n\n«"), "{}", shown(&rt));
            press_with(&mut rt, back.clone(), shift());
        }
    }
    let mut rt = open("p\n\n| ¦a | b |\n|---|---|\n| c | d |\n\nq\n");
    press_with(&mut rt, Key::Left, shift());
    press_with(&mut rt, Key::Right, shift());
    assert_eq!(shown(&rt), "p\n\n| ¦a | b |\n|---|---|\n| c | d |\n\nq\n");
}

#[test]
fn backspace_in_the_line_below_a_table_goes_back_to_it() {
    for end in ["", "\n\nx\n"] {
        let source = format!("| a |\n|---|\n| b¦ |{end}");
        let mut rt = open(&source);
        press(&mut rt, Key::Enter);
        assert!(!matches!(page(&rt).active.place, Where::Cell(_)));
        press(&mut rt, Key::Backspace);
        assert_eq!(shown(&rt), source);
        assert_focused(&rt, "in the last cell");
    }
}

#[test]
fn a_new_row_starts_as_the_others_do() {
    for (source, after) in [
        (
            "-\t| a¦ |\n\t|---|\n\t| c |",
            "-\t| a |\n\t|---|\n\t|  |\n\t| c |",
        ),
        (
            ">\t| a¦ |\n>\t|---|\n>\t| c |",
            ">\t| a |\n>\t|---|\n>\t|  |\n>\t| c |",
        ),
    ] {
        let mut rt = open(source);
        run(&mut rt, Command::Table(TableEdit::RowBelow));
        assert_eq!(text(&rt), after);
        goes_back(&mut rt, source);
    }
}

#[test]
fn no_table_is_inserted_where_none_can_be() {
    for source in ["- [ ] ¦", "```\na¦", "- ```\n  a¦", "<!-- a¦\nb"] {
        let mut rt = open(source);
        assert!(!can_apply(&rt, Command::InsertTable), "{source:?}");
        run(&mut rt, Command::InsertTable);
        assert_eq!(text(&rt), source.replace('¦', ""));
    }
    let mut rt = open("- [ ] a¦");
    assert!(can_apply(&rt, Command::InsertTable));
    press(&mut rt, Key::Enter);
    run(&mut rt, Command::InsertTable);
    assert!(!text(&rt).contains("[ ] |"), "{}", text(&rt));
}

#[test]
fn an_image_alone_has_a_place_on_the_page_while_it_has_the_caret() {
    let mut rt = open("| ¦ | b |\n|---|---|");
    types(&mut rt, "![x](u)");
    let [_, _, w, h] = rect_of(&rt, &page(&rt).active_key());
    assert!(w > 1.0 && h > 1.0);
    press(&mut rt, Key::Right);
    assert_eq!(column_of(&rt), 1);
    press(&mut rt, Key::Left);
    assert_eq!(column_of(&rt), 1, "it is passed once the caret is out");
}
