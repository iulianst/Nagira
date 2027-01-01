//! Pictures that are links, such as badges.

use std::fs;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use rune::{Cursor, ElementInfo, Key, KeyEvent, Mods, PointerButton, Runtime, TouchPhase};

use super::tests::{links_of, place_of, window};
use super::*;
use crate::mode::Mode;
use crate::tests::helpers::{centre, config_folder, opened, primary, settle};
use crate::{Phone, set_mode};

const NO_ADDRESS: [&str; 0] = [];

/// A document with `text` beside a picture `a.svg` of 100 by 40 points, which is not read yet.
fn page(name: &str, text: &str) -> Runtime<State> {
    let folder = config_folder(name);
    fs::create_dir_all(&folder).expect("a folder");
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"40\">\
               <rect width=\"100\" height=\"40\" fill=\"#c00\"/></svg>";
    fs::write(folder.join("a.svg"), svg).expect("an image");
    let path = folder.join("doc.md");
    fs::write(&path, text).expect("a document");
    let mut s = opened(&path);
    s.images.start(Arc::new(|| {}));
    window(s)
}

/// The same with its pictures.
fn pictured(name: &str, text: &str) -> Runtime<State> {
    let mut rt = page(name, text);
    arrive(&mut rt);
    rt
}

fn arrive(rt: &mut Runtime<State>) {
    for _ in 0..2_000 {
        let mut has_arrived = false;
        rt.update(|s, _| has_arrived = s.images.take_arrived());
        settle(rt);
        if has_arrived {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("the picture does not arrive");
}

/// The picture that is a link.
fn badge(rt: &Runtime<State>) -> ElementInfo {
    let mut links = links_of(rt).into_iter();
    let is_badge = |e: &ElementInfo| e.text.is_none() && e.label.is_some();
    links.find(is_badge).expect("a badge")
}

fn point_at(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    settle(rt);
}

fn click_at(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.frame(1.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn press(rt: &mut Runtime<State>, key: Key) {
    let mods = Mods::default();
    rt.key(KeyEvent { key, mods });
    settle(rt);
}

/// The address in the box, if it is there.
fn boxed(rt: &Runtime<State>) -> Option<String> {
    let elements = rt.elements();
    let text = |key: &str| {
        let mut all = elements.iter().filter(|e| !e.exiting);
        all.find(|e| e.key.as_deref() == Some(key))
            .and_then(|e| e.text.clone())
    };
    let rest = text("link-box-rest")?;
    Some(text("link-box-site").unwrap_or_default() + &rest)
}

const BADGE: &str = "[![b](a.svg)](https://a.b/x)";

#[test]
fn a_badge_is_a_link() {
    let mut rt = pictured("badge", BADGE);
    let link = badge(&rt);
    assert_eq!(link.label.as_deref(), Some("b"));
    let at = centre(link.rect);
    click_at(&mut rt, at);
    assert_eq!(rt.take_url_requests(), ["https://a.b/x"]);
    rt.frame(1.0);
    rt.button_down(at.0, at.1, PointerButton::Middle);
    rt.button_up(at.0, at.1, PointerButton::Middle);
    settle(&mut rt);
    assert_eq!(rt.take_url_requests(), ["https://a.b/x"]);
    assert_eq!(rt.cursor(), Cursor::Pointer);

    assert_eq!(boxed(&rt).as_deref(), Some("https://a.b/x"));
    point_at(&mut rt, (at.0, at.1 + 300.0));
    assert_eq!(boxed(&rt), None, "the focus of a click opens no box");

    rt.secondary_down(at.0, at.1);
    rt.secondary_up(at.0, at.1);
    settle(&mut rt);
    assert!(rt.popup_menu().is_some());
    rt.resolve_popup(Some("open-link")).expect("in the menu");
    settle(&mut rt);
    assert_eq!(rt.take_url_requests(), ["https://a.b/x"]);
}

#[test]
fn a_badge_works_with_the_keys() {
    for key in [Key::Enter, Key::Text(" ".to_owned())] {
        let mut rt = pictured("badge-keys", BADGE);
        for _ in 0..40 {
            if !badge(&rt).focused {
                press(&mut rt, Key::Tab);
            }
        }
        assert!(badge(&rt).focused, "Tab reaches it");
        assert_eq!(boxed(&rt).as_deref(), Some("https://a.b/x"));
        press(&mut rt, key.clone());
        assert_eq!(rt.take_url_requests(), ["https://a.b/x"], "{key:?}");
    }
}

#[test]
fn the_box_goes_from_a_text_to_a_badge() {
    let text = format!("[text](https://a.b/text)\n\n{BADGE}\n");
    let mut rt = pictured("badge-box", &text);
    let (a, b) = (place_of(&rt, "text"), centre(badge(&rt).rect));
    for (at, address) in [(a, "text"), (b, "x"), (a, "text"), (b, "x")] {
        point_at(&mut rt, at);
        assert_eq!(boxed(&rt), Some(format!("https://a.b/{address}")));
    }
    point_at(&mut rt, (b.0, b.1 + 300.0));
    assert_eq!(boxed(&rt), None);
    let mut seen = Vec::new();
    for _ in 0..40 {
        press(&mut rt, Key::Tab);
        seen.extend(boxed(&rt));
    }
    let is_there = |address: &str| seen.contains(&format!("https://a.b/{address}"));
    assert!(is_there("text") && is_there("x"), "{seen:?}");
}

#[test]
fn the_box_stays_when_the_picture_arrives() {
    let mut rt = page("badge-arrives", BADGE);
    let at = place_of(&rt, "[image: b]");
    point_at(&mut rt, at);
    assert_eq!(boxed(&rt).as_deref(), Some("https://a.b/x"));
    arrive(&mut rt);
    assert_eq!(badge(&rt).label.as_deref(), Some("b"));
    assert_eq!(boxed(&rt).as_deref(), Some("https://a.b/x"));
}

#[test]
fn a_drag_over_a_badge_opens_nothing() {
    let mut rt = pictured("badge-drag", BADGE);
    let (x, y) = centre(badge(&rt).rect);
    for (across, down, opens) in [(3.5, 3.5, true), (30.0, 0.0, false), (0.0, 12.0, false)] {
        rt.frame(1.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_move(x + across, y + down);
        rt.pointer_up(x + across, y + down);
        settle(&mut rt);
        assert_eq!(rt.take_url_requests().len(), usize::from(opens), "{across}");
    }
}

#[test]
fn clicks_on_a_badge_count_while_another_button_is_held() {
    // So it is too when the system lost the release of that button.
    for button in [PointerButton::Secondary, PointerButton::Back] {
        let mut rt = pictured("badge-held", BADGE);
        let at = centre(badge(&rt).rect);
        rt.button_down(500.0, 400.0, button);
        for _ in 0..2 {
            click_at(&mut rt, at);
            assert_eq!(rt.take_url_requests(), ["https://a.b/x"], "{button:?}");
        }
    }
}

#[test]
fn a_hold_on_a_badge_opens_nothing_on_a_phone() {
    let mut rt = pictured("badge-hold", BADGE);
    rt.update(|s, _| s.phone = Some(Phone::default()));
    settle(&mut rt);
    let (x, y) = centre(badge(&rt).rect);
    for (id, time, opens) in [(1, 0.05, true), (2, 1.0, false), (3, 0.05, true)] {
        rt.frame(1.0);
        rt.touch(id, TouchPhase::Started, x, y, rt.clock());
        rt.frame(time);
        rt.touch(id, TouchPhase::Ended, x, y, rt.clock());
        settle(&mut rt);
        assert_eq!(rt.take_url_requests().len(), usize::from(opens), "{time}");
    }
}

#[test]
fn a_click_on_a_badge_takes_no_focus() {
    let far = "a\n\n".repeat(200);
    let text = format!("[![b](a.svg)](#x)\n\n{far}# X\n\n{far}");
    let mut rt = pictured("badge-focus", &text);
    let at = centre(badge(&rt).rect);
    click_at(&mut rt, at);
    assert_eq!(links_of(&rt).len(), 0, "the page is at the heading");
    assert!(!rt.elements().iter().any(|e| e.focused));
    press(&mut rt, Key::Text(" ".to_owned()));
    assert!(rt.popup_menu().is_none(), "the space bar presses no button");
}

#[test]
fn a_double_click_on_a_badge_is_one_click() {
    let text = format!(
        "[![b](a.svg)](#x)\n\n{BADGE}\n\n{}# X\n\n{BADGE}\n",
        "a\n\n".repeat(60)
    );
    for text in [BADGE, &text] {
        let mut rt = pictured("badge-double", text);
        let (x, y) = centre(badge(&rt).rect);
        rt.pointer_move(x, y);
        for _ in 0..3 {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.1);
        }
        let asked = usize::from(text == BADGE);
        assert_eq!(rt.take_url_requests().len(), asked, "{}", text.len());
    }
}

#[test]
fn a_badge_works_before_its_picture_is_there() {
    let mut rt = page("badge-early", BADGE);
    let at = place_of(&rt, "[image: b]");
    click_at(&mut rt, at);
    assert_eq!(rt.take_url_requests(), ["https://a.b/x"]);
}

#[test]
fn a_badge_without_an_alt_text_is_named_by_its_address() {
    let rt = pictured("badge-name", "[![](a.svg)](https://a.b/ü)");
    assert_eq!(badge(&rt).label.as_deref(), Some("https://a.b/%C3%BC"));
}

#[test]
fn badges_in_one_line_are_links_each() {
    let text = "[![one](a.svg)](https://a.b/1) [![two](a.svg)](https://a.b/2)";
    let mut rt = pictured("badge-line", text);
    let links = links_of(&rt);
    assert_eq!(links.len(), 2);
    for (link, address) in links.iter().zip(["https://a.b/1", "https://a.b/2"]) {
        click_at(&mut rt, centre(link.rect));
        assert_eq!(rt.take_url_requests(), [address]);
    }
}

#[test]
fn a_badge_in_an_item_and_a_quote_is_a_link() {
    let mut rt = pictured("badge-quote", &format!("> {BADGE}\n"));
    let at = centre(badge(&rt).rect);
    click_at(&mut rt, at);
    assert_eq!(rt.take_url_requests(), ["https://a.b/x"]);
}

#[test]
fn a_picture_without_a_link_is_none() {
    let mut rt = pictured("badge-none", "![b](a.svg)");
    let elements = rt.elements();
    let picture = elements.iter().find(|e| e.role == "image");
    let picture = picture.expect("a picture");
    assert_eq!(picture.label.as_deref(), Some("b"));
    let at = centre(picture.rect);
    for _ in 0..40 {
        press(&mut rt, Key::Tab);
        let elements = rt.elements();
        assert!(!elements.iter().any(|e| e.role == "image" && e.focused));
    }
    click_at(&mut rt, at);
    assert_eq!(rt.take_url_requests(), NO_ADDRESS);
}

#[test]
fn a_badge_is_no_link_in_edit_mode() {
    for text in [BADGE, &format!("| a | {BADGE} |\n|---|---|\n| c | d |\n")] {
        let mut rt = pictured("badge-edit", text);
        rt.update(|s, tx| set_mode(s, tx, Mode::Edit));
        settle(&mut rt);
        assert_eq!(links_of(&rt).len(), 0, "{text}");
        let elements = rt.elements();
        // A table shows the alt text, which starts on the left of its cell.
        let is_badge = |role: &str| matches!(role, "image" | "columnheader");
        let badge = elements.iter().find(|e| is_badge(e.role));
        let [x, y, _, height] = badge.expect("a badge").rect;
        let at = (x + 16.0, y + height / 2.0);
        click_at(&mut rt, at);
        assert_eq!(rt.take_url_requests(), NO_ADDRESS, "{text}");
    }
}

/// Both the picture that is all of a block, and one that is all of a cell.
#[test]
fn a_screen_reader_hears_of_the_pictures_in_edit_mode() {
    let text = "a\n\n![one](a.svg)\n\n- ![two](a.svg) ![three](a.svg)\n\n\
                | b | ![four](a.svg) |\n|---|---|\n| c | d |\n";
    let mut rt = pictured("told-edit", text);
    rt.update(|s, tx| set_mode(s, tx, Mode::Edit));
    settle(&mut rt);
    let tree = rt.accessibility_tree();
    let told = tree
        .nodes
        .iter()
        .flat_map(|(_, node)| [node.label(), node.value()]);
    let told: Vec<_> = told.flatten().collect();
    for alt in ["one", "two", "three", "four"] {
        assert!(
            told.iter().any(|name| name.contains(alt)),
            "{alt} in {told:?}"
        );
    }
}

/// With the focus on a button, Rune selects and copies all text that the mouse could select. Edit mode has none.
#[test]
fn select_all_beside_the_page_leaves_a_picture_in_a_table() {
    let mut rt = pictured(
        "all-edit",
        &format!("| a | {BADGE} |\n|---|---|\n| c | d |\n"),
    );
    rt.update(|s, tx| set_mode(s, tx, Mode::Edit));
    settle(&mut rt);
    let board = rune::clipboard::memory();
    board.set_text("old");
    rt.use_clipboard(&board);
    let elements = rt.elements();
    let is_button = |e: &&ElementInfo| e.key.as_deref() == Some("panel-toggle");
    let button = elements.iter().find(is_button).expect("a button").rect;
    click_at(&mut rt, centre(button));
    for key in ['a', 'c'] {
        rt.key(primary(key));
        settle(&mut rt);
    }
    assert_eq!(rt.selected_text(), None);
    let copied = board.content().expect("a text");
    assert_eq!(copied.text(), "old");
}
