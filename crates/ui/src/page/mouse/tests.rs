use rune::{Ime, Key, KeyEvent, Mods, PhysicalInput, Runtime};

use super::super::keys::tests::press;
use super::super::tests::{
    assert_focused, click_at, field_rect, open, open_at, page, put_caret, shown, text,
};
use super::super::{CellPlace, Selected, Where};
use crate::State;
use crate::tests::helpers::settle;

/// A place in the text of a field: this many points from its start, on its first line.
fn at(rt: &Runtime<State>, piece: usize, x: f32) -> (f32, f32) {
    let [left, top, ..] = field_rect(rt, piece);
    (left + x, top + 10.0)
}

fn down(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.016);
}

fn drag(rt: &mut Runtime<State>, from: (f32, f32), to: (f32, f32)) {
    down(rt, from);
    rt.pointer_move(to.0, to.1);
    rt.frame(0.016);
    rt.pointer_up(to.0, to.1);
    settle(rt);
}

/// What is selected, with `[` where it was started and `|` at the caret.
pub(in crate::page) fn selected(rt: &Runtime<State>) -> String {
    let Selected { anchor, caret } = page(rt).ends();
    let mut shown = text(rt).to_owned();
    let (first, last) = if anchor < caret {
        ((anchor, '['), (caret, '|'))
    } else {
        ((caret, '|'), (anchor, '['))
    };
    shown.insert(last.0 as usize, last.1);
    shown.insert(first.0 as usize, first.1);
    shown
}

const FAR: f32 = 500.0;

#[test]
fn a_drag_selects_over_blocks_in_both_directions() {
    let mut rt = open("|one\n\ntwo\n\nthree\n");
    let (start, end) = (at(&rt, 0, 0.0), at(&rt, 2, FAR));
    drag(&mut rt, start, end);
    assert_eq!(selected(&rt), "[one\n\ntwo\n\nthree|\n");
    assert_eq!(page(&rt).active.place, Where::Piece(2));
    let (start, end) = (at(&rt, 1, FAR), at(&rt, 0, 0.0));
    rt.frame(2.0);
    drag(&mut rt, start, end);
    assert_eq!(selected(&rt), "|one\n\ntwo[\n\nthree\n");
    assert_eq!(page(&rt).active.place, Where::Piece(0));
}

#[test]
fn a_drag_inside_a_block_is_the_fields_own() {
    let mut rt = open("one\n\ntwo|\n");
    let (start, end) = (at(&rt, 0, 0.0), at(&rt, 0, FAR));
    drag(&mut rt, start, end);
    assert_eq!(page(&rt).selected, None);
    assert_eq!(page(&rt).active.edit.selected(), "one");
    assert_eq!(selected(&rt), "[one|\n\ntwo\n");
}

#[test]
fn a_drag_inside_a_formula_from_elsewhere_is_the_fields_own() {
    // From the row below, and from the language, below which the code is.
    for (source, caret, down) in [
        ("```math\nxyz\n```\n", 16, 0.0),
        ("```math\nxyz\n```\n", 7, 19.0),
    ] {
        for is_backward in [false, true] {
            let mut rt = open_at(source, caret);
            assert_ne!(page(&rt).active.place, Where::Piece(0));
            let (x, y) = at(&rt, 0, 0.0);
            let (start, end) = ((x, y + down), (x + FAR, y + down));
            if is_backward {
                drag(&mut rt, end, start);
            } else {
                drag(&mut rt, start, end);
            }
            assert_eq!(page(&rt).active.place, Where::Piece(0), "{caret}");
            assert_eq!(page(&rt).active.edit.selected(), "xyz", "{caret}");
            press(&mut rt, Key::Text("a".into()));
            assert_eq!(shown(&rt), "```math\na|\n```\n", "{caret}");
        }
    }
}

#[test]
fn the_caret_stays_in_its_block_until_the_release() {
    let mut rt = open("|one\n\ntwo\n\nthree\n");
    let (start, end) = (at(&rt, 1, 0.0), at(&rt, 2, FAR));
    down(&mut rt, start);
    rt.pointer_move(end.0, end.1);
    rt.frame(0.016);
    assert_eq!(page(&rt).active.place, Where::Piece(1));
    assert_eq!(selected(&rt), "one\n\n[two\n\nthree|\n");
    // Back into the block it began in.
    rt.pointer_move(start.0 + FAR, start.1);
    rt.frame(0.016);
    assert_eq!(selected(&rt), "one\n\n[two|\n\nthree\n");
    assert_eq!(page(&rt).selected, None);
}

#[test]
fn a_table_a_rule_and_the_space_below_are_selected_whole() {
    let source = "one\n\n| a |\n|---|\n| b |\n\ntwo\n\n---\n\nend\n";
    let mut rt = open_at(source, 0);
    let table = field_rect(&rt, 1);
    let middle = (table[0] + 20.0, table[1] + table[3] / 2.0);
    let start = at(&rt, 0, 0.0);
    down(&mut rt, start);
    rt.pointer_move(middle.0, middle.1);
    rt.frame(0.016);
    assert_eq!(
        selected(&rt),
        "[one\n\n| a |\n|---|\n| b ||\n\ntwo\n\n---\n\nend\n"
    );
    rt.pointer_move(400.0, 1300.0);
    rt.frame(0.016);
    rt.pointer_up(400.0, 1300.0);
    settle(&mut rt);
    assert_eq!(selected(&rt), format!("[{}|\n", source.trim_end()));
    rt.frame(2.0);
    // From the table up, all of it is selected too.
    let start = at(&rt, 0, 0.0);
    drag(&mut rt, middle, start);
    assert_eq!(
        selected(&rt),
        "|one\n\n| a |\n|---|\n| b |[\n\ntwo\n\n---\n\nend\n"
    );
}

#[test]
fn a_drag_over_a_table_selects_all_of_it() {
    let source = "one\n\n| a |\n|---|\n| b |\n\ntwo\n";
    let mut rt = open_at(source, 0);
    let [x, y, w, h] = field_rect(&rt, 1);
    drag(&mut rt, (x + 5.0, y + 5.0), (x + w / 2.0, y + h - 5.0));
    assert_eq!(selected(&rt), "one\n\n[| a |\n|---|\n| b ||\n\ntwo\n");
    let place = Where::Cell(CellPlace {
        piece: 1,
        row: 0,
        column: 0,
    });
    assert_eq!(page(&rt).active.place, place);
    rt.frame(2.0);
    click_at(&mut rt, x + 5.0, y + 5.0);
    assert_eq!(page(&rt).active.place, place);
    assert_eq!(page(&rt).selected, None);
}

#[test]
fn a_drag_goes_on_outside_the_window() {
    let source = "some words\n\n".repeat(300);
    let mut rt = open_at(&source, 0);
    let start = at(&rt, 0, 0.0);
    down(&mut rt, start);
    rt.pointer_move(start.0 + FAR, 1700.0);
    for _ in 0..120 {
        rt.frame(0.016);
    }
    let key = super::super::draw::field_key(page(&rt).ids[0]);
    let is_built = rt.elements().iter().any(|e| e.key.as_deref() == Some(&key));
    assert!(!is_built, "the first block is scrolled away");
    rt.pointer_up(start.0 + FAR, 1700.0);
    settle(&mut rt);
    let held = page(&rt).selected.expect("a selection");
    assert_eq!(held.anchor, 0);
    assert!(held.caret > 1000, "{held:?}");
    assert!(matches!(page(&rt).active.place, Where::Piece(piece) if piece > 80));
    // Nothing goes on by itself.
    rt.pointer_move(start.0, 500.0);
    settle(&mut rt);
    assert_eq!(page(&rt).selected, Some(held));
}

pub(in crate::page) fn clicks(rt: &mut Runtime<State>, (x, y): (f32, f32), count: usize) {
    for _ in 0..count {
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
    }
    settle(rt);
}

#[test]
fn two_clicks_select_a_word_and_three_a_block() {
    let mut rt = open("|one\n\nsome **bold** words\n\nend\n");
    let point = at(&rt, 1, 3.0);
    clicks(&mut rt, point, 2);
    assert_eq!(selected(&rt), "one\n\n[some| **bold** words\n\nend\n");
    rt.frame(2.0);
    clicks(&mut rt, point, 3);
    assert_eq!(selected(&rt), "one\n\n[some **bold** words|\n\nend\n");
}

#[test]
fn a_drag_after_two_clicks_goes_by_words() {
    let mut rt = open("|first line\n\nsecond line\n");
    let (start, end) = (at(&rt, 0, FAR), at(&rt, 1, 3.0));
    let start = (start.0 - FAR + 55.0, start.1);
    rt.pointer_move(start.0, start.1);
    rt.pointer_down(start.0, start.1);
    rt.pointer_up(start.0, start.1);
    rt.frame(0.02);
    drag(&mut rt, start, end);
    assert_eq!(selected(&rt), "first [line\n\nsecond| line\n");
}

#[test]
fn shift_and_a_click_move_the_end() {
    let mut rt = open("one\n\ntwo|\n\nthree\n");
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    for (piece, x, expected) in [
        (2, FAR, "one\n\ntwo[\n\nthree|\n"),
        (0, 0.0, "|one\n\ntwo[\n\nthree\n"),
    ] {
        let (x, y) = at(&rt, piece, x);
        rt.physical_input(PhysicalInput::Modifiers(shift));
        click_at(&mut rt, x, y);
        assert_eq!(selected(&rt), expected);
        rt.frame(2.0);
    }
    rt.physical_input(PhysicalInput::Modifiers(Mods::default()));
    let (x, y) = at(&rt, 1, FAR);
    click_at(&mut rt, x, y);
    assert_eq!(shown(&rt), "one\n\ntwo|\n\nthree\n");
    assert_eq!(page(&rt).selected, None);
}

#[test]
fn a_drag_from_an_open_row_closes_it() {
    let mut rt = open("- one|\n\nend\n");
    let enter = KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    };
    rt.key(enter);
    settle(&mut rt);
    let end = page(&rt).split.pieces.len() - 1;
    let (start, end) = (at(&rt, 0, 0.0), at(&rt, end, FAR));
    drag(&mut rt, start, end);
    assert!(matches!(page(&rt).active.place, Where::Piece(_)));
    assert!(page(&rt).row.is_none());
}

#[test]
fn a_drag_in_the_space_below_the_last_block_puts_the_caret_there() {
    for (source, after) in [("# one\n", "# onex|\n"), ("a\n\n---\n", "a\n\n---\n\nx|")] {
        let mut rt = open_at(source, 0);
        drag(&mut rt, (400.0, 700.0), (400.0, 800.0));
        assert_eq!(page(&rt).selected, None, "{source:?}");
        press(&mut rt, Key::Text("x".into()));
        assert_eq!(shown(&rt), after, "{source:?}");
    }
}

#[test]
fn an_edit_and_a_caret_move_end_the_selection() {
    let mut rt = open("|one\n\ntwo\n");
    let (start, end) = (at(&rt, 0, 0.0), at(&rt, 1, FAR));
    drag(&mut rt, start, end);
    assert!(page(&rt).selected.is_some());
    put_caret(&mut rt, 1);
    assert_eq!(page(&rt).selected, None);
}

#[test]
fn the_mouse_on_a_bullet_or_number_is_at_the_start_of_its_item() {
    for source in ["one|\n\n- two\n- three\n", "one|\n\n1. two\n2. three\n"] {
        let mut rt = open(source);
        let bullet = at(&rt, 2, -10.0);
        clicks(&mut rt, bullet, 1);
        let before = source.replacen('|', "", 1);
        let item = before.replace("three", "|three");
        assert_eq!(shown(&rt), item);
        rt.frame(2.0);
        let end = at(&rt, 1, FAR);
        drag(&mut rt, bullet, end);
        let up = before.replace("two", "two|").replace("three", "[three");
        assert_eq!(selected(&rt), up);
        rt.frame(2.0);
        let above = at(&rt, 0, 0.0);
        drag(&mut rt, above, bullet);
        assert_eq!(selected(&rt), format!("[{item}"));
    }
}

#[test]
fn a_click_on_an_empty_page_gives_it_the_keyboard() {
    for source in ["|", "|\n", "|\n\n\n", "| \n"] {
        let mut rt = open(source);
        rt.update(|_, tx| tx.blur());
        settle(&mut rt);
        click_at(&mut rt, 400.0, 900.0);
        assert_focused(&rt, source);
        press(&mut rt, Key::Text("x".to_owned()));
        assert!(text(&rt).starts_with('x'), "{source:?}");
    }
}

#[test]
fn a_click_in_the_block_being_composed_lands_where_it_was_aimed() {
    for (source, x, after) in [
        ("abc|def\n", FAR, "abc日本def|\n"),
        ("a|\n", FAR, "a日本|\n"),
        ("|a\n", FAR, "日本a|\n"),
        ("abc|def\n", 0.0, "|abc日本def\n"),
    ] {
        let mut rt = open(source);
        rt.ime(Ime::Preedit("日本".into(), Some((6, 6)), Vec::new()));
        settle(&mut rt);
        let point = at(&rt, 0, x);
        click_at(&mut rt, point.0, point.1);
        assert_eq!(shown(&rt), after);
        assert_focused(&rt, source);
    }
}

#[test]
fn a_click_below_the_last_block_that_slips_is_a_click() {
    for (source, after) in [
        ("one|\n\n---\n", "one\n\n---\n\nx|\n"),
        ("one|\n\n| a |\n|---|\n", "one\n\n| a |\n|---|\n\nx|\n"),
        ("one|\n\ntwo", "one\n\ntwox|"),
    ] {
        for (slip, count) in [(4.0, 1), (0.0, 1), (0.0, 2), (0.0, 3)] {
            let mut rt = open(source);
            if count > 1 {
                clicks(&mut rt, (400.0, 900.0), count);
            } else {
                drag(&mut rt, (400.0, 900.0), (400.0 + slip, 900.0));
            }
            assert_eq!(page(&rt).selected, None, "{source:?}");
            assert_focused(&rt, source);
            press(&mut rt, Key::Text("x".to_owned()));
            let typed = shown(&rt);
            let same = typed.trim_end() == after.trim_end();
            assert!(same, "{typed:?} after {count} clicks, slipped by {slip}");
        }
    }
}

#[test]
fn two_clicks_select_a_word_of_the_language() {
    let mut rt = open("```ru|st\nabc def\n```\n");
    let point = at(&rt, 0, 5.0);
    clicks(&mut rt, point, 2);
    assert_eq!(selected(&rt), "```[rust|\nabc def\n```\n");
}

#[test]
fn a_move_of_the_mouse_draws_nothing_again() {
    let mut rt = open("one|\n\n- [ ] two\n\nthree\n");
    rt.check_live_only(false);
    rt.pointer_move(400.0, 190.0);
    settle(&mut rt);
    let before = rt.present_view_commits();
    for step in 0..20 {
        rt.pointer_move(400.0, 200.0 + step as f32 * 10.0);
        rt.frame(0.016);
    }
    assert_eq!(rt.present_view_commits(), before);
}
