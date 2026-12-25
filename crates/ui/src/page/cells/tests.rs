use rune::{Key, KeyEvent, Mods, Runtime};

use crate::State;
use crate::page::draw::Target;
use crate::page::keys::tests::{press, press_with, shift};
use crate::page::mouse::tests::clicks;
use crate::page::tests::{assert_focused, click_at, field_rect, open_at, page, rect_of, text};
use crate::page::{CellPlace, Selected, Where};
use crate::tests::helpers::{primary, settle};

const TABLE: &str = "one\n\n| a | b |\n|---|---|\n| c | d |\n\ntwo\n";

/// The page of `text`, with the caret at `¦`.
pub(in crate::page) fn open(text: &str) -> Runtime<State> {
    let caret = text.find('¦').expect("a caret");
    open_at(&text.replacen('¦', "", 1), caret as u32)
}

/// The text with `¦` at the caret, and `«` where a selection was started.
pub(in crate::page) fn shown(rt: &Runtime<State>) -> String {
    let Selected { anchor, caret } = page(rt).ends();
    let mut shown = text(rt).to_owned();
    let mut marks = [(caret, '¦'), (anchor, '«')];
    marks.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    for (at, mark) in marks {
        if mark == '¦' || anchor != caret {
            shown.insert(at as usize, mark);
        }
    }
    shown
}

/// Presses keys, and checks the document, the caret and the focus after each.
fn goes(before: &str, steps: &[(Key, &str)]) {
    let mut rt = open(before);
    for (key, after) in steps {
        press(&mut rt, key.clone());
        assert_eq!(shown(&rt), *after, "{key:?} from {before:?}");
        assert_focused(&rt, after);
    }
}

pub(in crate::page) fn types(rt: &mut Runtime<State>, typed: &str) {
    for character in typed.chars() {
        press(rt, Key::Text(character.to_string()));
    }
}

pub(super) fn cell_rect(rt: &Runtime<State>, [piece, row, column]: [usize; 3]) -> [f32; 4] {
    let place = CellPlace { piece, row, column };
    let target: Target = place.target(page(rt).ids[piece]);
    rect_of(rt, &target.key())
}

#[test]
fn a_click_puts_the_caret_in_the_cell() {
    let mut rt = open_at(TABLE, 0);
    for (at, after) in [
        ([1, 1, 1], "d¦ |\n"),
        ([1, 0, 0], "| a¦"),
        ([1, 1, 0], "| c¦"),
    ] {
        let [x, y, w, h] = cell_rect(&rt, at);
        click_at(&mut rt, x + w - 1.0, y + h / 2.0);
        assert!(shown(&rt).contains(after), "{at:?}: {}", shown(&rt));
        assert_focused(&rt, after);
        rt.frame(1.0);
    }
}

#[test]
fn an_empty_and_a_missing_cell_take_a_click() {
    let mut rt = open_at("|a|b|c|\n|-|-|-|\n|d|\n||e|\n", 0);
    let [x, y, w, h] = cell_rect(&rt, [0, 1, 2]);
    click_at(&mut rt, x + w / 2.0, y + h / 2.0);
    let expected = CellPlace {
        piece: 0,
        row: 1,
        column: 2,
    };
    assert_eq!(page(&rt).active.place, Where::Cell(expected));
    types(&mut rt, "x");
    assert_eq!(shown(&rt), "|a|b|c|\n|-|-|-|\n|d||x¦|\n||e|\n");
}

#[test]
fn text_is_typed_in_a_cell() {
    for (before, typed, after) in [
        ("| a¦ | b |\n|---|---|", "bc", "| abc¦ | b |\n|---|---|"),
        ("| a¦ | b |\n|---|---|", " x", "| a x¦ | b |\n|---|---|"),
        ("| a¦ | b |\n|---|---|", "|x", "| a\\|x¦ | b |\n|---|---|"),
        ("|¦  | b |\n|---|---|", "x", "| x¦ | b |\n|---|---|"),
        (
            "| **a¦** | b |\n|---|---|",
            "x",
            "| **ax¦** | b |\n|---|---|",
        ),
    ] {
        let mut rt = open(before);
        types(&mut rt, typed);
        assert_eq!(shown(&rt), after);
        assert_focused(&rt, after);
    }
}

#[test]
fn letters_are_deleted_in_a_cell_and_its_ends_hold() {
    goes(
        "| ab¦ | b |\n|---|---|",
        &[
            (Key::Backspace, "| a¦ | b |\n|---|---|"),
            (Key::Delete, "| a¦ | b |\n|---|---|"),
        ],
    );
    goes(
        "a\n\n| ¦b |\n|---|",
        &[(Key::Backspace, "a\n\n| ¦b |\n|---|")],
    );
}

#[test]
fn tab_goes_from_cell_to_cell_and_adds_a_row() {
    goes(
        "| ¦a | b |\n|---|---|\n| c | d |\n\nx\n",
        &[
            (Key::Tab, "| a | b¦ |\n|---|---|\n| c | d |\n\nx\n"),
            (Key::Tab, "| a | b |\n|---|---|\n| c¦ | d |\n\nx\n"),
            (Key::Tab, "| a | b |\n|---|---|\n| c | d¦ |\n\nx\n"),
        ],
    );
    let mut rt = open("| a | b |\n|---|---|\n| c | d¦ |\n\nx\n");
    press(&mut rt, Key::Tab);
    types(&mut rt, "e");
    assert_eq!(
        shown(&rt),
        "| a | b |\n|---|---|\n| c | d |\n| e¦ |  |\n\nx\n"
    );
    let mut rt = open("| a | b |\n|---|---|\n| ¦c | d |\n");
    for after in ["b¦", "a¦", "a¦"] {
        press_with(&mut rt, Key::Tab, shift());
        assert!(shown(&rt).contains(after), "{}", shown(&rt));
    }
}

#[test]
fn enter_goes_down_and_out_of_the_table() {
    let mut rt = open("| a¦ |\n|---|\n| c |\n\nx\n");
    press(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), "| a |\n|---|\n| c¦ |\n\nx\n");
    press(&mut rt, Key::Enter);
    assert_eq!(page(&rt).active.place, Where::Below(0));
    types(&mut rt, "y");
    assert_eq!(shown(&rt), "| a |\n|---|\n| c |\n\ny¦\n\nx\n");
    let mut rt = open("| a¦ |\n|---|\n| c |\n");
    press_with(&mut rt, Key::Enter, shift());
    assert_eq!(shown(&rt), "| a¦ |\n|---|\n| c |\n", "a cell has one line");
}

#[test]
fn left_and_right_go_through_the_cells() {
    let steps = [
        "¦one", "one¦", "| ¦a", "a¦ |", "¦b", "b¦", "¦c", "c¦", "¦d", "d¦", "¦two", "two¦",
    ];
    let mut rt = open_at(TABLE, 0);
    let mut seen = vec![shown(&rt)];
    for _ in 0..15 {
        press(&mut rt, Key::Right);
        assert_focused(&rt, "after Right");
        seen.push(shown(&rt));
    }
    let mut left = seen.iter();
    for step in steps {
        assert!(left.any(|shown| shown.contains(step)), "{step} in {seen:?}");
    }
    let count = seen.len();
    for expected in seen[..count - 1].iter().rev() {
        press(&mut rt, Key::Left);
        assert_eq!(shown(&rt), *expected);
    }
}

#[test]
fn up_and_down_keep_the_column_of_the_table() {
    let source = "a long line of text above\n\n| aaaa | bbbb |\n|---|---|\n| c | dddd |\n\nanother long line below\n";
    let mut rt = open_at(source, 0);
    let [x, y, _, h] = cell_rect(&rt, [1, 0, 1]);
    click_at(&mut rt, x + 12.0, y + h / 2.0);
    let cell = |row| {
        Where::Cell(CellPlace {
            piece: 1,
            row,
            column: 1,
        })
    };
    assert_eq!(page(&rt).active.place, cell(0));
    for expected in [cell(1), Where::Piece(2)] {
        press(&mut rt, Key::Down);
        assert_eq!(page(&rt).active.place, expected);
        assert_focused(&rt, "after Down");
    }
    for expected in [cell(1), cell(0), Where::Piece(0)] {
        press(&mut rt, Key::Up);
        assert_eq!(page(&rt).active.place, expected);
        assert_focused(&rt, "after Up");
    }
    press(&mut rt, Key::Down);
    assert_eq!(page(&rt).active.place, cell(0));
}

#[test]
fn up_and_down_keep_the_column_of_a_table_out_of_view() {
    let words = "some words\n\n".repeat(120);
    let table = "| a | b | f |\n|---|---|---|\n| c | d | e |\n\n";
    let source = format!("{words}above\n\n{table}below\n\n{words}");
    let place = |row, column| {
        let piece = 121;
        Where::Cell(CellPlace { piece, row, column })
    };
    for (piece, key, after) in [(122, Key::Up, place(1, 0)), (120, Key::Down, place(0, 0))] {
        let caret = source.find(if piece == 122 { "below" } else { "above" });
        let mut rt = open_at(&source, caret.expect("the text") as u32);
        for _ in 0..4 {
            rt.update(|s: &mut State, tx| s.reveal_page_caret(tx));
            settle(&mut rt);
        }
        // The text is right at the edge of the view, with the table beyond it.
        let [_, top, _, height] = field_rect(&rt, piece);
        let [_, view, _, room] = rect_of(&rt, "doc");
        let by = if key == Key::Up {
            top - view
        } else {
            top + height - view - room
        };
        let y = rt.state.scroll_y + by;
        rt.update(move |_: &mut State, tx| tx.scroll_to_y("doc", y));
        settle(&mut rt);
        press(&mut rt, key.clone());
        settle(&mut rt);
        assert_eq!(page(&rt).active.place, after, "{key:?}");
    }
}

#[test]
fn a_selection_that_leaves_a_cell_takes_the_table() {
    let mut rt = open(&TABLE.replace("| b", "| ¦b"));
    press_with(&mut rt, Key::Right, shift());
    assert_eq!(shown(&rt), TABLE.replace("| b", "| «b¦"));
    press_with(&mut rt, Key::Right, shift());
    let whole = "one\n\n«| a | b |\n|---|---|\n| c | d |¦\n\ntwo\n";
    assert_eq!(shown(&rt), whole);
    press(&mut rt, Key::Delete);
    assert!(!text(&rt).contains('|'), "{}", text(&rt));
    assert_focused(&rt, "after the table is deleted");
}

#[test]
fn a_drag_stays_in_a_cell_or_takes_the_table() {
    let source = TABLE.replace("| a |", "| some words |");
    let mut rt = open_at(&source, 0);
    let [x, y, w, h] = cell_rect(&rt, [1, 0, 0]);
    let middle = y + h / 2.0;
    let drag = |rt: &mut Runtime<State>, to: (f32, f32)| {
        rt.frame(2.0);
        rt.pointer_move(x + 11.0, middle);
        rt.pointer_down(x + 11.0, middle);
        rt.frame(0.016);
        rt.pointer_move(to.0, to.1);
        rt.frame(0.016);
        rt.pointer_up(to.0, to.1);
        settle(rt);
    };
    drag(&mut rt, (x + w - 2.0, middle));
    assert!(shown(&rt).contains("| «some words¦ |"), "{}", shown(&rt));
    let [x, y, w, h] = cell_rect(&rt, [1, 1, 1]);
    drag(&mut rt, (x + w - 2.0, y + h / 2.0));
    assert!(shown(&rt).contains("\n\n«| some"), "{}", shown(&rt));
    assert!(shown(&rt).contains("| d |¦\n"), "{}", shown(&rt));
}

#[test]
fn a_selection_out_of_a_cell_at_the_edge_of_the_table_takes_it() {
    let far = |key| KeyEvent {
        mods: Mods {
            shift: true,
            ..primary('a').mods
        },
        key,
    };
    for (table, last) in [
        ("a | b\n--|--\nc | d", [1, 1, 1]),
        ("|a|b|\n|-|-|\n|c|", [1, 1, 1]),
    ] {
        let source = format!("one\n\n{table}\n\ntwo\n");
        for (from, piece, after) in [
            (last, 2, format!("one\n\n«{table}\n\ntwo¦\n")),
            ([1, 0, 0], 0, format!("¦one\n\n{table}«\n\ntwo\n")),
        ] {
            let mut rt = open_at(&source, 0);
            let ([x, y, w, h], [left, top, width, height]) =
                (cell_rect(&rt, from), field_rect(&rt, piece));
            // From the end of the last cell to the end of the text, or from the start of the first to its start.
            let (x, to) = if piece == 2 {
                (x + w - 2.0, left + width - 2.0)
            } else {
                (x + 1.0, left)
            };
            rt.pointer_move(x, y + h / 2.0);
            rt.pointer_down(x, y + h / 2.0);
            rt.frame(0.016);
            rt.pointer_move(to, top + height / 2.0);
            rt.frame(0.016);
            rt.pointer_up(to, top + height / 2.0);
            settle(&mut rt);
            assert_eq!(shown(&rt), after);
        }
    }
    let mut rt = open("one\n\na | b\n--|--\nc | d¦\n\ntwo\n");
    rt.key(far(Key::End));
    settle(&mut rt);
    assert_eq!(shown(&rt), "one\n\n«a | b\n--|--\nc | d\n\ntwo¦\n");
    let long = format!("a | b\n--|--\nc | d¦\n\n{}", "some words\n\n".repeat(300));
    let mut rt = open(&long);
    press_with(&mut rt, Key::PageDown, shift());
    assert!(shown(&rt).starts_with("«a | b"), "{:?}", page(&rt).ends());
    // From the line below the table, the table is not in it.
    let mut rt = open("one\n\na | b\n--|--\nc | d¦\n\ntwo\n");
    press(&mut rt, Key::Enter);
    rt.key(far(Key::End));
    settle(&mut rt);
    assert_eq!(shown(&rt), "one\n\na | b\n--|--\nc | d«\n\ntwo¦\n");
}

#[test]
fn moving_through_a_table_moves_nothing() {
    let source = "| a | **some** `code` | |\n|:-:|--:|---|\n| c | ![x](u) | [l](u) |\n\nend\n";
    let mut rt = open_at(source, source.len() as u32 - 1);
    let rects = |rt: &Runtime<State>| -> Vec<[f32; 4]> {
        let cells = [[0, 0, 0], [0, 0, 1], [0, 0, 2], [0, 1, 0], [0, 1, 2]];
        cells.map(|cell| cell_rect(rt, cell)).to_vec()
    };
    let before = rects(&rt);
    for _ in 0..12 {
        press(&mut rt, Key::Left);
        assert_eq!(rects(&rt), before, "{}", shown(&rt));
    }
}

/// Undoes the last step, and checks that all is as in `before`, with the caret where it was.
pub(in crate::page) fn goes_back(rt: &mut Runtime<State>, before: &str) {
    rt.key(primary('z'));
    settle(rt);
    assert_eq!(shown(rt), before, "undone");
    assert_focused(rt, "after Undo");
}

#[test]
fn an_edit_in_a_cell_is_undone() {
    for (before, key) in [
        ("| a | b¦ |\n|---|---|\n", Key::Text("x".into())),
        ("| a | bc¦ |\n|---|---|\n", Key::Backspace),
        ("| a | b |\n|---|---|\n| c | d¦ |\n", Key::Tab),
        ("|a|b|\n|-|-|\n|c¦|\n", Key::Text("|".into())),
    ] {
        let mut rt = open(before);
        press(&mut rt, key);
        assert_ne!(shown(&rt), before);
        goes_back(&mut rt, before);
    }
}

#[test]
fn text_pasted_in_a_cell_has_one_line() {
    let mut rt = open("| a¦ | b |\n|---|---|\n");
    rt.paste("x\r\ny\nz|");
    settle(&mut rt);
    assert_eq!(shown(&rt), "| ax y z\\|¦ | b |\n|---|---|\n");
    goes_back(&mut rt, "| a¦ | b |\n|---|---|\n");
}

#[test]
fn a_double_click_selects_a_word_and_a_triple_click_the_cell() {
    let mut rt = open_at(&TABLE.replace("| b |", "| two words |"), 0);
    let [x, y, _, h] = cell_rect(&rt, [1, 0, 1]);
    for (count, after) in [(2, "| «two¦ words"), (3, "| «two words¦ |")] {
        clicks(&mut rt, (x + 15.0, y + h / 2.0), count);
        assert!(shown(&rt).contains(after), "{}", shown(&rt));
        rt.frame(2.0);
    }
    press(&mut rt, Key::Text("x".into()));
    assert_eq!(shown(&rt), TABLE.replace("| b |", "| x¦ |"));
}

#[test]
fn right_after_an_image_alone_in_a_cell_passes_it() {
    goes(
        "| a¦ | ![b](u) | c |\n|---|---|---|\n",
        &[
            (Key::Right, "| a | ![b](u) | ¦c |\n|---|---|---|\n"),
            (Key::Left, "| a¦ | ![b](u) | c |\n|---|---|---|\n"),
        ],
    );
}
