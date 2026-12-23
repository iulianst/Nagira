//! The pop-up menus the window draws, as it does on Linux.

use super::helpers::*;
use crate::edit_tests::{editing, hit, press, primary_shift, scratch_file, text_of, typed};
use crate::page::tests::{assert_focused, field_rect, open, shown};
use crate::popup::open_menu;
use crate::source::EDITOR_KEY;
use crate::style::theme;
use crate::view::SELECT_ALL;
use crate::*;
use nagira_core::settings::ThemeMode;
use rune::{Key, Mods, Runtime};
use std::fs;

/// Makes the window draw its menus, on any system.
fn drawing_menus(mut rt: Runtime<State>) -> Runtime<State> {
    rt.set_in_window_popup_menus(true);
    rt.set_on_popup_menu(Some(open_menu));
    rt
}

fn press_key(rt: &mut Runtime<State>, key: Key) {
    let mods = Mods::default();
    hit(rt, KeyEvent { key, mods });
    settle(rt);
}

fn right_click(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.frame(0.0);
    rt.secondary_up(x, y);
    settle(rt);
}

/// The rectangle of the open menu, if there is one.
fn menu_rect(rt: &Runtime<State>) -> Option<[f32; 4]> {
    let elements = rt.elements();
    let menu = elements
        .iter()
        .find(|e| !e.exiting && e.key.as_deref() == Some("popup-menu"));
    menu.map(|e| e.rect)
}

fn focused(rt: &Runtime<State>) -> Option<String> {
    let elements = rt.elements();
    elements
        .iter()
        .find(|e| e.focused)
        .and_then(|e| e.key.clone())
}

#[test]
fn the_arrows_and_enter_pick_a_mode() {
    let path = scratch_file("popup-keys", b"text");
    let mut rt = drawing_menus(Runtime::new(opened(&path), view, (900.0, 700.0), env()));
    settle(&mut rt);
    click(&mut rt, "mode-button");
    assert!(menu_rect(&rt).is_some(), "the menu is open");
    assert!(has_text(&rt, &rt.state.localizer.text(Message::SourceMode)));
    press_key(&mut rt, Key::Home);
    press_key(&mut rt, Key::Down);
    press_key(&mut rt, Key::Enter);
    assert_eq!(rt.state.mode, Mode::Source);
    assert_eq!(menu_rect(&rt), None, "the menu is closed");
    assert_eq!(focused(&rt).as_deref(), Some(EDITOR_KEY));
}

#[test]
fn escape_and_a_press_outside_close_a_menu_and_give_the_focus_back() {
    let path = scratch_file("popup-close", b"text");
    let mut rt = drawing_menus(editing(&path, Some(4)));
    hit(&mut rt, typed("a"));
    for key in ["undo-steps", EDITOR_KEY] {
        for escape in [true, false] {
            let at = rt.find(key).expect("the button or the text");
            if key == EDITOR_KEY {
                right_click(&mut rt, at);
            } else {
                click(&mut rt, key);
            }
            assert!(menu_rect(&rt).is_some(), "{key}: open");
            if escape {
                press_key(&mut rt, Key::Escape);
            } else {
                rt.pointer_down(890.0, 690.0);
                rt.pointer_up(890.0, 690.0);
                settle(&mut rt);
            }
            assert_eq!(menu_rect(&rt), None, "{key}: closed, escape {escape}");
            assert_eq!(focused(&rt).as_deref(), Some(EDITOR_KEY), "{key}: {escape}");
        }
    }
    assert_eq!(text_of(&rt), "texta", "closing changes nothing");
}

#[test]
fn a_pick_from_the_steps_leaves_the_focus_in_the_page() {
    let mut rt = drawing_menus(open("a|\n\nb"));
    for key in ["x", "y"] {
        hit(&mut rt, typed(key));
        settle(&mut rt);
    }
    click(&mut rt, "undo-steps");
    click(&mut rt, "popup-item-1");
    assert_eq!(shown(&rt), "a|\n\nb");
    assert_focused(&rt, "after a pick");
}

#[test]
fn a_menu_near_the_corner_stays_in_the_window() {
    let (rt, _board) = copying_runtime(&long_document(50));
    let mut rt = drawing_menus(rt);
    let size = (420.0, 300.0);
    rt.set_viewport(size, 1.0);
    settle(&mut rt);
    right_click(&mut rt, (size.0 - 40.0, size.1 - 4.0));
    let [x, y, w, h] = menu_rect(&rt).expect("the menu is open");
    assert!(x >= 0.0 && y >= 0.0, "{x} {y}");
    assert!(x + w <= size.0 && y + h <= size.1, "{x} {y} {w} {h}");
    click(&mut rt, &format!("popup-item-{SELECT_ALL}"));
    let selected = rt.selected_text().expect("the document is selected");
    assert!(selected.contains("Paragraph 49 "));
}

#[test]
fn a_menu_has_the_colors_of_the_app_and_the_text_size_of_the_system() {
    let shown_item = |mode: ThemeMode, text_scale: f32| {
        let mut state = state_of("text");
        state.settings.theme = mode;
        let mut rt = drawing_menus(Runtime::new(state, view, (900.0, 700.0), env()));
        rt.set_system_text_scale(text_scale);
        settle(&mut rt);
        click(&mut rt, "mode-button");
        let name = rt.state.localizer.text(Message::SourceMode);
        let elements = rt.elements();
        let item = elements
            .iter()
            .find(|e| e.text.as_deref() == Some(name.as_str()))
            .expect("the item");
        let menu = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("popup-menu"))
            .expect("the menu");
        // In the color of the page it could hardly be seen on the dark one.
        assert_eq!(menu.fill, theme(mode == ThemeMode::Dark).card);
        (
            item.text_color,
            item.text_style.as_ref().expect("a font").size,
        )
    };
    // The system is light, so the dark menu follows the app's setting.
    let (dark, size) = shown_item(ThemeMode::Dark, 1.0);
    assert_eq!(dark, Some(theme(true).text));
    let (light, large) = shown_item(ThemeMode::Light, 1.5);
    assert_eq!(light, Some(theme(false).text));
    assert_eq!(large, size * 1.5);
}

#[test]
fn the_shortcuts_of_the_app_wait_until_a_menu_is_closed() {
    let path = scratch_file("popup-shortcuts", b"text");
    let mut rt = drawing_menus(editing(&path, Some(4)));
    hit(&mut rt, typed("a"));
    click(&mut rt, "undo-steps");
    for shortcut in [primary('z'), primary('s'), primary_shift('1')] {
        press(&mut rt, shortcut);
        settle(&mut rt);
    }
    assert!(menu_rect(&rt).is_some(), "the menu is still open");
    assert_eq!(text_of(&rt), "texta", "nothing is undone");
    assert_eq!(rt.state.mode, Mode::Source);
    assert_eq!(fs::read(&path).expect("the file"), b"text", "nor saved");
    press_key(&mut rt, Key::Escape);
    hit(&mut rt, primary('z'));
    assert_eq!(text_of(&rt), "text", "the text has the keyboard again");
}

/// The page with `one two`, a selection of `two`, and `held` on the clipboard.
fn page_with_menus(held: &str) -> (Runtime<State>, rune::clipboard::MemoryClipboard) {
    let mut rt = drawing_menus(open("one two|\n\nthree\n"));
    let board = rune::clipboard::memory();
    board.set_text(held);
    rt.use_clipboard(&board);
    let mods = Mods {
        shift: true,
        ..Mods::default()
    };
    for _ in 0..3 {
        let key = Key::Left;
        hit(&mut rt, KeyEvent { key, mods });
    }
    settle(&mut rt);
    (rt, board)
}

#[test]
fn the_menu_of_the_page_opens_at_the_pointer_and_its_items_work() {
    let (mut rt, board) = page_with_menus("2");
    let [x, y, ..] = field_rect(&rt, 0);
    let two = (x + 55.0, y + 10.0);
    right_click(&mut rt, two);
    let [left, top, ..] = menu_rect(&rt).expect("the menu is open");
    assert!((left - two.0).abs() < 1.0 && (top - two.1).abs() < 1.0);
    click(&mut rt, "popup-item-cut");
    assert_eq!(shown(&rt), "one |\n\nthree\n");
    assert_eq!(board.text().expect("what was cut").to_string(), "two");
    assert_focused(&rt, "after Cut");
    for (item, after) in [
        ("popup-item-undo", "one two|\n\nthree\n"),
        ("popup-item-redo", "one |\n\nthree\n"),
        ("popup-item-paste", "one two|\n\nthree\n"),
    ] {
        press_key(&mut rt, Key::ContextMenu);
        assert!(menu_rect(&rt).is_some(), "{item}: the menu key opens it");
        click(&mut rt, item);
        assert_eq!(menu_rect(&rt), None, "{item}: closed");
        assert_eq!(shown(&rt), after, "{item}");
        assert_focused(&rt, item);
    }
    hit(&mut rt, typed("!"));
    assert_eq!(shown(&rt), "one two!|\n\nthree\n");
}

#[test]
fn the_keys_pick_from_the_menu_of_the_page() {
    let (mut rt, _board) = page_with_menus("2");
    let before = shown(&rt);
    press_key(&mut rt, Key::ContextMenu);
    press_key(&mut rt, Key::Escape);
    assert_focused(&rt, "after Escape");
    assert_eq!(shown(&rt), before, "nothing changed");
    press_key(&mut rt, Key::ContextMenu);
    // Cut, Copy, Paste.
    press_key(&mut rt, Key::Home);
    press_key(&mut rt, Key::Down);
    press_key(&mut rt, Key::Down);
    press_key(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), "one 2|\n\nthree\n");
    assert_focused(&rt, "after Paste");
}
