//! Line breaks, copy, cut and paste in a text, and selecting it with the mouse.

use std::time::{Duration, Instant};

use nagira_markdown::flowchart::ChartPart::{self, Arrow, Box};
use rune::a11y::{Action, ActionData};
use rune::clipboard::MemoryClipboard;
use rune::{Ime, Key, PhysicalInput, Runtime};

use super::super::keys::tests::{press, press_with, shift};
use super::super::mouse::tests::clicks;
use super::super::on_block::tests::{go, letter, place, repeat};
use super::super::tests::{assert_focused, click_at, field_rect, page, rect_of, text};
use super::tests::{click_part, drawn, open_menu, part_of, usable, wait};
use super::*;
use crate::document::undo::Way;
use crate::files::Loaded;
use crate::tests::acts::steps;
use crate::tests::helpers::{centre, has_text, primary, settle};
use crate::view::items::INDENT;
use crate::view::quotes::{BAR_GAP, BAR_WIDTH};

const TOO_LARGE: &str = "This would make the diagram too large.";

fn document(code: &str) -> String {
    format!("a\n\n```mermaid\nflowchart LR\n{code}\n```\n\nb\n")
}

/// The page of a chart with this code, with a part of it selected and `held` on the clipboard.
fn selected(code: &str, part: ChartPart, held: &str) -> (Runtime<State>, MemoryClipboard) {
    let mut rt = drawn(&document(code));
    let board = rune::clipboard::memory();
    board.set_text(held);
    rt.use_clipboard(&board);
    click_part(&mut rt, 1, part);
    (rt, board)
}

fn held(board: &MemoryClipboard) -> String {
    board.text().expect("a text").as_str().to_owned()
}

/// Does it with the keys or with the right-click menu.
fn does(rt: &mut Runtime<State>, id: &str, has_menu: bool) {
    if has_menu {
        press(rt, Key::ContextMenu);
        rt.resolve_popup(Some(id)).expect("an item");
    } else {
        let key = match id {
            "cut" => 'x',
            "copy" => 'c',
            _ => 'v',
        };
        rt.key(primary(key));
    }
    settle(rt);
}

/// What is selected in the field, and its caret.
fn in_field(rt: &Runtime<State>) -> (&str, usize) {
    let edit = &page(rt).active.edit;
    let (from, to) = edit.range();
    (&edit.text[from..to], edit.focus)
}

#[test]
fn shift_and_enter_break_the_line() {
    for (code, part, written) in [
        ("A --> B[Hi]", Box(1), "A --> B[Hi<br>x]"),
        ("A --> B[\"a#92;\"]", Box(1), "A --> B[\"a#92;<br>x\"]"),
        ("A -->|yes| B", Arrow(0), "A -->|yes<br>x| B"),
    ] {
        let (mut rt, _) = selected(code, part, "");
        press_with(&mut rt, Key::Enter, shift());
        assert_eq!(text(&rt), document(code), "it is not open");
        press(&mut rt, Key::Enter);
        press_with(&mut rt, Key::Enter, shift());
        assert_eq!(text(&rt), document(code), "it waits at the end");
        assert!(page(&rt).active.edit.text.ends_with('\n'));
        letter(&mut rt, "x");
        assert_eq!(text(&rt), document(written));
        assert_focused(&rt, code);
        go(&mut rt, Way::Undo);
        assert_eq!(text(&rt), document(code));
        assert_eq!(steps(&rt, Way::Undo), 0);
    }
    // Within a text it is written at once, in place of what is selected.
    let (mut rt, _) = selected("A[One]", Box(0), "");
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Left);
    press_with(&mut rt, Key::Left, shift());
    press_with(&mut rt, Key::Enter, shift());
    assert_eq!(text(&rt), document("A[O<br>e]"));
    assert_eq!(in_field(&rt), ("", 2));
}

#[test]
fn copy_cut_and_paste_on_a_part() {
    for has_menu in [false, true] {
        let (mut rt, board) = selected("A[One<br>two] --> B", Box(0), "held");
        does(&mut rt, "copy", has_menu);
        assert_eq!(held(&board), "One\ntwo");
        assert!(!page(&rt).is_text_open());
        assert_eq!(steps(&rt, Way::Undo), 0);
        board.set_text("held");
        does(&mut rt, "cut", has_menu);
        assert_eq!(held(&board), "One\ntwo");
        assert_eq!(text(&rt), document("A[\" \"] --> B"));
        assert!(page(&rt).is_text_open());
        assert_focused(&rt, "after a cut");
        press(&mut rt, Key::Backspace);
        assert_eq!(text(&rt), document("A[\" \"] --> B"), "nothing is left");
        assert_eq!(part_of(&rt, 1), Some(Box(0)));
        // There is nothing to cut or copy any more.
        board.set_text("One\r\ntwo");
        for sign in ["", " "] {
            if !sign.is_empty() {
                letter(&mut rt, sign);
                rt.key(primary('a'));
                settle(&mut rt);
            }
            for key in ['x', 'c'] {
                rt.key(primary(key));
                settle(&mut rt);
                assert_eq!(held(&board), "One\r\ntwo");
            }
        }
        press(&mut rt, Key::Escape);
        does(&mut rt, "paste", has_menu);
        assert_eq!(text(&rt), document("A[\"One<br>two\"] --> B"));
        assert_eq!(in_field(&rt), ("", 7));
        assert!(page(&rt).is_text_open());
        // An arrow without a text gets one.
        wait(&mut rt);
        click_part(&mut rt, 1, Arrow(0));
        board.set_text("yes");
        does(&mut rt, "paste", has_menu);
        assert_eq!(text(&rt), document("A[\"One<br>two\"] -->|yes| B"));
        rt.key(primary('a'));
        settle(&mut rt);
        does(&mut rt, "cut", has_menu);
        assert_eq!(text(&rt), document("A[\"One<br>two\"] --> B"));
        assert_eq!(steps(&rt, Way::Undo), 4);
        while steps(&rt, Way::Undo) > 0 {
            go(&mut rt, Way::Undo);
        }
        assert_eq!(text(&rt), document("A[One<br>two] --> B"));
    }
}

#[test]
fn copy_and_cut_a_piece_of_an_open_text() {
    let (mut rt, board) = selected("A[One two] --> B", Box(0), "");
    press(&mut rt, Key::Enter);
    for _ in 0..3 {
        press_with(&mut rt, Key::Left, shift());
    }
    rt.key(primary('c'));
    settle(&mut rt);
    assert_eq!(held(&board), "two");
    rt.key(primary('x'));
    settle(&mut rt);
    assert_eq!(text(&rt), document("A[One] --> B"));
    assert_eq!(in_field(&rt), ("", 4), "the blank waits");
    rt.key(primary('v'));
    rt.key(primary('v'));
    settle(&mut rt);
    assert_eq!(text(&rt), document("A[One twotwo] --> B"));
}

#[test]
fn a_part_without_a_text_takes_no_paste() {
    let code = "A@{ shape: start } --> B";
    let (mut rt, board) = selected(code, Box(0), "held");
    for key in ['v', 'x', 'c'] {
        rt.key(primary(key));
        settle(&mut rt);
    }
    assert_eq!(text(&rt), document(code));
    assert_eq!(held(&board), "held");
    assert_eq!(part_of(&rt, 1), Some(Box(0)));
    assert!(!page(&rt).is_text_open());
}

#[test]
fn the_menu_offers_what_a_part_can_do() {
    for (code, part, expected) in [
        ("A --> B", Arrow(0), &["paste"][..]),
        ("A[\" \"] --> B", Box(0), &["paste"]),
        ("A@{ shape: start } --> B", Box(0), &[]),
        ("A -->|yes| B", Arrow(0), &["cut", "copy", "paste"]),
    ] {
        let (mut rt, _) = selected(code, part, "held");
        open_menu(&mut rt);
        let mut offered = usable(&rt);
        offered.truncate(expected.len() + 1);
        assert_eq!(offered, [expected, &["select-all"]].concat(), "{code}");
    }
}

#[test]
fn a_paste_goes_to_the_end_of_a_text() {
    let (mut rt, _) = selected("A[One] --> B", Box(0), " more");
    rt.key(primary('v'));
    settle(&mut rt);
    assert_eq!(text(&rt), document("A[One more] --> B"));
    assert!(page(&rt).is_text_open());
    letter(&mut rt, "x");
    assert_eq!(text(&rt), document("A[One morex] --> B"));
}

#[test]
fn a_paste_over_the_same_text_changes_nothing() {
    let (mut rt, _) = selected("A[One] --> B", Box(0), "One");
    press(&mut rt, Key::Enter);
    rt.key(primary('a'));
    settle(&mut rt);
    rt.key(primary('v'));
    settle(&mut rt);
    assert_eq!(steps(&rt, Way::Undo), 0);
    letter(&mut rt, "x");
    assert_eq!(text(&rt), document("A[Onex] --> B"));
}

#[test]
fn cut_and_typing_are_two_steps() {
    let (mut rt, _) = selected("A[One] --> B", Box(0), "");
    rt.key(primary('x'));
    settle(&mut rt);
    letter(&mut rt, "x");
    letter(&mut rt, "y");
    assert_eq!(text(&rt), document("A[\"xy\"] --> B"));
    go(&mut rt, Way::Undo);
    assert_eq!(text(&rt), document("A[\" \"] --> B"));
    go(&mut rt, Way::Undo);
    assert_eq!(text(&rt), document("A[One] --> B"));
    // A key that is held cuts once, and never the diagram.
    let (mut rt, _) = selected("A[One] --> B", Box(0), "");
    rt.key(primary('x'));
    settle(&mut rt);
    for _ in 0..3 {
        repeat(&mut rt, Key::Backspace);
    }
    assert_eq!(text(&rt), document("A[\" \"] --> B"));
}

#[test]
fn a_paste_of_megabytes() {
    for pasted in [
        "word ".repeat(1_000_000),
        " ".repeat(5_000_000),
        "\n".repeat(5_000_000),
        "word\n".repeat(6_550),
        "x".repeat(1_001),
    ] {
        for is_open in [false, true] {
            let (mut rt, board) = selected("A[One] --> B", Box(0), "");
            if is_open {
                press(&mut rt, Key::Enter);
            }
            board.set_text(&pasted);
            let start = Instant::now();
            rt.key(primary('v'));
            settle(&mut rt);
            let took = start.elapsed();
            assert_eq!(text(&rt), document("A[One] --> B"));
            assert_eq!(page(&rt).active.edit.text, "One");
            assert_eq!(page(&rt).is_text_open(), is_open);
            assert!(has_text(&rt, TOO_LARGE));
            // A build for tests takes longer than the 16 ms of a frame.
            assert!(took < Duration::from_millis(200), "{took:?}");
        }
    }
}

/// The point in the middle of the line, behind this many letters of the open text, which is one line.
fn before_letter(rt: &Runtime<State>, letters: usize) -> (f32, f32) {
    let edit = &page(rt).active.edit;
    let font = crate::diagrams::text_font(false);
    let width_of = |text: &str| rune::text::measure(text, &[], font, None).0;
    let [left, top, width, height] = rect_of(rt, &page(rt).active_key());
    let own = width_of(&edit.text[..letters]) / width_of(&edit.text);
    (left + 2.0 + (width - 4.0) * own, top + height / 2.0)
}

fn drag_to(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    settle(rt);
}

#[test]
fn a_drag_in_an_open_text() {
    let code = "A[Somewhere] --> B";
    let (mut rt, board) = selected(code, Box(0), "");
    press(&mut rt, Key::Enter);
    let copies = |rt: &mut Runtime<State>| {
        rt.key(primary('c'));
        settle(rt);
        held(&board)
    };
    for (from, to, expected) in [(2, 4, "me"), (4, 2, "me"), (2, 9, "mewhere")] {
        rt.frame(2.0);
        let (x, y) = before_letter(&rt, from);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        settle(&mut rt);
        let to = before_letter(&rt, to);
        drag_to(&mut rt, to);
        // On the diagram, but past the text, and back. Below its last line all of it would be selected.
        drag_to(&mut rt, (to.0, to.1 - 12.0));
        rt.pointer_up(to.0, to.1 - 12.0);
        settle(&mut rt);
        assert_eq!(copies(&mut rt), expected);
        assert!(page(&rt).is_text_open());
        assert_focused(&rt, expected);
    }
    // On to the paragraph below.
    rt.frame(2.0);
    let (x, y) = before_letter(&rt, 2);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    settle(&mut rt);
    let to = before_letter(&rt, 4);
    drag_to(&mut rt, to);
    let [left, top, _, height] = field_rect(&rt, 2);
    drag_to(&mut rt, (left + 1.0, top + height / 2.0));
    rt.pointer_up(left + 1.0, top + height / 2.0);
    settle(&mut rt);
    assert!(!page(&rt).is_text_open());
    let whole = copies(&mut rt);
    assert!(
        whole.starts_with("```mermaid\nflowchart LR\nA[Somewhere] --> B\n```"),
        "{whole:?}"
    );
    assert_eq!(text(&rt), document(code));
}

#[test]
fn clicks_in_an_open_text_select() {
    let (mut rt, _) = selected("A[One two] --> B", Box(0), "");
    press(&mut rt, Key::Enter);
    rt.frame(2.0);
    let at = before_letter(&rt, 5);
    clicks(&mut rt, at, 2);
    assert_eq!(in_field(&rt), ("two", 7));
    rt.frame(2.0);
    clicks(&mut rt, at, 3);
    assert_eq!(in_field(&rt), ("One two", 7));
    rt.frame(2.0);
    click_at(&mut rt, at.0, at.1);
    assert_eq!(in_field(&rt), ("", 5));
    rt.frame(2.0);
    let (x, y) = before_letter(&rt, 1);
    rt.physical_input(PhysicalInput::Modifiers(shift()));
    click_at(&mut rt, x, y);
    rt.physical_input(PhysicalInput::Modifiers(rune::Mods::default()));
    assert_eq!(in_field(&rt), ("ne t", 1));
    letter(&mut rt, "x");
    assert_eq!(text(&rt), document("A[Oxwo] --> B"));
    // In the paragraph below, the text closes.
    let (x, y) = centre(field_rect(&rt, 2));
    click_at(&mut rt, x, y);
    assert!(!page(&rt).is_text_open());
}

#[test]
fn a_click_in_a_field_that_is_larger_than_its_text_keeps_it() {
    for (code, part) in [
        ("A -->|yes| B", Arrow(0)),
        ("A --> B", Arrow(0)),
        ("A{One} --> B", Box(0)),
    ] {
        let (mut rt, _) = selected(code, part, "");
        press(&mut rt, Key::Enter);
        for _ in 0..3 {
            press_with(&mut rt, Key::Enter, shift());
        }
        let end = page(&rt).active.edit.text.len();
        rt.frame(2.0);
        let [left, top, width, height] = rect_of(&rt, &page(&rt).active_key());
        click_at(&mut rt, left + width / 2.0, top + height - 3.0);
        assert!(page(&rt).is_text_open(), "{code}");
        assert_eq!(in_field(&rt), ("", end), "{code}");
    }
}

#[test]
fn the_right_button_puts_the_caret_in_an_open_text() {
    let (mut rt, _) = selected("A[Somewhere] --> B", Box(0), "X");
    press(&mut rt, Key::Enter);
    let right_click = |rt: &mut Runtime<State>, letters| {
        rt.frame(2.0);
        let (x, y) = before_letter(rt, letters);
        rt.pointer_move(x, y);
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        settle(rt);
    };
    right_click(&mut rt, 4);
    rt.resolve_popup(Some("paste")).expect("an item");
    settle(&mut rt);
    assert_eq!(text(&rt), document("A[SomeXwhere] --> B"));
    // What is selected there stays.
    rt.key(primary('a'));
    settle(&mut rt);
    right_click(&mut rt, 4);
    assert_eq!(in_field(&rt).0, "SomeXwhere");
}

#[test]
fn blanks_that_wait_have_a_limit() {
    let blanks = " ".repeat(5_000_000);
    let (mut rt, board) = selected("A[One] --> B", Box(0), &blanks);
    press(&mut rt, Key::Enter);
    let start = Instant::now();
    let key = page(&rt).active_key();
    let data = Some(ActionData::Value(format!("One{blanks}").into()));
    assert!(rt.accessibility_action(&key, Action::SetValue, data));
    settle(&mut rt);
    assert_eq!(page(&rt).active.edit.text, "One", "from a tool");
    // The paste is left to Rune then.
    rt.ime(Ime::Preedit("か".into(), Some((3, 3)), Vec::new()));
    settle(&mut rt);
    rt.key(primary('v'));
    settle(&mut rt);
    assert!(page(&rt).active.edit.text.len() < 10, "over composed text");
    let took = start.elapsed();
    assert!(took < Duration::from_secs(5), "{took:?}");
    // Each of these is short enough.
    let (mut rt, _) = selected("A[One] --> B", Box(0), "");
    press(&mut rt, Key::Enter);
    board.set_text(&"\n".repeat(20_000));
    rt.use_clipboard(&board);
    for _ in 0..3 {
        rt.key(primary('v'));
        settle(&mut rt);
    }
    assert_eq!(page(&rt).active.edit.text.len(), 20_003);
    assert!(has_text(&rt, TOO_LARGE));
    assert_eq!(text(&rt), document("A[One] --> B"));
}

#[test]
fn an_empty_paste_keeps_the_text() {
    for is_open in [false, true] {
        let (mut rt, _) = selected("A[One] --> B", Box(0), "");
        if is_open {
            press(&mut rt, Key::Enter);
            rt.key(primary('a'));
            settle(&mut rt);
        }
        does(&mut rt, "paste", false);
        assert_eq!(text(&rt), document("A[One] --> B"));
        assert_eq!(steps(&rt, Way::Undo), 0);
        assert_eq!(part_of(&rt, 1), Some(Box(0)));
    }
}

#[test]
fn the_menu_cuts_and_pastes_nothing_after_the_file_changed() {
    for id in ["cut", "copy", "paste"] {
        let (mut rt, board) = selected("A[One] --> B", Box(0), "held");
        open_menu(&mut rt);
        let changed = document("A[Two] --> B");
        let loaded = Loaded {
            text: changed.clone(),
            has_bom: false,
            items: Vec::new(),
        };
        rt.update(move |s: &mut State, _| s.reload_shown(loaded));
        rt.resolve_popup(Some(id)).expect("an item");
        settle(&mut rt);
        assert_eq!(text(&rt), changed, "{id}");
        assert_eq!(held(&board), "held", "{id}");
    }
}

#[test]
fn a_paste_in_place_of_a_longer_text_fits() {
    let (old, new) = ("a long text", "another");
    // With what goes, there is not enough room for it.
    let room = LIMITS.bytes - "flowchart LR\n".len() - "A[a long text] --> B".len();
    let lines = format!("%% {}\n", "c".repeat(900)).repeat(room / 904);
    let filler = format!("{lines}%% {}\n", "c".repeat(room % 904 - 8));
    let code = format!("{filler}A[{old}] --> B");
    let size = "flowchart LR\n".len() + code.len();
    assert!(size <= LIMITS.bytes && LIMITS.bytes < size + new.len());
    let (mut rt, _) = selected(&code, Box(0), new);
    press(&mut rt, Key::Enter);
    rt.key(primary('a'));
    settle(&mut rt);
    rt.key(primary('v'));
    settle(&mut rt);
    assert_eq!(text(&rt), document(&code.replace(old, new)));
}

#[test]
fn the_bar_of_a_quote_belongs_to_the_diagram_beside_it() {
    let source = "a\n\n> ```mermaid\n> flowchart LR\n> A[Somewhere] --> B\n> ```\n\nb\n";
    let mut rt = drawn(source);
    click_part(&mut rt, 1, Box(0));
    press(&mut rt, Key::Enter);
    rt.frame(2.0);
    let bar = field_rect(&rt, 0)[0] + INDENT - BAR_GAP - BAR_WIDTH / 2.0;
    let (x, y) = before_letter(&rt, 4);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    settle(&mut rt);
    drag_to(&mut rt, (bar, y));
    rt.pointer_up(bar, y);
    settle(&mut rt);
    assert!(page(&rt).is_text_open());
    assert_eq!(in_field(&rt), ("Some", 0));
    rt.frame(2.0);
    click_at(&mut rt, bar, y);
    assert_eq!(place(&rt), Where::On(1));
    assert_eq!(text(&rt), source);
}

/// Below the diagram the bar goes on to the next block, and a click there does what one beside the bar does.
#[test]
fn the_bar_below_a_diagram_is_not_of_it() {
    for (start, inner, depth) in [("> ", "> ", 1), ("> > ", "> > ", 2), ("- > ", "  > ", 2)] {
        let lines = "```mermaid\nflowchart LR\nA[One] --> B\n```\n\nlast\n";
        let lines = lines.replace('\n', &format!("\n{inner}"));
        let source = format!("{start}first\n{inner}\n{inner}{lines}");
        let clicked = |across: f32, up: f32| {
            let mut rt = drawn(&source);
            let [left, top, _, height] = rect_of(&rt, &rt.state.page_row_key(page(&rt).ids[1]));
            click_at(&mut rt, left + across, top + height - up);
            place(&rt)
        };
        let bar = depth as f32 * INDENT - BAR_GAP - BAR_WIDTH / 2.0;
        assert_eq!(clicked(bar, 8.0), Where::On(1), "{start:?}");
        let below = clicked(bar, 3.0);
        assert_eq!(below, clicked(bar - 5.0, 3.0), "{start:?}");
        assert_ne!(below, Where::On(1), "{start:?}");
    }
}
