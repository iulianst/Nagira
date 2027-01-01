use std::fs;
use std::time::Duration;

use rune::clipboard::{self, MemoryClipboard};
use rune::{
    ClipboardContent, Key, KeyEvent, Mods, PopupEntry, PopupMenuRequest, Runtime, TouchPhase,
};

use super::*;
use crate::edit_tests::scratch_file;
use crate::links::tests::{links_of, place_of, window};
use crate::popup::open_menu;
use crate::tests::helpers::{centre, opened, primary, settle, state_of};

const NO_ADDRESS: [&str; 0] = [];

/// A page whose menus the window draws, or the system.
fn page(markdown: &str, is_drawn: bool) -> (Runtime<State>, MemoryClipboard) {
    window_with_menus(state_of(markdown), is_drawn)
}

fn window_with_menus(s: State, is_drawn: bool) -> (Runtime<State>, MemoryClipboard) {
    let mut rt = window(s);
    let board = clipboard::memory();
    rt.use_clipboard(&board);
    if is_drawn {
        rt.set_in_window_popup_menus(true);
        rt.set_on_popup_menu(Some(open_menu));
    }
    settle(&mut rt);
    (rt, board)
}

fn right_click(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.frame(0.0);
    rt.secondary_up(x, y);
    settle(rt);
}

fn press(rt: &mut Runtime<State>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    settle(rt);
}

/// The id, the name and whether it can be picked, of each item of the open menu.
fn items(rt: &Runtime<State>) -> Vec<(String, String, bool)> {
    let drawn = rt.state.popup.as_ref().filter(|request| request.is_open());
    let menu = drawn.map(PopupMenuRequest::menu).or(rt.popup_menu());
    let entries = menu.expect("the menu is open").entries().iter();
    let items = entries.filter_map(|entry| match entry {
        PopupEntry::Item(item) => Some((
            item.id().to_owned(),
            item.title().to_owned(),
            item.is_enabled(),
        )),
        _ => None,
    });
    items.collect()
}

fn ids(rt: &Runtime<State>) -> Vec<String> {
    items(rt).into_iter().map(|(id, ..)| id).collect()
}

fn pick(rt: &mut Runtime<State>, id: &str, is_drawn: bool) {
    if is_drawn {
        let (x, y) = centre(item_rect(rt, id));
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    } else {
        rt.resolve_popup(Some(id)).expect("it is in the menu");
    }
    settle(rt);
}

/// Where an item of the drawn menu is.
fn item_rect(rt: &Runtime<State>, id: &str) -> [f32; 4] {
    let key = format!("popup-item-{id}");
    let elements = rt.elements();
    let item = elements.iter().find(|e| e.key.as_deref() == Some(&key));
    item.expect("the item").rect
}

/// What the menu copies.
fn copied(board: &MemoryClipboard) -> ClipboardContent {
    board.content().expect("something is copied")
}

#[test]
fn the_menu_opens_and_copies_the_link() {
    for is_drawn in [false, true] {
        let text = "[a](https://u:p@a.b/ü) [b](https://a.b/&#10;x)";
        let (mut rt, board) = page(text, is_drawn);
        let at = place_of(&rt, "a");
        right_click(&mut rt, at);
        let name = |message| rt.state.localizer.text(message).clone();
        let open = name(Message::OpenLink);
        let copy = name(Message::CopyLinkAddress);
        let shown = items(&rt);
        assert_eq!(shown[0], (OPEN.to_owned(), open, true));
        assert_eq!(shown[1], (COPY_ADDRESS.to_owned(), copy, true));
        assert_eq!(ids(&rt), [OPEN, COPY_ADDRESS, COPY, SELECT_ALL]);
        pick(&mut rt, COPY_ADDRESS, is_drawn);
        assert_eq!(copied(&board).text(), "https://u:p@a.b/%C3%BC");
        assert_eq!(rt.take_url_requests(), NO_ADDRESS, "copying opens nothing");

        let at = place_of(&rt, "b");
        right_click(&mut rt, at);
        pick(&mut rt, COPY_ADDRESS, is_drawn);
        assert_eq!(copied(&board).text(), "https://a.b/%0Ax");
        right_click(&mut rt, at);
        pick(&mut rt, OPEN, is_drawn);
        assert_eq!(rt.take_url_requests(), ["https://a.b/%0Ax"]);
    }
}

#[test]
fn the_menu_is_of_the_link_that_was_clicked() {
    let links = (0..80).map(|n| format!("[link {n}](https://a.b/{n})"));
    let markdown = links.collect::<Vec<_>>().join("\n\n");
    for is_drawn in [false, true] {
        let (mut rt, board) = page(&markdown, is_drawn);
        let (x, y) = place_of(&rt, "link 0");
        rt.pointer_move(x, y);
        settle(&mut rt);
        let at = place_of(&rt, "link 2");
        right_click(&mut rt, at);
        pick(&mut rt, COPY_ADDRESS, is_drawn);
        assert_eq!(copied(&board).text(), "https://a.b/2", "after a move");

        // The page moves below the mouse, which rests, until another link is there.
        let below = |rt: &Runtime<State>| {
            let links = links_of(rt).into_iter();
            let mut under = links.filter(|e| {
                let [x, y, w, h] = e.rect;
                (x..x + w).contains(&at.0) && (y..y + h).contains(&at.1)
            });
            under.next().and_then(|e| e.text)
        };
        let mut text = None;
        for _ in 0..40 {
            rt.wheel(at.0, at.1, -7.0);
            rt.frame(0.0);
            text = below(&rt).filter(|text| text != "link 2");
            if text.is_some() {
                break;
            }
        }
        let text = text.expect("another link comes under the mouse");
        rt.secondary_down(at.0, at.1);
        rt.secondary_up(at.0, at.1);
        settle(&mut rt);
        pick(&mut rt, COPY_ADDRESS, is_drawn);
        let address = text.replace("link ", "https://a.b/");
        assert_eq!(copied(&board).text(), address, "after a scroll");
    }
}

/// Opens the menu of the link `a` and returns whether Copy can be picked.
fn offers_copy(rt: &mut Runtime<State>) -> bool {
    let at = place_of(rt, "a");
    right_click(rt, at);
    let copy = items(rt).into_iter().find(|(id, ..)| id == COPY);
    copy.expect("Copy").2
}

#[test]
fn copy_takes_the_selection_in_all_formats() {
    let text = "**bold** [a](https://a.b) end\n\n| head |\n|---|\n| cell |\n";
    for is_drawn in [false, true] {
        let (mut rt, board) = page(text, is_drawn);
        let close = |rt: &mut Runtime<State>| {
            if is_drawn {
                press(rt, Key::Escape, Mods::default());
            } else {
                rt.resolve_popup(None).expect("it closes");
            }
        };
        assert!(!offers_copy(&mut rt), "nothing is selected");
        close(&mut rt);
        let elements = rt.elements();
        let cell = elements.iter().find(|e| e.text.as_deref() == Some("cell"));
        let (x, y) = centre(cell.expect("the cell").rect);
        for (clicks, is_offered) in [(1, false), (2, true)] {
            rt.frame(1.0);
            rt.pointer_move(x, y);
            for _ in 0..clicks {
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
            }
            settle(&mut rt);
            let selected = rt.selected_text();
            assert_eq!(selected.as_deref(), is_offered.then_some("cell"));
            assert_eq!(offers_copy(&mut rt), is_offered, "{clicks} clicks");
            close(&mut rt);
        }

        press(&mut rt, Key::Command('a'), primary('a').mods);
        press(&mut rt, Key::Command('c'), primary('c').mods);
        let by_keys = copied(&board);
        board.set_text("");
        assert!(offers_copy(&mut rt), "all is selected");
        pick(&mut rt, COPY, is_drawn);
        let by_menu = copied(&board);
        assert_eq!(by_menu.text(), by_keys.text());
        assert_eq!(by_menu.html(), by_keys.html());
        assert!(by_menu.html().is_some());
    }
}

#[test]
fn copy_knows_a_selection_that_starts_and_ends_far_away() {
    let lines = "line\n\n".repeat(5_000);
    let (mut rt, _board) = page(&format!("{lines}[a](https://a.b)\n\n{lines}"), false);
    press(&mut rt, Key::Command('a'), primary('a').mods);
    rt.update(|s, tx| tx.scroll_to_y("doc", s.scroll_max_y / 2.0));
    settle(&mut rt);
    // It is near the view, but not always in it.
    let (_, y) = place_of(&rt, "a");
    rt.wheel(450.0, 400.0, 400.0 - y);
    settle(&mut rt);
    assert!(offers_copy(&mut rt));
}

/// Two texts beside each other get a tab between them. A row that was just built was taken for one of these.
#[test]
fn copy_has_a_line_for_each_paragraph_far_beyond_the_view() {
    let (mut rt, board) = page(&"line *e*\n\n".repeat(300), false);
    rt.key(primary('a'));
    settle(&mut rt);
    rt.wheel(450.0, 350.0, -2_000.0);
    settle(&mut rt);
    let on_a_paragraph = (290.0, 300.0);
    right_click(&mut rt, on_a_paragraph);
    pick(&mut rt, COPY, false);
    assert_eq!(copied(&board).text(), ["line e"; 300].join("\n"));
}

#[test]
fn a_task_box_has_copy_and_select_all() {
    let text = "- [ ] one\n";
    for is_drawn in [false, true] {
        let file = scratch_file("menu-box", text.as_bytes());
        let (mut rt, _board) = window_with_menus(opened(&file), is_drawn);
        let elements = rt.elements();
        let task = elements.iter().find(|e| e.role == "checkbox");
        let at = centre(task.expect("a box").rect);
        right_click(&mut rt, at);
        assert_eq!(ids(&rt), [COPY, SELECT_ALL]);
        pick(&mut rt, SELECT_ALL, is_drawn);
        assert!(rt.selected_text().is_some_and(|text| text.contains("one")));
        assert_eq!(fs::read_to_string(&file).expect("it reads"), text);
    }
}

#[test]
fn the_menu_key_opens_the_menu_of_the_focused_link() {
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    for is_drawn in [false, true] {
        for (key, mods) in [
            (Key::ContextMenu, Mods::default()),
            (Key::Function(10), shift),
        ] {
            let (mut rt, board) = page("[a](https://a.b/1) [b](https://a.b/2)", is_drawn);
            let is_on_b = |rt: &Runtime<State>| {
                let links = links_of(rt);
                links
                    .iter()
                    .any(|e| e.focused && e.text.as_deref() == Some("b"))
            };
            for _ in 0..40 {
                if !is_on_b(&rt) {
                    press(&mut rt, Key::Tab, Mods::default());
                }
            }
            assert!(is_on_b(&rt), "Tab reaches the link");
            press(&mut rt, key.clone(), mods);
            pick(&mut rt, COPY_ADDRESS, is_drawn);
            assert_eq!(copied(&board).text(), "https://a.b/2", "{key:?}");
        }
    }
}

/// What two rectangles share, if that is enough to click on.
fn shared(a: [f32; 4], b: [f32; 4]) -> Option<[f32; 4]> {
    let (left, top) = (a[0].max(b[0]), a[1].max(b[1]));
    let width = (a[0] + a[2]).min(b[0] + b[2]) - left;
    let height = (a[1] + a[3]).min(b[1] + b[3]) - top;
    (width > 4.0 && height > 4.0).then_some([left, top, width, height])
}

#[test]
fn a_double_click_in_the_menu_presses_nothing_below() {
    let links = format!("[{}](https://a.b/below)\n\n", "w".repeat(60)).repeat(30);
    let tasks = "- [ ] x\n".repeat(30);
    for (id, below) in [
        (OPEN, &links),
        (COPY_ADDRESS, &links),
        (OPEN, &tasks),
        (COPY_ADDRESS, &tasks),
    ] {
        let text = format!("[a](https://a.b/top)\n\n{below}");
        let file = scratch_file("menu-double", text.as_bytes());
        let (mut rt, _board) = window_with_menus(opened(&file), true);
        let is_on_box = below == &tasks;
        let role = if is_on_box { "checkbox" } else { "link" };
        let elements = rt.elements().into_iter();
        let below = elements.filter(|e| e.role == role && e.text.as_deref() != Some("a"));
        let below: Vec<[f32; 4]> = below.map(|e| e.rect).collect();
        let at = place_of(&rt, "a");
        right_click(&mut rt, at);
        let item = item_rect(&rt, id);
        let mut shared = below.into_iter().filter_map(|rect| shared(item, rect));
        let (x, y) = centre(shared.next().expect("one is below"));
        rt.pointer_move(x, y);
        for _ in 0..2 {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.1);
        }
        settle(&mut rt);
        let opened: &[&str] = if id == OPEN {
            &["https://a.b/top"]
        } else {
            &[]
        };
        assert_eq!(rt.take_url_requests(), opened, "{id}");
        let is_kept = || fs::read_to_string(&file).expect("it reads") == text;
        assert!(is_kept(), "{id}");

        rt.frame(1.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        let is_followed = rt.take_url_requests() == ["https://a.b/below"];
        assert_eq!(
            (is_followed, is_kept()),
            (!is_on_box, !is_on_box),
            "{id}: later"
        );
    }
}

#[test]
fn open_link_does_nothing_once_another_document_came() {
    let (mut rt, _board) = page("[a](https://a.b)", false);
    let at = place_of(&rt, "a");
    right_click(&mut rt, at);
    rt.state.items_revision += 1;
    pick(&mut rt, OPEN, false);
    assert_eq!(rt.take_url_requests(), NO_ADDRESS);
}

#[test]
fn a_phone_has_no_menu_of_links() {
    let mut rt = window(State::preview("[word](https://a.b) more", None));
    let (x, y) = place_of(&rt, "word");
    rt.touch(1, TouchPhase::Started, x, y, rt.clock());
    for _ in 0..20 {
        rt.frame(0.1);
    }
    rt.touch(1, TouchPhase::Ended, x, y, rt.clock());
    settle(&mut rt);
    assert_eq!(rt.selected_text().as_deref(), Some("word"));
    assert_eq!(rt.take_url_requests(), NO_ADDRESS);
}

#[test]
fn a_double_click_in_the_menu_of_the_system_presses_nothing_below() {
    let below = "w".repeat(60);
    let text = format!("[a](https://a.b/top)\n\n[{below}](https://a.b/below)");
    for frames_between in [0, 1] {
        let (mut rt, _board) = page(&text, false);
        let at = place_of(&rt, "a");
        right_click(&mut rt, at);
        let (x, y) = place_of(&rt, &below);
        // The menu is open for so long, and no frame comes meanwhile.
        rt.advance_wall_time(Duration::from_millis(1500));
        rt.resolve_popup(Some(COPY_ADDRESS))
            .expect("it is in the menu");
        for _ in 0..frames_between {
            rt.frame(0.1);
        }
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert_eq!(rt.take_url_requests(), NO_ADDRESS, "{frames_between}");

        rt.frame(1.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert_eq!(rt.take_url_requests(), ["https://a.b/below"]);
    }
}

#[test]
fn a_double_click_on_open_presses_nothing_below_when_the_browser_is_slow() {
    let below = "w".repeat(60);
    let text = format!("[a](https://a.b/top)\n\n[{below}](https://a.b/below)");
    for is_drawn in [false, true] {
        let (mut rt, _board) = page(&text, is_drawn);
        let at = place_of(&rt, "a");
        right_click(&mut rt, at);
        if is_drawn {
            let (x, y) = centre(item_rect(&rt, OPEN));
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.0);
        } else {
            rt.resolve_popup(Some(OPEN)).expect("it is in the menu");
        }
        // The system hands over the address for so long, and the second click waits.
        rt.advance_wall_time(Duration::from_millis(1500));
        let (x, y) = place_of(&rt, &below);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert_eq!(rt.take_url_requests(), ["https://a.b/top"], "{is_drawn}");

        rt.frame(1.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert_eq!(rt.take_url_requests(), ["https://a.b/below"], "{is_drawn}");
    }
}

#[test]
fn a_double_click_in_the_menu_of_a_text_presses_nothing_below() {
    for (id, is_drawn) in [
        (SELECT_ALL, false),
        (SELECT_ALL, true),
        (COPY, false),
        (COPY, true),
    ] {
        let below = format!("[{}](https://a.b/below)\n\n", "w".repeat(60)).repeat(10);
        let (mut rt, board) = page(&format!("text\n\n{below}"), is_drawn);
        press(&mut rt, Key::Command('a'), primary('a').mods);
        let elements = rt.elements();
        let text = elements.iter().find(|e| e.text.as_deref() == Some("text"));
        // On the word, which is all of the text: beside it, a Mac selects only that word.
        let [x, y, ..] = text.expect("the text").rect;
        right_click(&mut rt, (x + 4.0, y + 4.0));
        assert_eq!(ids(&rt), [COPY, SELECT_ALL]);
        let (x, y) = if is_drawn {
            let item = item_rect(&rt, id);
            let links = elements.iter().filter(|e| e.role == "link");
            let mut shared = links.filter_map(|link| shared(item, link.rect));
            centre(shared.next().expect("a link is below"))
        } else {
            let link = elements.iter().find(|e| e.role == "link");
            centre(link.expect("a link").rect)
        };
        rt.pointer_move(x, y);
        if is_drawn {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
        } else {
            rt.advance_wall_time(Duration::from_millis(1500));
            rt.resolve_popup(Some(id)).expect("it is in the menu");
        }
        // What a drawn menu picks is heard a frame later, and its keys come after that.
        for _ in 0..4 {
            rt.frame(0.03);
        }
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert_eq!(rt.take_url_requests(), NO_ADDRESS, "{id} {is_drawn}");
        if id == COPY {
            assert!(copied(&board).text().starts_with("text\n"), "{is_drawn}");
        }

        rt.advance_wall_time(Duration::from_secs(1));
        rt.frame(1.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        let opened = rt.take_url_requests();
        assert_eq!(opened, ["https://a.b/below"], "{id} {is_drawn}: later");
    }
}

#[test]
fn the_focus_stays_on_the_link_after_its_menu() {
    let in_text = "[a](https://a.b/1) [b](https://a.b/2)";
    let in_cell = "| [a](https://a.b/1) | [c](https://a.b/3) [b](https://a.b/2) |\n|---|---|\n";
    for (markdown, is_drawn) in [
        (in_text, false),
        (in_text, true),
        (in_cell, false),
        (in_cell, true),
    ] {
        for picked in [None, Some(COPY_ADDRESS), Some(SELECT_ALL)] {
            let (mut rt, _board) = page(markdown, is_drawn);
            let is_on_b = |rt: &Runtime<State>| {
                let mut links = links_of(rt).into_iter();
                links.any(|e| e.focused && e.text.as_deref() == Some("b"))
            };
            for _ in 0..40 {
                if !is_on_b(&rt) {
                    press(&mut rt, Key::Tab, Mods::default());
                }
            }
            press(&mut rt, Key::ContextMenu, Mods::default());
            match picked {
                Some(id) => pick(&mut rt, id, is_drawn),
                None if is_drawn => press(&mut rt, Key::Escape, Mods::default()),
                None => rt.resolve_popup(None).expect("it closes"),
            }
            settle(&mut rt);
            assert!(is_on_b(&rt), "{markdown}, {is_drawn}, {picked:?}");
            press(&mut rt, Key::Enter, Mods::default());
            assert_eq!(rt.take_url_requests(), ["https://a.b/2"]);
        }
    }
}

#[test]
fn a_click_long_after_a_pick_opens_the_link() {
    let below = "w".repeat(60);
    let text = format!("[a](https://a.b/top)\n\n[{below}](https://a.b/below)");
    for is_drawn in [false, true] {
        for id in [COPY_ADDRESS, SELECT_ALL] {
            let (mut rt, _board) = page(&text, is_drawn);
            let at = place_of(&rt, "a");
            right_click(&mut rt, at);
            // Frames come only as long as Rune asks for them.
            if is_drawn {
                let (x, y) = centre(item_rect(&rt, id));
                rt.pointer_move(x, y);
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
            } else {
                rt.resolve_popup(Some(id)).expect("it is in the menu");
            }
            let mut time = 0.0;
            while rt.frame(time) || rt.next_wake().is_some_and(|wake| wake.is_zero()) {
                time = 1.0 / 120.0;
            }

            let (x, y) = place_of(&rt, &below);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(3.0);
            settle(&mut rt);
            let opened = rt.take_url_requests();
            assert_eq!(opened, ["https://a.b/below"], "{is_drawn}, {id}");
        }
    }
}
