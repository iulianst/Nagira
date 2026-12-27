//! The formulas in the fields of Edit mode.

use rune::{Ime, Key, KeyEvent, Mods};

use super::*;
use crate::page::tests::{click_at, page as edit_page, shown as with_caret, state, text};

/// The page of `markdown` with the caret at `|`, before its formulas are there.
fn waiting(markdown: &str) -> Page {
    let caret = markdown.find('|').expect("a caret");
    let s = state(&markdown.replacen('|', "", 1), caret as u32);
    window(s)
}

fn editing(markdown: &str) -> Page {
    let mut page = waiting(markdown);
    page.wait();
    page
}

fn shift() -> Mods {
    Mods {
        shift: true,
        ..Mods::default()
    }
}

fn press(page: &mut Page, key: Key) {
    press_with(page, key, Mods::default());
}

fn press_with(page: &mut Page, key: Key, mods: Mods) {
    page.rt.key(KeyEvent { key, mods });
    // The app polls in each frame.
    page.poll();
    settle(&mut page.rt);
}

fn caret(page: &Page) -> u32 {
    edit_page(&page.rt).caret()
}

/// What the fields show, one after the other.
fn fields(page: &Page) -> Vec<String> {
    let elements = page.rt.elements();
    let is_field = |e: &&ElementInfo| {
        let key = e.key.as_deref().unwrap_or_default();
        key.starts_with("field-") || key.starts_with("cell-")
    };
    let fields = elements.iter().filter(is_field);
    fields.filter_map(|e| e.text.clone()).collect()
}

#[test]
fn no_sign_shows_at_any_place_of_the_caret() {
    for source in [
        "a $x$ b **$y$**",
        "$`x`$",
        "# a $x$",
        "> a $$\n> x\n> $$ b",
        "- $x$",
        "$$x$$",
        "| $a\\|b$ |\n|---|\n| $`x`$ c |",
        "see $\\foo$ and [$x$](u)",
    ] {
        for at in (0..=source.len()).filter(|at| source.is_char_boundary(*at)) {
            let mut page = window(state(source, at as u32));
            for _ in 0..2 {
                for shown in fields(&page) {
                    assert!(!shown.contains(['$', '`']), "{source:?} at {at}: {shown:?}");
                }
                page.wait();
            }
            let count = source.matches('$').count() / 2;
            let failed = source.matches("foo").count();
            let count = if source.contains("$$") {
                1
            } else {
                count - failed
            };
            assert_eq!(page.pictures().len(), count, "{source:?} at {at}");
        }
    }
}

#[test]
fn the_arrows_pass_a_formula() {
    let source = "|ab $$\nx\n$$ cd";
    for start in [waiting, editing] {
        let mut page = start(source);
        let mut places = vec![caret(&page)];
        for _ in 0..7 {
            press(&mut page, Key::Right);
            places.push(caret(&page));
        }
        assert_eq!(places, [0, 1, 2, 3, 10, 11, 12, 13]);
        for wanted in places.iter().rev().skip(1) {
            press(&mut page, Key::Left);
            assert_eq!(caret(&page), *wanted);
        }
    }
}

#[test]
fn backspace_and_delete_select_first() {
    for (source, key, range, after) in [
        ("a $x$|", Key::Backspace, (2, 5), "a "),
        ("a **$x$**| b", Key::Backspace, (4, 9), "a  b"),
        ("|$x$ b", Key::Delete, (0, 3), "b"),
        ("a |$$x$$ b", Key::Delete, (2, 7), "a  b"),
    ] {
        let before = source.replacen('|', "", 1);
        let formula =
            (source.rfind('$').expect("a formula") - source.find('$').expect("one")) as u32 + 1;
        for is_drawn in [false, true] {
            let mut page = waiting(source);
            if is_drawn {
                page.wait();
            }
            // Without a poll, it stays undrawn.
            page.rt.key(KeyEvent {
                key: key.clone(),
                mods: Mods::default(),
            });
            settle(&mut page.rt);
            assert_eq!(text(&page.rt), before);
            let selected = edit_page(&page.rt).selected_range();
            // The marks around a drawn one are part of its place.
            let end = if is_drawn { range.1 } else { range.0 + formula };
            assert_eq!((selected.start, selected.end), (range.0, end), "{source:?}");
            page.rt.key(KeyEvent {
                key: key.clone(),
                mods: Mods::default(),
            });
            settle(&mut page.rt);
            assert_eq!(
                text(&page.rt).trim_end_matches("&#32;"),
                after.trim_end_matches("&#32;"),
                "{source:?}"
            );
        }
    }
}

#[test]
fn a_click_takes_the_formula_that_it_is_on() {
    for source in [
        "|abc $\\frac{a+b}{c}$ def",
        "|abc **$x+y+z$** def",
        "|אבג $x+y+z$ דהו",
    ] {
        let mut page = editing(source);
        let [x, y, w, h] = page.picture();
        let middle = y + h / 2.0;
        for (at, is_on) in [
            (x - 3.0, false),
            (x + w * 0.2, true),
            (x + w * 0.8, true),
            (x + w + 3.0, false),
        ] {
            click_at(&mut page.rt, at, middle);
            settle(&mut page.rt);
            let selected = edit_page(&page.rt).selected_range();
            assert_eq!(!selected.is_empty(), is_on, "{source:?} {at}");
        }
    }
    let mut page = editing("|$x+y$ $a+b$");
    let pictures = page.pictures();
    for ([x, y, w, h], start) in pictures.into_iter().zip([0, 6]) {
        click_at(&mut page.rt, x + w / 2.0, y + h / 2.0);
        settle(&mut page.rt);
        let selected = edit_page(&page.rt).selected_range();
        assert_eq!((selected.start, selected.end), (start, start + 5));
    }
}

#[test]
fn a_drawing_that_arrives_moves_no_caret() {
    let source = "$x$ $y$ b";
    for at in [0, 3, 4, 7, 8, 9] {
        let mut page = window(state(source, at));
        assert_eq!(page.pictures(), NONE);
        page.wait();
        assert_eq!(caret(&page), at);
        assert_eq!(page.pictures().len(), 2);
    }
}

#[test]
fn composed_text_goes_to_its_place() {
    let source = "$x$ $y$ b";
    for (at, new) in [0, 3, 4, 7, 8, 9]
        .into_iter()
        .flat_map(|at| [(at, "日"), (at, "a ")])
    {
        let compose = |mut page: Page, waits: bool| {
            page.rt
                .ime(Ime::Preedit("に".into(), Some((3, 3)), Vec::new()));
            settle(&mut page.rt);
            if waits {
                page.wait();
                assert_eq!(page.pictures().len(), 2);
            }
            assert!(edit_page(&page.rt).is_composing(), "{at}");
            page.rt.ime(Ime::Commit(new.into()));
            page.poll();
            settle(&mut page.rt);
            with_caret(&page.rt)
        };
        let without = compose(window(state(source, at)), false);
        assert_eq!(
            compose(window(state(source, at)), true),
            without,
            "{at} {new:?}"
        );
        let mut drawn = window(state(source, at));
        drawn.wait();
        assert_eq!(compose(drawn, true), without, "{at} {new:?}");
    }
}

#[test]
fn a_passive_row_gets_its_drawing() {
    let page = editing("|a\n\nb $x$\n\n| $y$ |\n|---|");
    assert_eq!(page.pictures().len(), 2);
}

#[test]
fn a_paragraph_of_formulas_has_a_caret() {
    let mut page = editing("|a\n\n$x$");
    press(&mut page, Key::Right);
    press(&mut page, Key::Right);
    assert_eq!(caret(&page), 3);
    press(&mut page, Key::Right);
    assert_eq!(caret(&page), 6);
    press(&mut page, Key::Text("s".into()));
    assert_eq!(text(&page.rt), "a\n\n$`x`$s");
}

#[test]
fn typed_signs_make_a_formula() {
    let mut page = editing("|");
    for (key, wanted) in [("$", "$"), ("x", "$x"), ("$", "")] {
        press(&mut page, Key::Text(key.into()));
        let shown = fields(&page);
        if wanted.is_empty() {
            assert!(!shown[0].contains('$'), "{shown:?}");
        } else {
            assert_eq!(shown[0], wanted);
        }
    }
    page.wait();
    assert_eq!(page.pictures().len(), 1);
    assert_eq!(with_caret(&page.rt), "$x$|");
}

#[test]
fn money_shows() {
    for source in ["$5-$10", "$HOME/$USER"] {
        let mut page = editing("|");
        for (at, letter) in source.char_indices() {
            press(&mut page, Key::Text(letter.to_string()));
            let typed = &source[..=at];
            assert_eq!(text(&page.rt), typed);
        }
        assert_eq!(fields(&page), [source]);
    }
}

#[test]
fn a_formula_that_is_drawn_never_shows_its_tex_again() {
    let mut page = editing("a $x$| b");
    for key in ["s", " ", "t"] {
        page.rt.key(KeyEvent {
            key: Key::Text(key.into()),
            mods: Mods::default(),
        });
        for _ in 0..3 {
            page.rt.frame(FRAME);
            assert_eq!(page.pictures().len(), 1, "{key:?}");
        }
    }
}

#[test]
fn the_caret_is_beside_a_wide_formula_that_goes_on_in_its_own_line() {
    let page = editing("|a $$x$$ b");
    let [_, top, _, height] = page.picture();
    let rect = page.rt.elements().into_iter().find(|e| {
        e.key
            .as_deref()
            .is_some_and(|key| key.starts_with("field-"))
    });
    let rect = rect.expect("a field").rect;
    // Text above it, and text below it.
    assert!(
        rect[1] + 15.0 < top && top + height + 15.0 < rect[1] + rect[3],
        "{rect:?} {top} {height}"
    );
}

#[test]
fn a_selection_takes_a_formula_whole() {
    let mut page = editing("a |$x$ b");
    for (key, range) in [
        (Key::Right, (2, 5)),
        (Key::Right, (2, 6)),
        (Key::Left, (2, 5)),
    ] {
        press_with(&mut page, key, shift());
        let selected = edit_page(&page.rt).selected_range();
        assert_eq!((selected.start, selected.end), range);
    }
    press(&mut page, Key::Text("c".into()));
    assert_eq!(text(&page.rt), "a c b");
}

#[test]
fn tab_does_what_it_does_beside_text() {
    let mut page = editing("- b\n- a $x$|");
    press(&mut page, Key::Tab);
    assert_eq!(with_caret(&page.rt), "- b\n  - a $x$|");
    assert_eq!(page.pictures().len(), 1);
}

#[test]
fn a_composition_over_two_blocks_shows_no_tex() {
    let mut page = editing("a |$x$ b\n\nc $y$ d");
    press_with(&mut page, Key::Down, shift());
    assert_eq!(caret(&page), 11);
    let compose = |page: &mut Page, act: Ime| {
        page.rt.ime(act);
        for _ in 0..3 {
            page.rt.frame(FRAME);
            for shown in fields(page) {
                assert!(!shown.contains('$'), "{shown:?}");
            }
        }
        page.poll();
        settle(&mut page.rt);
    };
    compose(
        &mut page,
        Ime::Preedit("に".into(), Some((3, 3)), Vec::new()),
    );
    compose(&mut page, Ime::Commit("日".into()));
    assert_eq!(text(&page.rt), "a 日$y$ d");
}

#[test]
fn a_full_cache_comes_to_rest() {
    // Together they take more room than the pictures near the visible part can have.
    let big = |at: usize| format!("$\\rule{{40em}}{{40em}}_{{{at}}}$");
    let markdown: Vec<_> = (0..24).map(big).collect();
    let markdown = markdown.join(" ");
    for caret in [0, markdown.len()] {
        let mut page = window(state(&markdown, caret as u32));
        for scroll in [0.0, 3_000.0, -6_000.0] {
            page.scroll(scroll);
            let mut count = 0;
            while page.rt.state.formulas.is_asking() {
                page.take_next();
                settle(&mut page.rt);
                count += 1;
                assert!(count < 200, "the worker never stops");
            }
        }
        assert_ne!(page.pictures(), NONE);
    }
}

const WIDE: &str = "x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x\
    +x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x";

#[test]
fn a_lone_formula_is_where_read_mode_has_it() {
    let wide = format!("above\n\n$${WIDE}$$\n\nbelow");
    for source in [
        "above\n\n$$x^2$$\n\nbelow",
        "above\n\n$$\nx^2\n$$\n\nbelow",
        "above\n\n> $$\n> \\frac{a}{b}\n> $$\n\nbelow",
        &wide,
    ] {
        let read = drawn(source);
        for caret in [0, source.find("$$").expect("a formula") as u32] {
            let mut page = window(state(source, caret));
            page.wait();
            // A low picture is on the line of its text there, and Rune keeps the shape of a very wide one.
            let near = |a: f32, b: f32, most: f32| {
                assert!((a - b).abs() <= most, "{source:?} {caret}: {a} and {b}");
            };
            let ([x, y, w, _], [x_there, y_there, w_there, _]) = (page.picture(), read.picture());
            let middle = |x: f32, w: f32| x + w / 2.0;
            near(middle(x, w), middle(x_there, w_there), 1.0);
            near(y, y_there, 2.0);
            near(w, w_there, w_there * 0.03);
            let below = |page: &Page| page.text("below").rect[1];
            near(below(&page), below(&read), 1.0);
        }
    }
}

#[test]
fn a_wide_one_scrolls_to_the_caret() {
    for (open, line, close) in [
        ("$$", "", "$$"),
        ("$$\n", "", "\n$$"),
        ("> $$\n> ", "", "\n> $$"),
    ] {
        let source = format!("above\n\n{open}{line}{WIDE}{close}");
        let mut page = window(state(&source, source.len() as u32));
        page.wait();
        press(&mut page, Key::Home);
        let left = page.picture()[0];
        press(&mut page, Key::End);
        let [x, _, w, _] = page.picture();
        assert!(x < left - 100.0, "{left} {x}");
        assert!(x + w < WINDOW.0, "{x} {w}");
        assert_eq!(caret(&page) as usize, source.len());
    }
}

#[test]
fn text_beside_it_ends_that() {
    let wide = format!("$${WIDE}$$|");
    for source in ["$$x$$|", &wide] {
        let mut page = editing(source);
        press(&mut page, Key::Text("a".into()));
        page.wait();
        assert_eq!(with_caret(&page.rt), source.replacen('|', "a|", 1));
        let field = page
            .rt
            .elements()
            .into_iter()
            .find(|e| e.focused)
            .expect("the field");
        let [x, _, w, _] = page.picture();
        assert!((x - field.rect[0]).abs() < 8.0, "{x} {:?}", field.rect);
        assert!(w <= TEXT + 16.0, "{w}");
        // It goes on with the next key, and back again.
        press(&mut page, Key::Text("b".into()));
        press(&mut page, Key::Backspace);
        press(&mut page, Key::Backspace);
        assert_eq!(with_caret(&page.rt), source);
        press(&mut page, Key::Text("c".into()));
        assert_eq!(with_caret(&page.rt), source.replacen('|', "c|", 1));
    }
}
