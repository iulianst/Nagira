use nagira_core::history::StepKind::{self, Deletion, Indent, LineBreak, Paste, TaskBox, Typing};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::super::keys::tests::press;
use super::super::tests::{assert_focused, click_box, open, open_at, page, put_caret, shown, text};
use super::Where;
use crate::document::undo::Way;
use crate::mode::Mode;
use crate::tests::helpers::{primary, settle};
use crate::{State, show_mode};

/// Presses the key that each character stands for.
fn keys(rt: &mut Runtime<State>, keys: &str) {
    for key in keys.chars() {
        press(
            rt,
            match key {
                '\n' => Key::Enter,
                '\t' => Key::Tab,
                '⌫' => Key::Backspace,
                '⌦' => Key::Delete,
                '↑' => Key::Up,
                '↓' => Key::Down,
                '←' => Key::Left,
                '→' => Key::Right,
                key => Key::Text(key.to_string()),
            },
        );
    }
}

fn hit(rt: &mut Runtime<State>, shortcut: char) {
    rt.key(primary(shortcut));
    settle(rt);
}

fn steps(rt: &Runtime<State>, way: Way) -> Vec<StepKind> {
    let doc = rt.state.doc.as_ref().expect("the document");
    doc.steps(way)
}

fn place(rt: &Runtime<State>) -> (String, Where) {
    (shown(rt), page(rt).active.place)
}

#[test]
fn an_edit_is_undone_and_typed_again_as_the_first_time() {
    for (before, pressed) in [
        ("one¦ two", "x"),
        ("one¦ two\r\n", "⌫"),
        ("**bo¦ld** x", "⌦"),
        ("**bold¦** x", " "),
        // Below what has no field, text is a paragraph of its own.
        ("a\n\n---\n\n¦b", "↑x"),
        ("| a |\n|---|\n| b |\n\n¦c", "↑x"),
        ("a\r\n\r\n---\r\n\r\n¦b", "↑x"),
        ("¦a\n\n---\n", "↓↓x"),
        ("¦a\n\n```\nb\n```\n", "↓↓↓x"),
        // In an empty row.
        ("a¦\n\nb", "\nx"),
        ("> a¦", "\n\nx"),
        ("## ¦b", "\nx"),
        // A blank line is put above an item without text, and goes when it gets some.
        ("- a\n- ¦", "\tb"),
        ("1. a\n2. ¦\n", "\tb"),
        ("- a¦", "\n\tb"),
        ("- a¦\n- b", "\n\n"),
        ("one ¦two", "\n⌫"),
        ("- one ¦two", "\n⌫"),
        ("- [ ] a¦", "\nb"),
        ("```\r\na¦\r\n```\r\n", "\n"),
        ("¦", "# "),
        ("x\rZ¦\ny", "⌫"),
    ] {
        let caret = before.find('¦').expect("a caret");
        let source = before.replace('¦', "");
        let mut rt = open_at(&source, caret as u32);
        let last = pressed.chars().last().expect("a key").to_string();
        keys(&mut rt, &pressed[..pressed.len() - last.len()]);
        rt.state.doc.as_mut().expect("the document").end_run();
        let was = place(&rt);
        keys(&mut rt, &last);
        let is = place(&rt);
        assert_ne!(was, is, "{before:?}");
        hit(&mut rt, 'z');
        assert_eq!(place(&rt), was, "undo of {pressed:?} in {before:?}");
        assert_focused(&rt, before);
        keys(&mut rt, &last);
        assert_eq!(place(&rt), is, "{pressed:?} again in {before:?}");
        hit(&mut rt, 'z');
        hit(&mut rt, 'y');
        assert_eq!(place(&rt), is, "redo of {pressed:?} in {before:?}");
        while !steps(&rt, Way::Undo).is_empty() {
            hit(&mut rt, 'z');
        }
        assert_eq!(text(&rt), source);
    }
}

#[test]
fn each_key_is_a_step_of_its_kind() {
    let mut rt = open("- a|\n");
    keys(&mut rt, "bc");
    assert_eq!(steps(&rt, Way::Undo), [Typing]);
    keys(&mut rt, "\n");
    keys(&mut rt, "\t");
    keys(&mut rt, "de⌫⌫");
    rt.paste("p\nq");
    settle(&mut rt);
    assert_eq!(
        steps(&rt, Way::Undo),
        [Paste, Deletion, Typing, Indent, LineBreak, Typing]
    );
}

#[test]
fn enter_over_a_selection_is_one_step() {
    let mut rt = open("one two| three");
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    for _ in 0..3 {
        rt.key(KeyEvent {
            key: Key::Left,
            mods: shift,
        });
        settle(&mut rt);
    }
    keys(&mut rt, "\n");
    assert_eq!(text(&rt), "one\n\nthree");
    assert_eq!(steps(&rt, Way::Undo), [LineBreak]);
    hit(&mut rt, 'z');
    assert_eq!(text(&rt), "one two three");
    assert_eq!(page(&rt).active.edit.range(), (4, 7));
    keys(&mut rt, "x");
    assert_eq!(shown(&rt), "one x| three");
}

#[test]
fn an_undo_closes_an_empty_row_first() {
    let mut rt = open("a|\n\nb");
    keys(&mut rt, "x\n");
    assert!(matches!(page(&rt).active.place, Where::New(_)));
    hit(&mut rt, 'z');
    assert_eq!(shown(&rt), "ax|\n\nb");
    assert!(!page(&rt).has_open_row());
    assert_focused(&rt, "the row closed");
    hit(&mut rt, 'z');
    assert_eq!(shown(&rt), "a|\n\nb");
    hit(&mut rt, 'y');
    assert_eq!(shown(&rt), "ax|\n\nb");
}

#[test]
fn typing_before_and_after_an_empty_row_was_open_is_two_steps() {
    let mut rt = open("a|");
    keys(&mut rt, "x\n⌫y");
    assert_eq!(shown(&rt), "axy|");
    assert_eq!(steps(&rt, Way::Undo), [Typing, Typing]);
}

#[test]
fn a_caret_that_moved_starts_a_new_step() {
    let mut rt = open("a|b\n\nc");
    keys(&mut rt, "x←→y");
    assert_eq!(steps(&rt, Way::Undo), [Typing, Typing]);
    keys(&mut rt, "↓z");
    assert_eq!(steps(&rt, Way::Undo).len(), 3);
}

#[test]
fn a_caret_back_from_another_block_starts_a_new_step() {
    for trip in ["→←", "↓↑"] {
        let mut rt = open("a|\n\nb");
        keys(&mut rt, &format!("x{trip}y"));
        assert_eq!(shown(&rt), "axy|\n\nb", "{trip}");
        assert_eq!(steps(&rt, Way::Undo), [Typing, Typing], "{trip}");
    }
}

#[test]
fn a_selection_keeps_its_direction() {
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    for (key, caret) in [
        (Key::Left, "one two| three"),
        (Key::Right, "one |two three"),
    ] {
        let mut rt = open(caret);
        let select = |rt: &mut Runtime<State>, times| {
            for _ in 0..times {
                rt.key(KeyEvent {
                    key: key.clone(),
                    mods: shift,
                });
                settle(rt);
            }
        };
        select(&mut rt, 3);
        keys(&mut rt, "x");
        hit(&mut rt, 'z');
        assert_eq!(page(&rt).active.edit.range(), (4, 7));
        select(&mut rt, 1);
        let grown = if key == Key::Left { (3, 7) } else { (4, 8) };
        assert_eq!(page(&rt).active.edit.range(), grown, "{caret}");
    }
}

#[test]
fn an_undone_task_box_shows_its_task() {
    let mut rt = open("a|\n\n- [ ] b\n");
    click_box(&mut rt, 1);
    assert_eq!(shown(&rt), "a|\n\n- [x] b\n");
    assert_eq!(steps(&rt, Way::Undo), [TaskBox]);
    keys(&mut rt, "x");
    hit(&mut rt, 'z');
    hit(&mut rt, 'z');
    assert_eq!(shown(&rt), "a\n\n- [ ] |b\n");
    hit(&mut rt, 'y');
    assert_eq!(shown(&rt), "a\n\n- [x] |b\n");
}

#[test]
fn both_edit_modes_share_the_history() {
    let source = "one\r\n\r\n---\r\n\r\ntwo\n";
    let mut rt = open("one|\r\n\r\n---\r\n\r\ntwo\n");
    let go = |rt: &mut Runtime<State>, mode| {
        rt.update(move |s, tx| show_mode(s, tx, mode));
        settle(rt);
    };
    keys(&mut rt, "a\nb");
    let made = shown(&rt);
    go(&mut rt, Mode::Source);
    keys(&mut rt, "c");
    assert_eq!(steps(&rt, Way::Undo), [Typing, Typing, Typing]);
    go(&mut rt, Mode::Edit);
    hit(&mut rt, 'z');
    assert_eq!(
        shown(&rt),
        made,
        "a step of Source Edit, undone in the page"
    );
    keys(&mut rt, "d");
    go(&mut rt, Mode::Source);
    for _ in 0..3 {
        hit(&mut rt, 'z');
    }
    assert_eq!(
        text(&rt),
        source,
        "steps of the page, undone in Source Edit"
    );
    let caret = rt.state.doc.as_ref().map(|doc| doc.edit.range());
    assert_eq!(caret, Some((3, 3)));
    for _ in 0..3 {
        hit(&mut rt, 'y');
    }
    go(&mut rt, Mode::Edit);
    assert_eq!(shown(&rt), made.replace("b|", "bd|"));
}

#[test]
fn an_undo_in_a_tall_block_in_view_scrolls_nothing() {
    let source = format!("a\n\n{}\n\nb", "many words ".repeat(3_000));
    let mut rt = open_at(&source, 20_000);
    rt.update(|s, tx| s.reveal_page_caret(tx));
    keys(&mut rt, "x←→");
    let before = rt.state.scroll_y;
    hit(&mut rt, 'z');
    assert_eq!(text(&rt), source);
    let after = rt.state.scroll_y;
    let caret = rt.input_caret(&page(&rt).active_key()).expect("a caret");
    assert!(
        before > 500.0 && (after - before).abs() < 1.0,
        "{before} {after}"
    );
    assert!((0.0..1400.0).contains(&caret[1]), "{caret:?}");
}

#[test]
fn an_undo_scrolls_to_the_line_in_a_tall_block() {
    let tall = "many words ".repeat(3_000);
    let source = format!("{tall}\n\n{}", "Some text.\n\n".repeat(300));
    let mut rt = open_at(&source, 20_000);
    keys(&mut rt, "x");
    put_caret(&mut rt, source.len() as u32 - 1);
    rt.update(|s, tx| s.reveal_page_caret(tx));
    settle(&mut rt);
    let far = rt.state.scroll_y;
    hit(&mut rt, 'z');
    assert_eq!(text(&rt), source);
    let caret = rt.input_caret(&page(&rt).active_key()).expect("a caret");
    assert!(rt.state.scroll_y < far - 500.0);
    assert!((0.0..1400.0).contains(&caret[1]), "{caret:?}");
}

#[test]
fn an_undo_scrolls_to_a_block_that_is_out_of_view() {
    let source = "Some text.\n\n".repeat(600);
    let mut rt = open_at(&source, 10);
    keys(&mut rt, "x");
    put_caret(&mut rt, source.len() as u32 - 1);
    rt.update(|s, tx| s.reveal_page_caret(tx));
    settle(&mut rt);
    assert!(rt.state.scroll_y > 1_000.0);
    hit(&mut rt, 'z');
    assert_eq!(text(&rt), source);
    assert!(rt.state.scroll_y < 200.0, "{}", rt.state.scroll_y);
    assert_focused(&rt, "after the undo");
}
