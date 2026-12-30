//! The formulas in the fields of Edit mode.

use nagira_core::ByteRange;
use nagira_core::newline::LineEnding;
use nagira_markdown::edit::{Spot, delete, read};
use nagira_markdown::split;
use proptest::prelude::*;
use rune::a11y::{Action, ActionData};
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
fn a_deletion_beside_marks_takes_only_that() {
    use Key::{Backspace, Delete};
    for (source, key, after) in [
        ("$x$| **b** c", Delete, "$x$**b** c"),
        ("$x$| [p](u) c", Delete, "$x$[p](u) c"),
        ("$x$ |*i* c", Backspace, "$x$*i* c"),
        ("$x$.|*i* c", Backspace, "$x$*i* c"),
        ("$x$|s**b** c", Delete, "$x$**b** c"),
        ("**b|** and $x$", Backspace, " and $x$"),
        ("`b|` and $x$", Backspace, " and $x$"),
        ("a **b|** $x$", Backspace, "a  $x$"),
        ("$x$| ~~$s$ r~~ $y$", Delete, "$x$~~$s$ r~~ $y$"),
        ("$x$ a **\\*|**", Backspace, "$x$ a "),
        ("$x$ a **|\\***", Delete, "$x$ a "),
        ("$x$ \\& |**b**", Backspace, "$x$ \\&**b**"),
    ] {
        for start in [waiting, editing] {
            let mut page = start(source);
            press(&mut page, key.clone());
            assert_eq!(
                text(&page.rt).trim_start(),
                after.trim_start(),
                "{source:?}"
            );
            page.rt.key(primary('z'));
            settle(&mut page.rt);
            assert_eq!(text(&page.rt), source.replacen('|', "", 1));
        }
    }
    for (source, keys, after) in [
        ("$x$|s**b** c", [Delete, Delete], "$x$ c"),
        ("$x$ |`a` c", [Backspace, Delete], "$x$ c"),
        ("$x$ |*a*`b`", [Backspace, Delete], "$x$`b`"),
        ("$x$|s~~b~~ c", [Delete, Delete], "$x$ c"),
        ("see [$x$s|](u) end", [Backspace, Delete], "see [$x$](u)end"),
        ("a</b>$x$|~~*a*~~", [Delete, Delete], "a</b>$x$"),
    ] {
        let mut page = editing(source);
        for key in keys {
            press(&mut page, key);
        }
        assert_eq!(text(&page.rt), after, "{source:?}");
    }
    let mut page = editing("**b|** and $x$");
    press(&mut page, Backspace);
    press(&mut page, Key::Text("s".into()));
    assert_eq!(text(&page.rt), "**s** and $x$");
}

#[test]
fn a_click_opens_the_formula_that_it_is_on() {
    for source in [
        "|abc $\\frac{a+b}{c}$ def",
        "|abc **$x+y+z$** def",
        "|אבג $x+y+z$ דהו",
    ] {
        for (share, beside, is_on) in [
            (0.0, -3.0, false),
            (0.2, 0.0, true),
            (0.8, 0.0, true),
            (1.0, 3.0, false),
        ] {
            let mut page = editing(source);
            let [x, y, w, h] = page.picture();
            let (at, middle) = (x + w * share + beside, y + h / 2.0);
            click_at(&mut page.rt, at, middle);
            settle(&mut page.rt);
            let is_open = edit_page(&page.rt).is_in_open();
            assert_eq!(is_open, is_on, "{source:?} {at}");
        }
    }
    let mut page = editing("|$x+y$ $a+b$");
    let pictures = page.pictures();
    for ([x, y, w, h], end) in pictures.into_iter().zip([4, 10]) {
        click_at(&mut page.rt, x + w / 2.0, y + h / 2.0);
        settle(&mut page.rt);
        assert!(edit_page(&page.rt).is_in_open());
        assert_eq!(caret(&page), end, "at the end of its TeX");
    }
    // With its TeX in place of the picture, as long as that is not there.
    let mut page = window(state("abc $x+y+z$ def", 0));
    let field = edit_page(&page.rt).active_key();
    let elements = page.rt.elements();
    let field = elements.iter().find(|e| e.key.as_deref() == Some(&*field));
    let [x, y, _, h] = field.expect("the field").rect;
    click_at(&mut page.rt, x + 45.0, y + h / 2.0);
    settle(&mut page.rt);
    assert!(edit_page(&page.rt).is_in_open());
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

#[test]
fn a_step_by_words_stops_at_a_formula() {
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    for start in [waiting, editing] {
        for (source, key, wanted) in [
            ("abc $x$ |def", Key::Backspace, "abc $`x`$|def"),
            ("abc| $x$ def", Key::Delete, "abc|$`x`$ def"),
            ("abc $x$ |def", Key::Left, "abc $x$| def"),
            ("abc| $x$ def", Key::Right, "abc |$x$ def"),
        ] {
            let mut page = start(source);
            press_with(&mut page, key.clone(), ctrl);
            assert_eq!(with_caret(&page.rt), wanted, "{source:?} {key:?}");
        }
    }
}

#[test]
fn a_space_typed_over_one_character_stays() {
    for (source, wanted) in [
        ("a |$x$ b", "a  | b"),
        ("(|$x$)", "( |)"),
        ("a |$$x$$ b", "a  | b"),
        ("a|\\&b", "a |b"),
        ("a|&amp;b $x$", "a |b $x$"),
    ] {
        let mut page = editing(source);
        press_with(&mut page, Key::Right, shift());
        press(&mut page, Key::Text(" ".into()));
        assert_eq!(with_caret(&page.rt), wanted, "{source:?}");
    }
    // The same for what looks like the start of that.
    for (source, count, new, wanted) in [
        ("a|&amp;b", 1, "&", "a&|b"),
        ("a|\\*b", 1, "*", "a*|b"),
        ("- one|\r\n  two", 4, " ", "- one |"),
        ("a|bb $x$", 2, "b", "ab| $x$"),
    ] {
        let mut page = editing(source);
        for _ in 0..count {
            press_with(&mut page, Key::Right, shift());
        }
        press(&mut page, Key::Text(new.into()));
        assert_eq!(with_caret(&page.rt), wanted, "{source:?}");
    }
}

/// The text of the field with the caret as an assistive tool reads it.
fn read_by_a_tool(page: &Page) -> String {
    let tree = page.rt.accessibility_tree();
    let mut nodes = tree.nodes.iter();
    let field = nodes.find(|(id, _)| *id == tree.focus).expect("a field");
    field.1.value().unwrap_or_default().to_owned()
}

fn set_by_a_tool(page: &mut Page, action: Action, new: &str) {
    let key = edit_page(&page.rt).active_key();
    let data = Some(ActionData::Value(new.into()));
    assert!(page.rt.accessibility_action(&key, action, data));
    settle(&mut page.rt);
}

#[test]
fn a_tool_corrects_a_word_beside_formulas_and_marks() {
    for (source, old, new, after) in [
        ("wrld| $x$ c", "wrld", "world", "world $x$ c"),
        ("|$x$ wrld $yy$", "wrld", "world", "$x$ world $yy$"),
        ("|a $$x$$ wrld", "wrld", "world", "a $$x$$ world"),
        (
            "|a\nwrld $x$ &amp; c",
            "wrld",
            "world",
            "a\nworld $x$ &amp; c",
        ),
        ("|see [b $x$](u).", ".", "!", "see [b $x$](u)!"),
        ("|see [a $x$](u) c", "a", "the", "see [the $x$](u) c"),
        ("|`a` c", "a", "w", "`w` c"),
        ("|$x$ **a** c", "a", "the", "$x$ **the** c"),
        ("|a ![q](u) \\* c", "c", "d", "a ![q](u) \\* d"),
        // Nothing changed.
        ("|a $x$ \\* &amp; **c**", "a", "a", "a $x$ \\* &amp; **c**"),
        // The formula itself, and changes on both sides of it, are refused.
        ("|a $x$ b", "x", "y", "a $x$ b"),
        ("|a $xyz$ b", "y", "", "a $xyz$ b"),
        ("|a $x$ c", "a x c", "b x d", "a $x$ c"),
        ("|a &amp; c", "a & c", "b & d", "a &amp; c"),
    ] {
        for selected in [0, 30] {
            let is_refused = source.replacen('|', "", 1) == after;
            if is_refused && selected > 0 && old != new {
                // This is as if the tool replaced what is selected.
                continue;
            }
            let mut page = editing(source);
            for _ in 0..selected {
                press_with(&mut page, Key::Right, shift());
            }
            let set = read_by_a_tool(&page).replacen(old, new, 1);
            set_by_a_tool(&mut page, Action::SetValue, &set);
            assert_eq!(text(&page.rt), after, "{source:?} with {selected}");
        }
    }
}

#[test]
fn a_tool_reads_a_formula_the_same_whether_it_is_drawn() {
    for source in [
        "a| $$x\n$$ b",
        "|a $$x$$ b",
        "a|\n\n$$\nx\n$$",
        "a|\n\n$$x\n$$",
        "|a $`x `$ b",
        "> |a $$x\n> $$ b",
        "a|\r\n$$x\r\n$$\r\nb",
    ] {
        let mut page = editing(source);
        let to_the_end = Mods {
            shift: true,
            ..primary('a').mods
        };
        for (key, mods) in [(Key::End, primary('a').mods), (Key::Home, to_the_end)] {
            let before = text(&page.rt).to_owned();
            let read = read_by_a_tool(&page);
            set_by_a_tool(&mut page, Action::SetValue, &read);
            assert_eq!(text(&page.rt), before, "{source:?}");
            press_with(&mut page, key, mods);
        }
    }
    let mut page = editing("|a $$\nx\n$$ b");
    let set = read_by_a_tool(&page).replacen('b', "c", 1);
    set_by_a_tool(&mut page, Action::SetValue, &set);
    assert_eq!(text(&page.rt), "a $$\nx\n$$ c");
}

#[test]
fn a_tool_that_sets_all_of_the_text_leaves_a_selection_up_to_the_end() {
    for source in [
        "2 \\* 3 = wrld",
        "a \\\\ b wrld",
        "> a \\* b wrld",
        "x \\$ $y$ wrld",
        "see [[1]](u) wrld",
        "x *\\*a* wrld",
        "x **\\*\\* a** wrld",
        "a &amp;    wrld",
        "a **b** $x$ `c` ![q](u) wrld",
    ] {
        for steps in 0..source.len() {
            for (old, new) in [("wrld", "wrld"), ("wrld", "world")] {
                let start = if source.starts_with('>') { 2 } else { 0 };
                let mut page = window(state(source, start));
                page.wait();
                for _ in 0..steps {
                    press(&mut page, Key::Right);
                }
                press_with(&mut page, Key::End, shift());
                let set = read_by_a_tool(&page).replacen(old, new, 1);
                set_by_a_tool(&mut page, Action::SetValue, &set);
                let after = source.replacen(old, new, 1);
                assert_eq!(text(&page.rt), after, "{source:?} from {steps}");
            }
        }
    }
}

#[test]
fn text_put_over_a_selection_goes_in_if_it_is_what_a_tool_reads_there() {
    for (source, steps, new, after) in
        [("a $x$ b", 2, "x", "a x b"), ("a &amp; b", 2, "&", "a & b")]
    {
        for (action, new, after) in [
            (Action::ReplaceSelectedText, new, after),
            (
                Action::SetValue,
                &*source.replace("$x$", "x").replace("&amp;", "&"),
                source,
            ),
        ] {
            let mut page = window(state(source, 0));
            page.wait();
            for _ in 0..steps {
                press(&mut page, Key::Right);
            }
            press_with(&mut page, Key::Right, shift());
            assert!(!edit_page(&page.rt).selected_range().is_empty());
            set_by_a_tool(&mut page, action, new);
            assert_eq!(text(&page.rt), after, "{source:?} {action:?}");
        }
    }
}

#[test]
fn text_that_a_tool_puts_into_an_empty_field_is_as_if_it_were_pasted() {
    let key = |key| KeyEvent {
        key,
        mods: Mods::default(),
    };
    let (enter, backspace) = (key(Key::Enter), key(Key::Backspace));
    let all = || primary('a');
    for (source, keys) in [
        ("one\n\n    code^", vec![enter.clone()]),
        ("one\n\n**b**^\n\ntwo", vec![backspace.clone()]),
        (
            "one\n\n**b**^\n\ntwo",
            vec![backspace.clone(), all(), all()],
        ),
        ("a **b**^\n\nc", vec![enter.clone(), all(), all()]),
        (
            "a\n\n| b | c^ |\n|---|---|",
            vec![backspace.clone(), all(), all(), all()],
        ),
    ] {
        let caret = source.find('^').expect("a caret");
        let mut after = Vec::new();
        for is_tool in [true, false] {
            let mut page = window(state(&source.replacen('^', "", 1), caret as u32));
            for key in &keys {
                press_with(&mut page, key.key.clone(), key.mods);
            }
            assert_eq!(read_by_a_tool(&page), "", "{source:?}");
            if is_tool {
                set_by_a_tool(&mut page, Action::ReplaceSelectedText, "x");
            } else {
                page.rt.paste("x");
                settle(&mut page.rt);
            }
            after.push(text(&page.rt).to_owned());
        }
        assert_eq!(after[0], after[1], "{source:?}");
    }
}

#[test]
fn a_tool_that_changes_both_sides_of_a_mark_is_refused_with_a_selection_too() {
    for (source, steps, set) in [
        ("x *\\*a* wrld", 2, "x *b world"),
        ("x **\\*\\* a** wrld", 2, "x ** b world"),
        ("q w\\* a **b**", 4, "q w* x"),
        ("q w\\* a **b** c", 4, "q w* x y"),
        ("a $x$ b **c** d", 1, "b x b c e"),
    ] {
        let mut page = window(state(source, 0));
        page.wait();
        for _ in 0..steps {
            press(&mut page, Key::Right);
        }
        press_with(&mut page, Key::End, shift());
        set_by_a_tool(&mut page, Action::SetValue, set);
        assert_eq!(text(&page.rt), source);
    }
}

#[test]
fn a_tool_reads_the_old_text_back_after_a_change_that_is_refused() {
    for source in ["|a $x$ b", "|a **c** b", "|a &amp; b"] {
        let mut page = editing(source);
        let before = read_by_a_tool(&page);
        let set = before.replacen('a', "x", 1).replacen('b', "y", 1);
        set_by_a_tool(&mut page, Action::SetValue, &set);
        assert_eq!(with_caret(&page.rt), source);
        assert_eq!(read_by_a_tool(&page), before, "{source:?}");
    }
}

#[test]
fn text_set_by_a_tool_beside_marks_stays_in_its_block() {
    for (source, old, new, after) in [
        (
            "one\r\n\r\n|a **b** c",
            "c",
            "y\nz",
            "one\r\n\r\na **b** y\r\nz",
        ),
        ("> |a **b** c", "c", "y\n\nz", "> a **b** y\n>\n> z"),
        (
            "> ```\n> |a\n> c\n> ```",
            "c",
            "y\nz",
            "> ```\n> a\n> y\n> z\n> ```",
        ),
        (
            "| ^a **b** c |\n|---|",
            "c",
            "y\nz",
            "| a **b** y z |\n|---|",
        ),
        (
            "| ^a **b c** d |\n|---|",
            "b",
            "y|z",
            "| a **y\\|z c** d |\n|---|",
        ),
        (
            "| ^a $p\\|q$ c |\n|---|",
            "c",
            "y",
            "| a $p\\|q$ y |\n|---|",
        ),
        (
            "- |a b\nc d\r\n\r\nz\r\n",
            "c",
            "y",
            "- a b\ny d\r\n\r\nz\r\n",
        ),
        ("| ^xa\\|b c |\n|---|", "a|", "", "| xb c |\n|---|"),
        ("| ^a\\|b c |\n|---|", "|", "", "| ab c |\n|---|"),
        ("|a **b**\n===\n\nz", "a b", "", "\n\nz"),
    ] {
        let mark = if source.contains('^') { '^' } else { '|' };
        let caret = source.find(mark).expect("a caret");
        let source = source.replacen(mark, "", 1);
        let mut page = window(state(&source, caret as u32));
        page.wait();
        let set = read_by_a_tool(&page).replacen(old, new, 1);
        set_by_a_tool(&mut page, Action::SetValue, &set);
        assert_eq!(text(&page.rt), after, "{source:?}");
        page.rt.key(primary('z'));
        settle(&mut page.rt);
        assert_eq!(text(&page.rt), source);
    }
}

#[test]
fn text_that_a_tool_puts_over_a_selection_leaves_the_marks_whole() {
    for (source, count, new, wanted) in [
        ("|a **b c** d", 3, "x", "x| **c** d"),
        ("|a **b c** d", 3, "", "|**c** d"),
        ("a **|b c** d", 5, "x", "a **x|**"),
        ("x **|a b**", 3, "1", "x **1|**"),
        ("x `|a b`", 3, "1", "x `1|`"),
        ("x [|a b](u)", 3, "1", "x [1|](u)"),
        ("*x |a*", 1, "a", "*x a|*"),
        ("x \\*|a", 1, "1", "x \\*1|"),
        ("&amp; |a", 1, "1", "&amp; 1|"),
        ("> a\n> |b", 1, "1", "> a\n> 1|"),
        ("a  \n|b", 1, "1", "a  \n1|"),
        ("a [b| c](u) d", 4, "x", "a [bx|](u)"),
        ("a |&amp; b", 1, "x", "a x| b"),
        ("|a $x$ b", 3, "x", "x| b"),
    ] {
        let mut page = editing(source);
        for _ in 0..count {
            press_with(&mut page, Key::Right, shift());
        }
        set_by_a_tool(&mut page, Action::ReplaceSelectedText, new);
        assert_eq!(with_caret(&page.rt), wanted, "{source:?}");
    }
}

#[test]
fn text_set_with_a_letter_more_at_the_caret_leaves_a_selection_over_several_blocks() {
    let mut page = editing("last\n\nnext\n\nwor|d");
    let to_the_start = Mods {
        shift: true,
        ..primary('a').mods
    };
    press_with(&mut page, Key::Home, to_the_start);
    set_by_a_tool(&mut page, Action::SetValue, "blast");
    assert_eq!(text(&page.rt), "blast\n\nnext\n\nword");
}

#[test]
fn a_correction_leaves_a_selection_over_several_blocks() {
    for (action, set, after) in [
        (Action::SetValue, "a world x", "wrld |b\n\na world $x$"),
        (Action::ReplaceSelectedText, "new", "wrld new"),
    ] {
        let mut page = editing("wrld |b\n\na wrld $x$");
        let to_the_end = Mods {
            shift: true,
            ..primary('a').mods
        };
        press_with(&mut page, Key::End, to_the_end);
        set_by_a_tool(&mut page, action, set);
        assert_eq!(text(&page.rt), after.replace('|', ""), "{set:?}");
    }
}

#[test]
fn a_click_beside_a_formula_in_its_own_line_is_outside_of_it() {
    for (is_right, clicked, entered) in [
        (false, "aa |$$x$$ bb", "aa\n\n|$$x$$ bb"),
        (true, "aa $$x$$| bb", "aa $$x$$\n\n|bb"),
    ] {
        let mut page = editing("|aa $$x$$ bb");
        let [x, y, w, h] = page.picture();
        let x = if is_right { x + w + 15.0 } else { x - 2.0 };
        click_at(&mut page.rt, x, y + h / 2.0);
        settle(&mut page.rt);
        assert_eq!(with_caret(&page.rt), clicked);
        press(&mut page, Key::Enter);
        assert_eq!(with_caret(&page.rt), entered);
    }
}

#[test]
fn down_and_up_pass_a_formula_in_its_own_line() {
    let mut page = editing("a long line|\n\na $$x$$ bb\n\nanother long line");
    let mut go = |key: Key| {
        press(&mut page, key);
        with_caret(&page.rt)
    };
    let places: Vec<_> = [Key::Down, Key::Down, Key::Down, Key::Up, Key::Up, Key::Up]
        .map(|key| go(key).find('|').expect("a caret"))
        .into();
    assert!(places[0] <= 15 && places[1] >= 20, "{places:?}");
    assert!(places[2] > 25, "{places:?}");
    assert!(places[4] <= 15 && places[5] <= 11, "{places:?}");
}

/// What `key` deletes at the caret by the rules for text: the nearest thing that shows, if its paragraph has one there.
fn without_next(page: &Page, forward: bool) -> Option<String> {
    let (text, caret) = (text(&page.rt), caret(page));
    let split = split(text);
    let spot = Spot::find(text, LineEnding::Lf, &split, caret)?;
    let shown = read(text, &split.pieces[spot.piece], &split.definitions).shown;
    let caret = caret as usize;
    // An edit can make a formula of the text around the caret, which stays in it.
    if shown
        .iter()
        .any(|shown| shown.range.start < caret && caret < shown.range.end)
    {
        return None;
    }
    let mut ranges = shown.into_iter().map(|shown| shown.range);
    let range = if forward {
        ranges.find(|range| range.start >= caret)
    } else {
        ranges.rfind(|range| range.end <= caret)
    }?;
    let range = ByteRange::new(range.start as u32, range.end as u32);
    delete(spot, range, edit_page(&page.rt).kept())
        .made
        .apply(text)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn keys_delete_what_is_next_to_the_caret(
        parts in prop::collection::vec(prop::sample::select(vec![
            "$x$", "$x$", "a", "a", "é", " ", "**b**", "**bb $y$**", "*a*", "`a`", "~~b~~", "[a](u)", "[$x$](u)",
            "[a$x$](u)", "\\*", "&amp;", ". ",
        ]), 1..8),
        place in 0.0..1.0,
        keys in prop::collection::vec(any::<bool>(), 1..5),
    ) {
        let source = parts.concat();
        prop_assume!(source.trim() == source);
        let mut at = (source.len() as f64 * place) as usize;
        while !source.is_char_boundary(at) {
            at -= 1;
        }
        let mut page = window(state(&source, at as u32));
        page.wait();
        // At a place that keys can come to.
        press(&mut page, Key::Right);
        press(&mut page, Key::Left);
        for forward in keys {
            let before = with_caret(&page.rt);
            let Some(wanted) = without_next(&page, forward) else {
                break;
            };
            let key = if forward { Key::Delete } else { Key::Backspace };
            press(&mut page, key.clone());
            let is_formula = !edit_page(&page.rt).selected_range().is_empty();
            if is_formula {
                press(&mut page, key);
            }
            // The marks around a selected formula go with it, and those left can get other signs.
            let signs = |text: &str| if is_formula { text.replace(['$', '`'], "") } else { text.to_owned() };
            let after = signs(text(&page.rt));
            prop_assert_eq!(after, signs(&wanted), "forward {} in {:?}", forward, before);
        }
    }
    #[test]
    fn what_a_tool_puts_over_a_selection_is_as_if_it_were_pasted(
        parts in prop::collection::vec(prop::sample::select(vec![
            "$x$", "$`y`$", "$$z$$", "w", "é", " ", "\n", "**w b**", "*w*", "(`w`)", "[w b](u)", "\\*", "&lt;", "![b](u)",
        ]), 1..7),
        steps in 0_usize..8,
        new in prop::sample::select(vec!["1", "w", "a b", ""]),
    ) {
        let source = format!("a **b** {} c", parts.concat().trim()).replace("\n\n", "\n");
        prop_assume!(split(&source).pieces.len() == 1);
        let mut after = Vec::new();
        for is_tool in [true, false] {
            let mut page = window(state(&source, 0));
            page.wait();
            for _ in 0..steps + 3 {
                press(&mut page, Key::Right);
            }
            press_with(&mut page, Key::End, shift());
            let selected = edit_page(&page.rt).selected_range();
            // All of the text can be set too, and less is changed then.
            prop_assume!(!selected.is_empty() && selected.start > 0);
            if is_tool {
                set_by_a_tool(&mut page, Action::ReplaceSelectedText, new);
            } else if new.is_empty() {
                press(&mut page, Key::Delete);
            } else {
                page.rt.paste(new);
                settle(&mut page.rt);
            }
            after.push(text(&page.rt).to_owned());
        }
        prop_assert_eq!(&after[0], &after[1], "{:?} at {}", source, steps);
    }

    #[test]
    fn text_set_by_a_tool_changes_only_the_letters_it_changes(
        parts in prop::collection::vec(prop::sample::select(vec![
            "$x$", "$`y`$", "w", "w", "é", " ", "\n", "**w**", "**b $y$ b**", "*w*", "(`w`)", "~~w~~", "[w](u)", "[$x$](u)",
            "[w$x$](u)", "\\*", "\\|", "&lt;", ". ", "![b](u)",
        ]), 1..8),
        table: bool,
        is_selected: bool,
        nth in 0_usize..6,
    ) {
        let text_of = parts.concat();
        prop_assume!(text_of.trim() == text_of && text_of.contains('w') && !(table && text_of.contains('\n')));
        let split_of = split(&text_of);
        prop_assume!(split_of.pieces.len() == 1);
        let source = if table { format!("| {text_of} |\n|---|") } else { text_of };
        let at = source.find('w').expect("a letter");
        let mut page = window(state(&source, at as u32));
        page.wait();
        // With all of them, this would be as if the tool replaced what is selected.
        let count = read_by_a_tool(&page).matches('w').count();
        if is_selected && nth < count {
            press_with(&mut page, Key::End, shift());
        }
        let shown = read_by_a_tool(&page);
        // One letter, or all of them.
        let changed = |text: &str| match text.match_indices('w').nth(nth) {
            Some((at, _)) => format!("{}cd{}", &text[..at], &text[at + 1..]),
            None => text.replace('w', "cd"),
        };
        set_by_a_tool(&mut page, Action::SetValue, &changed(&shown));
        let after = text(&page.rt);
        // A formula right beside a letter can get other signs, and bold text beside bold text becomes one.
        let signs = |text: &str| text.replace("$`", "$").replace("`$", "$").replace("****", "");
        let is_refused = after == source && nth >= count && count > 1;
        if !is_refused {
            prop_assert_eq!(signs(after), signs(&changed(&source)), "{:?} of {:?}", after, source);
            page.rt.key(primary('z'));
            settle(&mut page.rt);
        }
        prop_assert_eq!(text(&page.rt), source);
    }
}

#[test]
fn a_correction_away_from_the_caret_gets_nothing_that_waits_for_text_there() {
    let backspace = KeyEvent {
        key: Key::Backspace,
        mods: Mods::default(),
    };
    for (source, key, after) in [
        ("wrld b c|", primary('b'), "world b c"),
        ("b| c wrld", primary('b'), "b c world"),
        ("wrld b c|", backspace, "world b"),
    ] {
        let mut page = editing(source);
        page.rt.key(key);
        settle(&mut page.rt);
        let set = read_by_a_tool(&page).replacen("wrld", "world", 1);
        set_by_a_tool(&mut page, Action::SetValue, &set);
        assert_eq!(text(&page.rt).trim_end(), after, "{source:?}");
    }
}

/// Opens the formula at the caret.
fn open_formula(page: &mut Page) {
    page.rt.update(|s, _| {
        s.on_page(|page, doc| page.open_at_caret(doc.text()));
    });
    settle(&mut page.rt);
    page.wait();
}

fn types_formula(page: &mut Page, typed: &str) {
    for sign in typed.chars() {
        press(page, Key::Text(sign.to_string()));
        assert_eq!(page.pictures().len(), 1, "{:?}", text(&page.rt));
    }
}

#[test]
fn the_drawing_of_an_open_formula_follows_the_keys() {
    for source in ["a $x|$ b", "```math\nx|\n```\n", "| $x|$ |\n|---|\n"] {
        let caret = source.find("x|").expect("a caret") + 1;
        let mut page = window(state(&source.replacen("x|", "x", 1), caret as u32));
        page.wait();
        open_formula(&mut page);
        let [_, _, first, _] = page.picture();
        types_formula(&mut page, "+y");
        page.rest();
        let [_, _, second, _] = page.picture();
        assert!(second > first + 5.0, "{source:?}: {first} {second}");
        // As long as it cannot be drawn, the last good drawing stays, with a note.
        types_formula(&mut page, "+");
        page.rest();
        types_formula(&mut page, "\\frac{");
        page.rest();
        page.text("This formula cannot be drawn.");
        let [_, _, third, _] = page.picture();
        assert!(third > second, "{source:?}: {second} {third}");
        types_formula(&mut page, "a}b");
        page.rest();
        let elements = page.rt.elements();
        let has_note = |e: &ElementInfo| e.text.as_deref() == Some("This formula cannot be drawn.");
        assert!(!elements.iter().any(has_note), "{source:?}");
        // Closing changes nothing of the drawing.
        let before = page.picture();
        press(&mut page, Key::Escape);
        assert_eq!(page.picture(), before, "{source:?}");
    }
}

#[test]
fn texts_on_the_way_are_not_kept() {
    let mut page = editing("a $x|$ b");
    open_formula(&mut page);
    types_formula(&mut page, "\\frac{");
    for _ in 0..30 {
        types_formula(&mut page, "a");
        page.rest();
    }
    assert_eq!(page.rt.state.formulas.failures(), 1);
}

#[test]
fn a_closed_formula_that_cannot_be_drawn_shows_its_tex() {
    let mut page = editing("a $x|$ b");
    open_formula(&mut page);
    types_formula(&mut page, "\\foo{");
    page.rest();
    press(&mut page, Key::Escape);
    page.rest();
    assert_eq!(page.pictures(), NONE);
    assert_eq!(fields(&page), ["a x\\foo{ b"]);
}

#[test]
fn read_mode_does_not_show_the_last_drawing_of_a_formula_that_was_open() {
    let mut page = editing("a $x|$ b");
    open_formula(&mut page);
    types_formula(&mut page, "\\foo");
    page.rest();
    // Nothing polls between the change of the mode and the building of the page.
    page.show(Mode::Read);
    page.rest();
    assert_eq!(page.pictures(), NONE);
}
