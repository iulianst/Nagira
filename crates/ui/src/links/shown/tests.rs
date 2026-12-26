use std::fmt::Write;

use rune::{ElementInfo, Key, KeyEvent, Mods, Runtime};

use crate::edit_tests::scratch_file;
use crate::links::tests::{click, links_of, long, place_of, window};
use crate::mode::Mode;
use crate::tests::helpers::{centre, env, opened, settle, state_of};
use crate::{State, set_mode, view};

/// A document that is no file.
fn reading(markdown: &str) -> Runtime<State> {
    window(state_of(markdown))
}

fn element(rt: &Runtime<State>, key: &str) -> Option<ElementInfo> {
    let elements = rt.elements().into_iter();
    elements
        .filter(|e| !e.exiting)
        .find(|e| e.key.as_deref() == Some(key))
}

/// The address in the box, if there is one.
fn shown(rt: &Runtime<State>) -> Option<String> {
    element(rt, "link-box")?;
    let part = |key: &str| element(rt, key).and_then(|e| e.text).unwrap_or_default();
    Some(part("link-box-site") + &part("link-box-rest"))
}

fn rect_of(rt: &Runtime<State>, key: &str) -> [f32; 4] {
    element(rt, key).unwrap_or_else(|| panic!("no {key}")).rect
}

fn point_at(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    settle(rt);
}

fn hover(rt: &mut Runtime<State>, link: &str) {
    let place = place_of(rt, link);
    point_at(rt, place);
}

fn tab(rt: &mut Runtime<State>) {
    let mods = Mods::default();
    rt.key(KeyEvent {
        key: Key::Tab,
        mods,
    });
    settle(rt);
}

#[test]
fn the_box_shows_the_address_under_the_mouse() {
    let text = long(
        "[a](b.md#c) [b](https://a.b/ü) x\n\n[c](#d) y\n\n|[d](e:f)|[g](#h)|\n|-|-|",
        "x",
    );
    let file = scratch_file("box", text.as_bytes());
    let mut rt = window(opened(&file));
    assert_eq!(shown(&rt), None);
    // To the next link in the same text, in another one, and in another cell.
    for (link, address) in [
        ("a", "b.md#c"),
        ("b", "https://a.b/%C3%BC"),
        ("c", "#d"),
        ("d", "e:f"),
        ("g", "#h"),
        ("a", "b.md#c"),
    ] {
        hover(&mut rt, link);
        assert_eq!(shown(&rt).as_deref(), Some(address));
    }
    // Beside it.
    let (x, y) = place_of(&rt, "a");
    point_at(&mut rt, (x, y + 300.0));
    assert_eq!(shown(&rt), None);
    // The link goes away from the mouse.
    hover(&mut rt, "a");
    rt.wheel(x, y, -400.0);
    settle(&mut rt);
    assert_eq!(shown(&rt), None);
    rt.wheel(x, y, 4_000.0);
    settle(&mut rt);
    // Rune waits a moment before it asks what came under a mouse that rests.
    rt.frame(0.5);
    settle(&mut rt);
    assert_eq!(shown(&rt).as_deref(), Some("b.md#c"));
    for mode in [Mode::Edit, Mode::Source] {
        rt.update(move |s, tx| set_mode(s, tx, mode));
        settle(&mut rt);
        assert_eq!(shown(&rt), None, "{mode:?}");
    }
    rt.update(|s, tx| set_mode(s, tx, Mode::Read));
    settle(&mut rt);
    assert_eq!(shown(&rt).as_deref(), Some("b.md#c"));
    // Another document, first with nothing there and then with another link.
    for (text, address) in [("x", None), ("[a](https://e.f)", Some("https://e.f"))] {
        rt.update(move |s, _| {
            s.items = nagira_render::reading_items(text);
            s.items_revision += 1;
        });
        settle(&mut rt);
        assert_eq!(shown(&rt).as_deref(), address);
    }
}

#[test]
fn the_box_shows_the_address_of_the_focused_link() {
    let mut rt = reading("[a](#b) x\n\n[c](#d)\n\n- [e](#f)");
    for address in ["#b", "#d", "#f"] {
        while links_of(&rt).iter().all(|e| !e.focused) {
            tab(&mut rt);
        }
        assert_eq!(shown(&rt).as_deref(), Some(address));
        tab(&mut rt);
    }
    // The mouse counts more.
    let mut rt = reading("[a](#b) x\n\n[c](#d)");
    while links_of(&rt).iter().all(|e| !e.focused) {
        tab(&mut rt);
    }
    hover(&mut rt, "c");
    assert_eq!(shown(&rt).as_deref(), Some("#d"));
    let (x, y) = place_of(&rt, "c");
    point_at(&mut rt, (x, y + 300.0));
    assert_eq!(shown(&rt).as_deref(), Some("#b"));
    rt.update(|_, tx| tx.blur());
    settle(&mut rt);
    assert_eq!(shown(&rt), None);
}

#[test]
fn the_box_shows_what_a_click_sends() {
    for dest in [
        "HTTPS://a.b/ü c",
        "https://a.b/[1]{id}|\\\\x\"^",
        "https://a.b/100%?q=%41+'(*~#é",
        "https://münchen.de",
        "https://उदाहरण.भारत/",
        "https://[2001:db8::7]",
        "https://user:pass@a.b/x@y",
        "https://a.b:0080/",
        "https://a.b?x",
        "mailto:a@b.c?attach=/etc/passwd&body=x%0Ay",
        "mailto:ü@b.c?subject={x}",
    ] {
        let mut rt = reading(&format!("[a](<{dest}>)"));
        hover(&mut rt, "a");
        let in_box = shown(&rt).expect("a box");
        click(&mut rt, "a");
        let asked = rt.take_url_requests();
        let [asked] = asked.as_slice() else {
            panic!("{dest} opens once: {asked:?}");
        };
        assert_eq!(in_box, asked.replace("user:pass@", "…@"), "{dest}");
    }
}

#[test]
fn the_site_is_always_seen() {
    let long_rest = format!("https://a.b/{}", "x".repeat(8_000));
    let long_site = format!("https://{}.evil.com/x", "a.".repeat(120));
    for (dest, site) in [
        (&*long_rest, "https://a.b"),
        (&*long_site, &long_site[..long_site.len() - 2]),
        (
            "https://\u{5d0}\u{5d1}\u{5d2}.com/1/\u{5d0}",
            "https://\u{5d0}\u{5d1}\u{5d2}.com",
        ),
        ("https://good.com@evil.com", "https://…@evil.com"),
        ("https://good.com:80@evil.com/a", "https://…@evil.com"),
        ("https://\u{2764}\u{5d0}/1", "https://\u{2764}\u{5d0}"),
    ] {
        for width in [900.0, 320.0] {
            let mut rt = Runtime::new(
                state_of(&format!("[a](<{dest}>)")),
                view,
                (width, 700.0),
                env(),
            );
            settle(&mut rt);
            hover(&mut rt, "a");
            let part = element(&rt, "link-box-site").expect("the site");
            assert_eq!(part.text.as_deref(), Some(site), "{width}");
            let outer = rect_of(&rt, "link-box");
            let of_part = part.rect;
            assert!(
                (of_part[0] - outer[0]).abs() < 12.0,
                "{site}: {of_part:?} in {outer:?}"
            );
            let rest = rect_of(&rt, "link-box-rest");
            assert!(
                rest[0] >= of_part[0] + of_part[2] - 0.5,
                "{site}: {rest:?} beside {of_part:?} in {outer:?}"
            );
            assert!(
                of_part[0] + of_part[2] <= outer[0] + outer[2] + 0.5,
                "{site}: {of_part:?} in {outer:?}"
            );
            // It has the room that it needs, or all of the box.
            let is_whole = of_part[2] >= natural_width(site) - 0.5;
            let fills = outer[2] - of_part[2] < 24.0;
            assert!(
                is_whole || fills,
                "{site}, {width}: {of_part:?} in {outer:?}"
            );
            // One line.
            assert!(outer[3] < 32.0, "{outer:?}");
        }
    }
}

/// The signs of the site in the box, from the left to the right as they are drawn.
fn drawn_site(rt: &Runtime<State>) -> String {
    let part = element(rt, "link-box-site").expect("the site");
    let [left, top, width, height] = part.rect;
    let text = part.text.expect("a text");
    let steps = (0..(width * 2.0) as usize).map(|step| left + 0.25 + step as f32 / 2.0);
    let y = top + height / 2.0;
    let mut places: Vec<usize> = steps
        .filter_map(|x| rt.text_offset_at("link-box-site", x, y))
        .collect();
    places.dedup();
    let signs = places.iter().filter_map(|at| text[*at..].chars().next());
    signs.collect()
}

#[test]
fn a_site_without_its_start_still_ends_at_the_right() {
    let long = "\u{5d0}\u{5d1}.".repeat(150);
    let narrow = "l.".repeat(130);
    for site in [
        format!("https://{long}good.com.\u{5d1}.evil.com"),
        // What is left of it starts with a letter that is read from right to left.
        format!("https://{long}good.com.\u{5d1}.{narrow}evil.com"),
    ] {
        // Cut by the width, and only by the number of its letters.
        for width in [900.0, 2_600.0] {
            let s = state_of(&format!("[a](<{site}/x>)"));
            let mut rt = Runtime::new(s, view, (width, 700.0), env());
            settle(&mut rt);
            hover(&mut rt, "a");
            let drawn = drawn_site(&rt);
            assert!(drawn.ends_with(".evil.com"), "{width}: {drawn}");
        }
    }
}

/// How wide a site is where there is room for all of it.
fn natural_width(site: &str) -> f32 {
    let shape = |site: &String, _: &mut rune::Cx<String>| {
        rune::row().child(
            rune::text(site.clone())
                .key("site")
                .font(rune::tok::type_::LABEL)
                .max_lines(1),
        )
    };
    let mut rt = Runtime::new(site.to_owned(), shape, (9_000.0, 100.0), env());
    rt.frame(0.0);
    let elements = rt.elements();
    let found = elements.iter().find(|e| e.key.as_deref() == Some("site"));
    found.expect("the site").rect[2]
}

#[test]
fn the_box_is_as_wide_as_the_page_at_most() {
    for (width, is_open) in [(900.0, true), (900.0, false), (320.0, true), (320.0, false)] {
        for dest in ["https://a.b/", "javascript:", "#"] {
            let mut s = state_of(&format!("[a]({dest}{})", "x".repeat(3_000)));
            s.panel_open = is_open;
            let mut rt = Runtime::new(s, view, (width, 700.0), env());
            settle(&mut rt);
            if links_of(&rt).iter().all(|e| e.rect[0] > width - 4.0) {
                continue;
            }
            hover(&mut rt, "a");
            let (outer, page) = (rect_of(&rt, "link-box"), rect_of(&rt, "doc-area"));
            let what = format!("{dest}, {width}, {is_open}: {outer:?} in {page:?}");
            assert!((outer[0] - page[0]).abs() < 0.5, "{what}");
            assert!((outer[2] - page[2]).abs() < 0.5, "{what}");
            assert!(
                (outer[1] + outer[3] - page[1] - page[3]).abs() < 0.5,
                "{what}"
            );
            assert!(outer[3] < 32.0, "{what}");
        }
    }
}

#[test]
fn the_box_moves_away_from_the_mouse() {
    let mut text = String::new();
    for number in 0..200 {
        write!(text, "[link {number}](https://a.b/{number})\n\n").expect("it fits");
    }
    let mut rt = reading(&text);
    let page = rect_of(&rt, "doc-area");
    let bottom = page[1] + page[3];
    let links = links_of(&rt);
    let low = links.iter().rfind(|e| centre(e.rect).1 < bottom - 4.0);
    let low = low.expect("a link").text.clone().expect("a text");
    let place = place_of(&rt, &low);
    assert!(place.1 > bottom - 40.0, "it is in the corner");
    point_at(&mut rt, place);
    let outer = rect_of(&rt, "link-box");
    assert!((outer[0] + outer[2] - page[0] - page[2]).abs() < 0.5);
    click(&mut rt, &low);
    let address = low.replace("link ", "https://a.b/");
    assert_eq!(rt.take_url_requests(), [address]);
    // Further up it is at the left.
    hover(&mut rt, "link 3");
    let outer = rect_of(&rt, "link-box");
    assert!((outer[0] - page[0]).abs() < 0.5);
}

#[test]
fn the_box_moves_away_when_the_mouse_comes_along_the_same_link() {
    let mut rt = reading(&format!("[{}](https://a.b)", "word ".repeat(1_500)));
    let page = rect_of(&rt, "doc-area");
    let (left, right) = (page[0] + 60.0, page[0] + page[2] - 60.0);
    let (middle, low) = (page[1] + 300.0, page[1] + page[3] - 12.0);
    for (place, is_right) in [
        ((left, middle), false),
        ((left, low), true),
        ((right, low), false),
        ((left, low), true),
        ((left, middle), false),
    ] {
        point_at(&mut rt, place);
        assert_eq!(shown(&rt).as_deref(), Some("https://a.b"));
        let outer = rect_of(&rt, "link-box");
        let gap = if is_right {
            page[0] + page[2] - outer[0] - outer[2]
        } else {
            outer[0] - page[0]
        };
        assert!(gap.abs() < 0.5, "{place:?}: {outer:?} in {page:?}");
    }
    // A move within the corner draws nothing.
    point_at(&mut rt, (left, low));
    rt.pointer_move(left + 1.0, low);
    assert!(!rt.frame(1.0 / 120.0));
}

#[test]
fn the_box_is_not_over_the_focused_link() {
    let mut text = String::new();
    for number in 0..60 {
        write!(text, "[link {number}](https://a.b/{number})\n\n").expect("it fits");
    }
    let mut rt = reading(&format!("{text}end"));
    let mut focused = 0;
    for _ in 0..80 {
        tab(&mut rt);
        rt.frame(0.5);
        settle(&mut rt);
        let links = links_of(&rt);
        let Some(link) = links.iter().find(|e| e.focused) else {
            continue;
        };
        focused += 1;
        let (outer, link) = (rect_of(&rt, "link-box"), link.rect);
        assert!(link[1] + link[3] <= outer[1], "{link:?} under {outer:?}");
    }
    assert!(focused >= 60, "{focused}");
}

#[test]
fn the_mouse_goes_through_the_box() {
    // The box is over the links of the last lines, and at the left while the keyboard is on the first link.
    let lines = format!("[{}](https://a.b)\n", "w".repeat(90)).repeat(60);
    let mut rt = reading(&format!("[a](https://c.d/{})\n\n{lines}", "x".repeat(200)));
    while links_of(&rt).iter().all(|e| !e.focused) {
        tab(&mut rt);
    }
    let (x, y) = centre(rect_of(&rt, "link-box"));
    rt.frame(1.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(rt.take_url_requests(), ["https://a.b"]);
}

#[test]
fn a_phone_and_a_task_box_have_no_box() {
    let mut rt = window(State::preview("[a](https://a.b)", None));
    hover(&mut rt, "a");
    tab(&mut rt);
    assert_eq!(shown(&rt), None);
    let file = scratch_file("box-task", b"- [ ] x [a](#b)\n");
    let mut rt = window(opened(&file));
    let elements = rt.elements();
    let task = elements.iter().find(|e| e.role == "checkbox");
    let place = centre(task.expect("the task box").rect);
    point_at(&mut rt, place);
    assert_eq!(shown(&rt), None);
    // From a link to the task box beside it.
    hover(&mut rt, "a");
    assert_eq!(shown(&rt).as_deref(), Some("#b"));
    point_at(&mut rt, place);
    assert_eq!(shown(&rt), None);
}

#[test]
fn moves_beside_links_draw_nothing() {
    let mut rt = reading("[a](https://a.b)\n\ntext");
    rt.pointer_move(500.0, 300.0);
    settle(&mut rt);
    for (x, y) in [
        (520.0, 320.0),
        (300.0, 690.0),
        (800.0, 690.0),
        (600.0, 200.0),
    ] {
        rt.pointer_move(x, y);
        assert_eq!(rt.next_wake(), None);
        assert!(!rt.frame(1.0 / 120.0), "{x}, {y}");
    }
    // Nor does a mouse that rests on a link.
    hover(&mut rt, "a");
    assert!(!rt.frame(1.0 / 120.0));
    assert_eq!(rt.next_wake(), None);
}
