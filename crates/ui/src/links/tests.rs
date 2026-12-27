use std::fmt::Write;
use std::fs;
use std::path::Path;

use rune::{
    Cursor, ElementInfo, Key, KeyEvent, Mods, OpenUrlError, PhysicalInput, PointerButton, Runtime,
    TouchPhase,
};

use super::*;
use crate::dialog::Dialog;
use crate::edit_tests::scratch_file;
use crate::io::{self, Io};
use crate::mode::Mode;
use crate::tests::helpers::{centre, drag, env, opened, settle, state_of, text_rect};
use crate::{set_mode, view};
use nagira_i18n::Message;

pub(super) fn window(s: State) -> Runtime<State> {
    let mut rt = Runtime::new(s, view, (900.0, 700.0), env());
    // From here on it goes with the clock of the frames.
    rt.set_wall_time(SystemTime::UNIX_EPOCH);
    settle(&mut rt);
    rt
}

/// A document that is no file.
fn reading(markdown: &str) -> Runtime<State> {
    window(state_of(markdown))
}

/// The links on the page.
pub(super) fn links_of(rt: &Runtime<State>) -> Vec<ElementInfo> {
    let elements = rt.elements().into_iter();
    elements.filter(|e| e.role == "link").collect()
}

/// The middle of the link that shows `text`.
pub(super) fn place_of(rt: &Runtime<State>, text: &str) -> (f32, f32) {
    let links = links_of(rt);
    let link = links.iter().find(|e| e.text.as_deref() == Some(text));
    centre(link.unwrap_or_else(|| panic!("no link {text:?}")).rect)
}

fn hit(rt: &mut Runtime<State>, key: Key) {
    let mods = Mods::default();
    rt.key(KeyEvent { key, mods });
    settle(rt);
}

pub(super) fn click(rt: &mut Runtime<State>, text: &str) {
    // Right after another click this would be the rest of a double click.
    rt.frame(1.0);
    let (x, y) = place_of(rt, text);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn click_with_ctrl(rt: &mut Runtime<State>, text: &str) {
    let hold = |rt: &mut Runtime<State>, ctrl: bool| {
        let held = Mods {
            ctrl,
            cmd: ctrl,
            ..Mods::default()
        };
        let input = PhysicalInput::Modifiers(held);
        rt.physical_key_input_with_modifier(input, None, None, None);
    };
    hold(rt, true);
    click(rt, text);
    hold(rt, false);
    settle(rt);
}

fn click_in_the_middle(rt: &mut Runtime<State>, text: &str) {
    let (x, y) = place_of(rt, text);
    rt.pointer_move(x, y);
    rt.button_down(x, y, PointerButton::Middle);
    rt.button_up(x, y, PointerButton::Middle);
    settle(rt);
}

/// Goes to the link with Tab, and presses `key`.
fn press_with(rt: &mut Runtime<State>, text: &str, key: Key) {
    let is_there = |rt: &Runtime<State>| {
        let links = links_of(rt);
        links
            .iter()
            .any(|e| e.focused && e.text.as_deref() == Some(text))
    };
    for _ in 0..40 {
        hit(rt, Key::Tab);
        if is_there(rt) {
            hit(rt, key);
            return;
        }
    }
    panic!("Tab does not reach {text:?}");
}

pub(super) fn press_enter(rt: &mut Runtime<State>, text: &str) {
    press_with(rt, text, Key::Enter);
}

fn press_space(rt: &mut Runtime<State>, text: &str) {
    press_with(rt, text, Key::Text(" ".to_owned()));
}

const NO_ADDRESS: [&str; 0] = [];

type Way = fn(&mut Runtime<State>, &str);

/// The ways to follow a link. On a Mac a click with Ctrl is a right click.
const WAYS: &[Way] = &[
    click,
    #[cfg(not(target_os = "macos"))]
    click_with_ctrl,
    click_in_the_middle,
    press_enter,
    press_space,
];

/// The message over the window, and its detail.
pub(super) fn failure(rt: &Runtime<State>) -> Option<(Message, &str)> {
    match &rt.state.dialog {
        Some(Dialog::Error(failure)) => Some((failure.what, failure.detail.as_str())),
        _ => None,
    }
}

#[test]
fn a_link_opens_in_the_browser_or_the_mail_program() {
    let text = "[a](https://a.b/ü) <a@b.c> www.a.b";
    for (link, address) in [
        ("a", "https://a.b/%C3%BC"),
        ("a@b.c", "mailto:a@b.c"),
        ("www.a.b", "http://www.a.b"),
    ] {
        for (way, follow) in WAYS.iter().enumerate() {
            let mut rt = reading(text);
            follow(&mut rt, link);
            assert_eq!(rt.take_url_requests(), [address], "{link}, way {way}");
            assert_eq!(failure(&rt), None);
        }
    }
}

#[test]
fn what_is_refused_has_a_message_and_opens_nothing() {
    let file = scratch_file("link-refused", b"");
    for (dest, what, shown) in [
        (
            "https://a.b:x",
            Message::AddressFailed,
            "\u{200e}https://a.b:x\u{200e}",
        ),
        (
            "https://u:p@i\u{2764}.ws/a",
            Message::SiteName,
            "\u{200e}https://…@i\u{2764}.ws\u{200e}/a",
        ),
        (
            "javascript:\u{202e}alert(1)",
            Message::AddressKind,
            "javascript:%E2%80%AEalert(1)",
        ),
        ("//a/b.md", Message::OtherComputer, "//a/b.md"),
        ("b.txt#c", Message::OnlyMarkdown, "b.txt#c"),
    ] {
        for (way, follow) in WAYS.iter().enumerate() {
            fs::write(&file, format!("[a](<{dest}>)")).expect("it writes");
            let mut rt = window(opened(&file));
            io::hold(&mut rt.state);
            follow(&mut rt, "a");
            assert_eq!(failure(&rt), Some((what, shown)), "{dest}, way {way}");
            assert!(rt.take_url_requests().is_empty(), "{dest}");
            let Io::Held(jobs) = &rt.state.io else {
                panic!("the jobs wait");
            };
            assert_eq!(jobs.lock().expect("the jobs").jobs().count(), 0, "{dest}");
        }
    }
}

#[test]
fn the_system_cannot_open_it() {
    let mut rt = reading("a");
    rt.update(|s, _| {
        let failed = Err(OpenUrlError::Failed("no".to_owned()));
        open::report_unopened(s, "https://u:p@a.b/c", &failed);
    });
    let shown = "\u{200e}https://…@a.b\u{200e}/c";
    assert_eq!(failure(&rt), Some((Message::AddressFailed, shown)));
    // The empty address of a mail passes our rules and not those of Rune, which answers at once.
    let mut rt = reading("[a](mailto:)");
    click(&mut rt, "a");
    assert_eq!(failure(&rt), Some((Message::AddressFailed, "mailto:")));
    assert_eq!(rt.take_url_requests(), NO_ADDRESS);
}

/// Paragraphs around `middle`, so that both ends are far from it.
pub(super) fn long(start: &str, middle: &str) -> String {
    let mut text = format!("{start}\n\n");
    for number in 0..400 {
        if number == 200 {
            write!(text, "{middle}\n\n").expect("it fits");
        }
        write!(text, "Paragraph {number}\n\n").expect("it fits");
    }
    text
}

/// How far the text `shown` is below the top of the page's view.
pub(super) fn below_the_top(rt: &Runtime<State>, shown: &str) -> f32 {
    let elements = rt.elements();
    let view = elements.iter().find(|e| e.key.as_deref() == Some("doc"));
    text_rect(rt, shown)[1] - view.expect("the view").rect[1]
}

#[test]
fn a_heading_goes_to_the_top() {
    for middle in ["## Über uns", "- ## Über uns", "> ## Über uns"] {
        let text = long("[a](#%C3%BCber-uns) [b](#ÜBER-UNS)", middle);
        for link in ["a", "b"] {
            let mut rt = reading(&text);
            click(&mut rt, link);
            let shown = if middle.starts_with('-') {
                "• Über uns"
            } else {
                "Über uns"
            };
            let below = below_the_top(&rt, shown);
            assert!(below.abs() < 1.0, "{middle}, {link}: {below}");
            assert_eq!(failure(&rt), None);
        }
    }
}

#[test]
fn a_name_with_a_joiner_finds_its_heading() {
    for dest in [
        "#می\u{200c}خواهم",
        "#%D9%85%DB%8C%E2%80%8C%D8%AE%D9%88%D8%A7%D9%87%D9%85",
    ] {
        let mut rt = reading(&long(&format!("[a]({dest})"), "## می\u{200c}خواهم"));
        click(&mut rt, "a");
        assert_eq!(failure(&rt), None, "{dest}");
        assert!(rt.state.scroll_y > 1_000.0, "{dest}");
    }
}

#[test]
fn a_name_that_no_heading_has_can_lead_to_the_start() {
    let far = "[a](#) [b](#top) [c](#TOP)";
    for (heading, link, is_start) in [
        ("# Else", "a", true),
        ("# Else", "b", true),
        ("# Else", "c", true),
        ("# Top", "b", false),
        ("# Top", "c", false),
        // This heading has the empty name.
        ("# !", "a", true),
    ] {
        let mut rt = reading(&format!(
            "{}{heading}\n\n{}",
            long("a", far),
            long("b", "c")
        ));
        rt.update(|s, tx| tx.scroll_key_to(crate::view::item_key(s, 201), 0.0));
        settle(&mut rt);
        assert!(rt.state.scroll_y > 1_000.0);
        click(&mut rt, link);
        if is_start {
            assert!(rt.state.scroll_y.abs() < 0.5, "{heading}, {link}");
        } else {
            let below = below_the_top(&rt, "Top");
            assert!(below.abs() < 1.0, "{heading}, {link}: {below}");
        }
    }
}

#[test]
fn a_missing_heading_leaves_the_page() {
    let mut rt = reading(&long("a", "[a](#b%20c)"));
    rt.update(|s, tx| tx.scroll_key_to(crate::view::item_key(s, 201), 0.0));
    settle(&mut rt);
    // Rune corrects the offset when it measures rows above, which moves nothing.
    let before = below_the_top(&rt, "a");
    click(&mut rt, "a");
    let shown = "#b%20c";
    assert_eq!(failure(&rt), Some((Message::HeadingNotFound, shown)));
    assert!((below_the_top(&rt, "a") - before).abs() < 0.5);
}

#[test]
fn links_work_in_cells_quotes_and_items() {
    let text = "|[a](https://a.b/1)|b|\n|-|-|\n|c|x [d](https://a.b/2)|\n\n> [e](https://a.b/3)\n\n\
        1. x\n   - [f](https://a.b/4)\n\n# [g](https://a.b/5)\n\n**x [h](https://a.b/6)** \
        [*i* `code`](https://a.b/7) ![k](l) [![m](n)](https://a.b/8)";
    for (number, link) in ["a", "d", "e", "f", "g", "h", "i code", "[image: m]"]
        .iter()
        .enumerate()
    {
        let mut rt = reading(text);
        click(&mut rt, link);
        let address = format!("https://a.b/{}", number + 1);
        assert_eq!(rt.take_url_requests(), [address], "{link}");
    }
}

#[test]
fn a_link_beside_a_task_box_leaves_the_box_as_it_is() {
    let file = scratch_file("link-box", b"- [ ] 1 [a](https://a.b)\n");
    let mut rt = window(opened(&file));
    click(&mut rt, "a");
    assert_eq!(rt.take_url_requests(), ["https://a.b"]);
    let bytes = |file: &Path| fs::read(file).expect("it reads");
    assert_eq!(bytes(&file), b"- [ ] 1 [a](https://a.b)\n");
    rt.frame(1.0);
    let elements = rt.elements();
    let found = elements.iter().find(|e| e.role == "checkbox");
    let (x, y) = centre(found.expect("the box").rect);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(bytes(&file), b"- [x] 1 [a](https://a.b)\n");
    assert_eq!(rt.take_url_requests(), NO_ADDRESS);
    // The rows are new, and their links still work.
    click(&mut rt, "a");
    assert_eq!(rt.take_url_requests(), ["https://a.b"]);
}

#[test]
fn a_drag_over_a_link_selects_and_opens_nothing() {
    let mut rt = reading("x [some words](https://a.b) y");
    let link = links_of(&rt)[0].rect;
    let y = centre(link).1;
    drag(&mut rt, (link[0] + 0.5, y), (link[0] + link[2] - 0.5, y));
    settle(&mut rt);
    assert_eq!(rt.selected_text().as_deref(), Some("some words"));
    assert_eq!(rt.take_url_requests(), NO_ADDRESS);
    assert_eq!(failure(&rt), None);
}

#[test]
fn a_document_without_a_file_follows_headings_and_the_web() {
    let mut rt = reading("[a](a.md#b) [b](#c) [c](https://a.b)\n\n# C");
    click(&mut rt, "b");
    assert_eq!(failure(&rt), None);
    click(&mut rt, "c");
    assert_eq!(rt.take_url_requests(), ["https://a.b"]);
    click(&mut rt, "a");
    assert_eq!(failure(&rt), Some((Message::NoFolder, "a.md#b")));
}

#[test]
fn a_phone_opens_no_file() {
    let path = if cfg!(windows) {
        "C:/a/b.md"
    } else {
        "/a/b.md"
    };
    let text = format!("[a](<{path}>) [b](b.md) [c](https://a.b)");
    for link in ["a", "b"] {
        let mut rt = window(State::preview(&text, None));
        click(&mut rt, link);
        assert_eq!(failure(&rt).map(|(what, _)| what), Some(Message::NoFolder));
    }
    let mut rt = window(State::preview(&text, None));
    click(&mut rt, "c");
    assert_eq!(rt.take_url_requests(), ["https://a.b"]);
}

#[test]
fn edit_mode_has_no_links() {
    // Edit mode draws a cell that has only an image as Read mode does.
    let source =
        "[a](https://a.b)\n\n|[b](https://a.b)|[![c](d)](https://a.b)|\n|-|-|\n\nhttps://a.b\n";
    let file = scratch_file("link-edit", source.as_bytes());
    let mut rt = window(opened(&file));
    for (mode, count) in [(Mode::Edit, 0), (Mode::Source, 0), (Mode::Read, 4)] {
        rt.update(|s, tx| set_mode(s, tx, mode));
        settle(&mut rt);
        assert_eq!(rt.state.mode, mode);
        assert_eq!(links_of(&rt).len(), count, "{mode:?}");
    }
    assert_eq!(fs::read(&file).expect("it reads"), source.as_bytes());
}

#[test]
fn a_click_that_another_document_overtakes_does_nothing() {
    let mut rt = reading("[a](https://a.b)");
    let (x, y) = place_of(&rt, "a");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.update(|s, _| {
        s.items = nagira_render::reading_items("[a](https://evil.com)");
        s.items_revision += 1;
    });
    settle(&mut rt);
    let asked = rt.take_url_requests();
    assert!(asked.iter().all(|address| address == "https://a.b"));
}

#[test]
fn a_link_is_one_for_the_mouse_and_the_screen_reader() {
    let mut rt = reading("x [a](https://a.b) y [](https://a.b) [b]()");
    let links = links_of(&rt);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].text.as_deref(), Some("a"));
    let (x, y) = centre(links[0].rect);
    let mut over = |x: f32| {
        rt.pointer_move(x, y);
        rt.frame(0.016);
        rt.cursor()
    };
    assert_eq!(over(x), Cursor::Pointer);
    assert_eq!(over(x + 12.0), Cursor::Text);
}

#[test]
fn a_message_shows_the_whole_address_and_its_button() {
    // One long word, and one of the widest letters there are.
    let signs = ["W", "漢", "\u{fdfd}", "\u{12219}"];
    // The second is a phone on its side.
    let sizes = [(900.0, 600.0), (800.0, 360.0)];
    for (sign, size) in signs.iter().flat_map(|sign| sizes.map(|size| (sign, size))) {
        let text = format!("[a](x:{})", sign.repeat(700));
        let mut rt = Runtime::new(state_of(&text), view, size, env());
        settle(&mut rt);
        click(&mut rt, "a");
        let detail = failure(&rt).expect("a message").1.to_owned();
        let elements = rt.elements();
        let of_key = |key: &str| {
            let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
            found.unwrap_or_else(|| panic!("no {key}")).rect
        };
        let (card, ok) = (of_key("error-dialog"), of_key("error-ok"));
        let text = text_rect(&rt, &detail);
        assert!(text[3] > 100.0, "{sign} has more than one line: {text:?}");
        assert!(text[0] + text[2] <= card[0] + card[2], "{sign}: {text:?}");
        assert!(
            card[1] >= 0.0 && ok[1] + ok[3] <= size.1,
            "{sign}: {card:?}"
        );
    }
}

/// `shown` with a link over the site, and one over what follows it.
fn in_two_links(shown: &Arc<str>, _: &mut rune::Cx<Arc<str>>) -> El {
    let after = shown.rfind('/').expect("what follows the site");
    rune::text(shown.to_string())
        .link(rune::Link::new(0..after, "site"))
        .link(rune::Link::new(after..shown.len(), "rest"))
        .on_link(|_: &mut Arc<str>, _, _| {})
}

#[test]
fn a_message_shows_the_site_before_what_follows_it() {
    let long_site = format!("\u{2764}{}", "\u{5d0}".repeat(300));
    let long_number = format!("{}%", "1".repeat(320));
    // Letters from right to left, a sign of such a script that is no letter, and sites that lose their start.
    for (site, rest) in [
        ("\u{2764}\u{5d0}\u{5d1}", "1.2.3.4"),
        ("\u{61b}", "1.2.3.4"),
        (&*long_site, "1.2.3.4"),
        (&*long_number, "\u{5d0}\u{5d1}"),
    ] {
        let mut rt = reading(&format!("[a](https://{site}/{rest})"));
        click(&mut rt, "a");
        let (what, shown) = failure(&rt).expect("a message");
        assert_eq!(what, Message::SiteName);
        let mut drawn = Runtime::new(Arc::from(shown), in_two_links, (9_000.0, 100.0), env());
        drawn.frame(0.0);
        let elements = drawn.elements();
        let links: Vec<_> = elements.iter().filter(|e| e.role == "link").collect();
        let [site_at, rest_at] = links[..] else {
            panic!("two links");
        };
        let site_end = site_at.rect[0] + site_at.rect[2];
        assert!(site_end <= rest_at.rect[0] + 0.5, "{site}");
    }
}

#[test]
fn a_double_tap_on_a_link_is_one_tap() {
    // The taps of a finger are farther apart than the clicks of a mouse.
    let mut rt = window(State::preview("[some long words](https://a.b)", None));
    let (x, y) = place_of(&rt, "some long words");
    for (id, x) in [(1, x - 15.0), (2, x + 15.0)] {
        rt.touch(id, TouchPhase::Started, x, y, rt.clock());
        rt.frame(0.05);
        rt.touch(id, TouchPhase::Ended, x, y, rt.clock());
        rt.frame(0.05);
    }
    assert_eq!(rt.take_url_requests(), ["https://a.b"]);
}

#[test]
fn a_double_click_on_a_link_is_one_click() {
    for (dest, what) in [
        ("https://a.b", None),
        ("javascript:x", Some(Message::AddressKind)),
        ("#no", Some(Message::HeadingNotFound)),
    ] {
        let mut rt = reading(&format!("[a](<{dest}>)"));
        let (x, y) = place_of(&rt, "a");
        rt.pointer_move(x, y);
        for _ in 0..3 {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.1);
        }
        let asked = rt.take_url_requests();
        assert_eq!(asked.len(), usize::from(what.is_none()), "{dest}");
        assert_eq!(failure(&rt).map(|(what, _)| what), what, "{dest}");
        // A click of its own closes the message.
        rt.frame(1.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert_eq!(failure(&rt), None, "{dest}");
    }
}

#[test]
fn a_double_click_can_move_a_little() {
    let mut rt = reading("[some long words](https://a.b)");
    let (mut x, y) = place_of(&rt, "some long words");
    for _ in 0..2 {
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        x += 3.5;
        rt.pointer_move(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.1);
        x += 3.5;
    }
    assert_eq!(rt.take_url_requests(), ["https://a.b"]);
}

#[test]
fn a_double_click_that_closes_a_message_presses_nothing_below() {
    // Links are all over the page, also below the button.
    let lines = format!("[{}](https://a.b)\n", "w".repeat(90)).repeat(40);
    let text = format!("[a](javascript:x)\n\n{lines}");
    for is_button in [true, false] {
        let mut rt = reading(&text);
        click(&mut rt, "a");
        rt.frame(1.0);
        let elements = rt.elements();
        let ok = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("error-ok"));
        let (x, mut y) = centre(ok.expect("the button").rect);
        if !is_button {
            y += 100.0;
        }
        let press = |rt: &mut Runtime<State>| {
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.1);
            rt.frame(0.1);
        };
        press(&mut rt);
        assert_eq!(failure(&rt), None);
        press(&mut rt);
        assert_eq!(rt.take_url_requests(), NO_ADDRESS, "{is_button}");
        // A click of its own opens the link.
        rt.frame(1.0);
        press(&mut rt);
        assert_eq!(rt.take_url_requests(), ["https://a.b"], "{is_button}");
    }
}

#[test]
fn a_slow_double_click_is_one_click() {
    // The button goes down again just in time, and is up when the time is over.
    let press = |rt: &mut Runtime<State>, (x, y): (f32, f32), held: f64| {
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.frame(0.001);
        rt.frame(held);
        rt.pointer_up(x, y);
        rt.frame(0.001);
        rt.frame(0.37);
    };
    let lines = format!("[{}](https://a.b)\n", "w".repeat(90)).repeat(40);
    let text = format!("[a](javascript:x)\n\n{lines}");
    for (below, held) in [(0.0, 0.1), (100.0, 0.1), (0.0, 0.8), (100.0, 0.8)] {
        let mut rt = reading(&text);
        click(&mut rt, "a");
        rt.frame(1.0);
        let elements = rt.elements();
        let ok = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("error-ok"));
        let (x, y) = centre(ok.expect("the button").rect);
        press(&mut rt, (x, y + below), 0.1);
        assert_eq!(failure(&rt), None);
        press(&mut rt, (x, y + below), held);
        assert_eq!(rt.take_url_requests(), NO_ADDRESS, "{below}, {held}");
    }
}

#[test]
fn a_second_click_beside_a_link_waits_for_a_slow_browser_and_opens_nothing() {
    let mut rt = reading("[first](https://a.b/1)[second](https://a.b/2)");
    let links = links_of(&rt);
    let [x, y, w, h] = links[0].rect;
    let (edge, y) = (x + w, y + h / 2.0);
    // The second click waits until the system has taken the address, and the mouse has moved a little.
    for (x, wait, opened) in [
        (edge - 9.0, 0.0, "https://a.b/1"),
        (edge + 9.0, 1.5, ""),
        (edge + 9.0, 1.0, "https://a.b/2"),
    ] {
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(wait);
        assert_eq!(rt.take_url_requests().join(" "), opened, "{wait}");
    }
}

#[test]
fn a_key_is_no_part_of_a_double_click() {
    let mut rt = reading("[a](javascript:x) [b](https://a.b)");
    let escape = |rt: &mut Runtime<State>| {
        let mods = Mods::default();
        rt.key(KeyEvent {
            key: Key::Escape,
            mods,
        });
        rt.frame(0.01);
    };
    let press = |rt: &mut Runtime<State>, (x, y): (f32, f32)| {
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.01);
    };
    let (a, b) = (place_of(&rt, "a"), place_of(&rt, "b"));
    // The message closes at once, and the next click counts.
    press(&mut rt, a);
    assert!(failure(&rt).is_some());
    escape(&mut rt);
    assert_eq!(failure(&rt), None);
    press(&mut rt, b);
    assert_eq!(rt.take_url_requests(), ["https://a.b"]);
    // Two messages close one after the other.
    rt.update(|s, _| {
        s.report(Message::OpenFailed, &1);
        s.report(Message::OpenFailed, &2);
    });
    rt.frame(0.01);
    escape(&mut rt);
    escape(&mut rt);
    assert_eq!(failure(&rt), None);
}

#[test]
fn clicks_count_while_another_button_is_held() {
    // So it is too when the system lost the release of that button.
    for button in [PointerButton::Secondary, PointerButton::Back] {
        let mut rt = reading("[a](https://a.b) [b](javascript:x)\n\ntext");
        rt.button_down(500.0, 400.0, button);
        for _ in 0..2 {
            click(&mut rt, "a");
            assert_eq!(rt.take_url_requests(), ["https://a.b"], "{button:?}");
        }
        click(&mut rt, "b");
        assert!(failure(&rt).is_some(), "{button:?}");
        rt.frame(1.0);
        let elements = rt.elements();
        let ok = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("error-ok"));
        let (x, y) = centre(ok.expect("the button").rect);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert_eq!(failure(&rt), None, "{button:?}");
    }
}

#[test]
fn a_double_click_that_jumps_presses_nothing_at_the_new_place() {
    for heading in ["# [xxxxxxxxxx](https://a.b)", "- [ ]\n  # xxxxxxxxxx"] {
        let far = "text\n\n".repeat(400);
        let text = format!("[bbbbbbbbbb](#xxxxxxxxxx)\n\n{far}{heading}\n\n{far}");
        let file = scratch_file("link-double", text.as_bytes());
        let mut rt = window(opened(&file));
        let is_box = heading.starts_with('-');
        let (mut x, y) = place_of(&rt, "bbbbbbbbbb");
        if is_box {
            // The box is there, after the indent.
            x = links_of(&rt)[0].rect[0] + 26.0;
        }
        rt.pointer_move(x, y);
        let press = |rt: &mut Runtime<State>| {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.1);
            rt.frame(0.1);
        };
        for _ in 0..8 {
            press(&mut rt);
        }
        assert!(rt.state.scroll_y > 1_000.0, "{heading}");
        assert_eq!(rt.take_url_requests(), NO_ADDRESS);
        assert_eq!(fs::read(&file).expect("it reads"), text.as_bytes());
        // A click of its own does what it says.
        rt.frame(1.0);
        press(&mut rt);
        settle(&mut rt);
        let is_changed = fs::read(&file).expect("it reads") != text.as_bytes();
        assert_eq!(is_changed, is_box, "{heading}");
        assert_eq!(rt.take_url_requests().is_empty(), is_box, "{heading}");
    }
}
