//! Headless tests of the keys that select over blocks.

use rune::{Key, KeyEvent, KeyPlatform, Mods, PhysicalInput, Runtime};

use super::Where;
use super::keys::tests::{press, press_with, shift};
use super::mouse::tests::selected;
use super::tests::{click_at, field_rect, open, open_at, page, shown, state, text};
use crate::tests::helpers::{env, primary, settle};
use crate::{State, view};

/// Presses keys with Shift, and checks what is selected after each. No key changes the document.
fn extends(before: &str, steps: &[(Key, &str)]) {
    let mut rt = open(before);
    let source = text(&rt).to_owned();
    for (key, expected) in steps {
        press_with(&mut rt, key.clone(), shift());
        assert_eq!(selected(&rt), *expected, "{key:?} in {before:?}");
        assert_eq!(text(&rt), source);
    }
}

fn select_all(rt: &mut Runtime<State>) {
    rt.key(primary('a'));
    settle(rt);
}

#[test]
fn left_and_right_go_over_the_ends_of_blocks() {
    extends(
        "one\n\ntw|o\n\nend\n",
        &[
            (Key::Right, "one\n\ntw[o|\n\nend\n"),
            (Key::Right, "one\n\ntw[o\n\n|end\n"),
            (Key::Right, "one\n\ntw[o\n\ne|nd\n"),
            (Key::Left, "one\n\ntw[o\n\n|end\n"),
            (Key::Left, "one\n\ntw[o|\n\nend\n"),
            (Key::Home, "one\n\n|tw[o\n\nend\n"),
            (Key::Left, "one|\n\ntw[o\n\nend\n"),
            (Key::Left, "on|e\n\ntw[o\n\nend\n"),
            (Key::Home, "|one\n\ntw[o\n\nend\n"),
            (Key::Left, "|one\n\ntw[o\n\nend\n"),
        ],
    );
}

#[test]
fn up_and_down_keep_their_column() {
    extends(
        "# He|ad\n\n- item\n\nlast\n",
        &[
            (Key::Down, "# He[ad\n\n- it|em\n\nlast\n"),
            (Key::Down, "# He[ad\n\n- item\n\nlast|\n"),
            (Key::Up, "# He[ad\n\n- it|em\n\nlast\n"),
            (Key::Up, "# He|[ad\n\n- item\n\nlast\n"),
            (Key::Up, "# |He[ad\n\n- item\n\nlast\n"),
        ],
    );
}

#[test]
fn a_table_and_a_rule_are_taken_along() {
    extends(
        "one|\n\n| a |\n|---|\n\n---\n\nend\n",
        &[
            (Key::Right, "one[\n\n| a |\n|---|\n\n---\n\n|end\n"),
            (Key::Left, "one|[\n\n| a |\n|---|\n\n---\n\nend\n"),
        ],
    );
    let mut rt = open("one|\n\n---\n");
    press_with(&mut rt, Key::Right, shift());
    assert_eq!(selected(&rt), "one[\n\n---|\n");
    assert_eq!(page(&rt).active.place, Where::Piece(0));
    press_with(&mut rt, Key::Left, shift());
    assert_eq!(selected(&rt), "one|[\n\n---\n");
}

#[test]
fn a_selection_up_to_the_empty_row_at_the_top_goes_back_into_the_first_block() {
    for key in [Key::Right, Key::Down] {
        let mut s = state("\n\none\n\ntwo\n", 0);
        let doc = s.doc.as_mut().expect("the document");
        doc.edit.set_selection(10, 0);
        s.open_page();
        let mut rt = Runtime::new(s, view, (900.0, 1400.0), env());
        settle(&mut rt);
        assert_eq!(selected(&rt), "|\n\none\n\ntwo[\n");
        press_with(&mut rt, key, shift());
        assert_eq!(selected(&rt), "\n\n|one\n\ntwo[\n");
    }
}

#[test]
fn the_far_keys_select_to_the_ends_of_the_page() {
    let ctrl_shift = Mods {
        ctrl: true,
        ..shift()
    };
    let mut rt = open("# one\n\nt|wo\n\n- end\n");
    press_with(&mut rt, Key::End, ctrl_shift);
    assert_eq!(selected(&rt), "# one\n\nt[wo\n\n- end|\n");
    press_with(&mut rt, Key::Home, ctrl_shift);
    assert_eq!(selected(&rt), "# |one\n\nt[wo\n\n- end\n");
}

#[test]
fn a_far_jump_over_the_block_it_started_in_keeps_that() {
    let ctrl_shift = Mods {
        ctrl: true,
        ..shift()
    };
    for block in ["| a |\n|---|", "```math\nx\n```"] {
        let source = format!("one\n\n{block}\n\nend\n");
        let inside = source.find("a |").or(source.find("x\n")).expect("a letter") as u32;
        let jump = |first: Key, count: usize, then: Key, mods: Mods| {
            let mut rt = open_at(&source, inside);
            for _ in 0..count {
                press_with(&mut rt, first.clone(), shift());
            }
            press_with(&mut rt, then, mods);
            selected(&rt)
        };
        let up = format!("|one\n\n{block}[\n\nend\n");
        let down = format!("one\n\n[{block}\n\nend|\n");
        assert_eq!(jump(Key::Down, 2, Key::Home, ctrl_shift), up);
        assert_eq!(jump(Key::Up, 2, Key::End, ctrl_shift), down);
        assert_eq!(jump(Key::Down, 2, Key::PageUp, shift()), up);
        assert_eq!(jump(Key::Up, 2, Key::PageDown, shift()), down);
        for (first, piece, wanted) in [(Key::Down, 0, &up), (Key::Up, 2, &down)] {
            let mut rt = open_at(&source, inside);
            for _ in 0..2 {
                press_with(&mut rt, first.clone(), shift());
            }
            let [x, y, w, h] = field_rect(&rt, piece);
            let x = if piece == 0 { x + 1.0 } else { x + w - 1.0 };
            rt.physical_input(PhysicalInput::Modifiers(shift()));
            click_at(&mut rt, x, y + h / 2.0);
            assert_eq!(&selected(&rt), wanted);
        }
    }
}

#[test]
fn words_go_on_in_the_next_block() {
    let control = Mods {
        ctrl: true,
        ..shift()
    };
    let option = Mods {
        alt: true,
        ..shift()
    };
    for (platform, word) in [(KeyPlatform::Windows, control), (KeyPlatform::Mac, option)] {
        let mut rt = open("one |two\n\nthree four\n");
        rt.set_key_platform(platform);
        for expected in ["one [two|\n\nthree four\n", "one [two\n\n|three four\n"] {
            press_with(&mut rt, Key::Right, word);
            assert_eq!(selected(&rt), expected, "{platform:?}");
        }
        press_with(&mut rt, Key::Right, word);
        let held = page(&rt).selected.expect("a selection");
        assert!(held.caret >= 14, "{platform:?}: {held:?}");
    }
}

#[test]
fn a_page_down_takes_the_end_along() {
    let source = "some words\n\n".repeat(300);
    let mut rt = open_at(&source, 0);
    press_with(&mut rt, Key::PageDown, shift());
    let first = page(&rt).selected.expect("a selection");
    assert_eq!(first.anchor, 0);
    assert!(first.caret > 200, "{first:?}");
    press_with(&mut rt, Key::PageDown, shift());
    let second = page(&rt).selected.expect("a selection");
    assert!(second.caret > first.caret + 200, "{second:?}");
    let caret = page(&rt).active_key();
    let elements = rt.elements();
    let row = elements.iter().find(|e| e.key.as_deref() == Some(&caret));
    let [_, y, ..] = row.expect("the caret is in view").rect;
    assert!((0.0..1400.0).contains(&y), "{y}");
    for _ in 0..12 {
        press_with(&mut rt, Key::PageDown, shift());
    }
    let last = page(&rt).selected.expect("a selection");
    assert_eq!(last.caret as usize, source.trim_end().len());
    for _ in 0..14 {
        press_with(&mut rt, Key::PageUp, shift());
    }
    assert_eq!(selected(&rt), format!("|[{source}"));
}

#[test]
fn select_all_does_not_scroll() {
    let source = "some words\n\n".repeat(300);
    let mut rt = open_at(&source, 0);
    select_all(&mut rt);
    assert_eq!(selected(&rt), format!("[{}|\n\n", source.trim_end()));
    assert!(rt.state.scroll_y < 1.0, "{}", rt.state.scroll_y);
    assert_eq!(page(&rt).active.place, Where::Piece(0));
    press(&mut rt, Key::Escape);
    assert_eq!(shown(&rt), format!("|{source}"));
}

#[test]
fn select_all_takes_a_math_block_at_an_end_of_the_page() {
    for source in [
        "one\n\n```math\nx\n```\n",
        "```math\nx\n```\n\none\n",
        "> ```math\n> x\n> ```\n",
    ] {
        let mut rt = open_at(source, 0);
        let board = rune::clipboard::memory();
        rt.use_clipboard(&board);
        select_all(&mut rt);
        rt.key(primary('c'));
        settle(&mut rt);
        let copied = board.text().as_deref().cloned();
        let wanted = source
            .trim_end()
            .trim_start_matches("> ")
            .replace("\n> ", "\n");
        assert_eq!(copied, Some(wanted), "{source:?}");
        press(&mut rt, Key::Delete);
        assert!(
            !text(&rt).contains(['`', 'x', 'o']),
            "{source:?}: {}",
            shown(&rt)
        );
    }
}

#[test]
fn a_selection_over_an_edge_of_a_math_block_takes_it_whole() {
    let block = "```math\nxy\n```";
    extends(
        &format!("one|\n\n{block}\n\nend\n"),
        &[
            (Key::Down, &format!("one[\n\n{block}\n\nend|\n")),
            (Key::Up, "one|[\n\n```math\nxy\n```\n\nend\n"),
        ],
    );
    // From the block itself, the first key takes it, and the next one goes on.
    for (before, keys, after) in [
        (
            "```math\nx|y\n```\n\nend\n",
            &[Key::Down][..],
            "a|\n\nend\n",
        ),
        ("```math\nx|y\n```\n\nend\n", &[Key::Right], "a|\n\nend\n"),
        (
            "```math\nx|y\n```\n\nend\n",
            &[Key::Right, Key::Right],
            "a|end\n",
        ),
        (
            "one\n\n```math\n|xy\n```\n",
            &[Key::Left, Key::Left],
            "onea|\n",
        ),
        (
            "> ```math\n> x|y\n> ```\n>\n> end\n",
            &[Key::Right, Key::Right],
            "> a|end\n",
        ),
        ("one|\n\n```math\nxy\n```\n", &[Key::Down], "onea|\n"),
    ] {
        let mut rt = open(before);
        for key in keys {
            press_with(&mut rt, key.clone(), shift());
        }
        press(&mut rt, Key::Text("a".into()));
        assert_eq!(shown(&rt), after, "{before:?}");
    }
}

#[test]
fn a_selection_goes_back_onto_the_math_block_it_started_on() {
    let source = "one\n\n```math\nxy\n```\n\nend\n";
    let after = "one\n\n[```math\nxy\n```|\n\nend\n";
    let before = "one\n\n|```math\nxy\n```[\n\nend\n";
    for (key, key_back, whole) in [
        (Key::Right, Key::Left, after),
        (Key::Down, Key::Up, after),
        (Key::Left, Key::Right, before),
        (Key::Up, Key::Down, before),
    ] {
        let mut rt = open_at(source, 14);
        press_with(&mut rt, key.clone(), shift());
        assert_eq!(selected(&rt), whole, "{key:?}");
        press_with(&mut rt, key, shift());
        assert_ne!(selected(&rt), whole);
        press_with(&mut rt, key_back.clone(), shift());
        assert_eq!(selected(&rt), whole, "{key_back:?}");
        press_with(&mut rt, key_back.clone(), shift());
        assert!(page(&rt).ends().range().is_empty(), "{key_back:?}");
        assert_eq!(page(&rt).active.place, Where::On(1));
    }
}

#[test]
fn a_plain_arrow_from_a_selected_math_block_goes_onto_it() {
    for source in [
        "```math\nx|\n```\n\nend\n",
        "> ```math\n> x|\n> ```\n\nend\n",
        "- ```math\n  x|\n  ```\n- end\n",
    ] {
        let mut rt = open(source);
        press_with(&mut rt, Key::Down, shift());
        press_with(&mut rt, Key::Down, shift());
        press(&mut rt, Key::Left);
        assert!(page(&rt).ends().range().is_empty(), "{source:?}");
        assert_eq!(page(&rt).active.place, Where::On(0), "{source:?}");
    }
}

#[test]
fn a_selection_of_the_source_that_touches_a_math_block_leaves_it() {
    for (source, before) in [
        ("one\n\n```math\nx\n```\n", "one\n\n"),
        ("> one\n>\n> ```math\n> x\n> ```\n", "> one\n>\n"),
    ] {
        let mut rt = open_at(source, 0);
        rt.update(move |s: &mut State, _| {
            let page = s.page.as_mut().expect("the page");
            page.select_source(source, 0, before.len());
        });
        settle(&mut rt);
        press(&mut rt, Key::Delete);
        assert!(!text(&rt).contains("one"), "{source:?}: {}", shown(&rt));
        assert!(text(&rt).contains("```math"), "{source:?}: {}", shown(&rt));
    }
}

#[test]
fn a_selection_of_the_source_takes_a_math_block_at_its_start() {
    for source in ["```math\nx\n```\n\none\n", "> ```math\n> x\n> ```\n\none\n"] {
        let mut rt = open_at(source, 0);
        rt.update(move |s: &mut State, _| {
            let page = s.page.as_mut().expect("the page");
            page.select_source(source, 0, source.len());
        });
        settle(&mut rt);
        press(&mut rt, Key::Delete);
        assert!(
            !text(&rt).contains(['`', 'x', 'o']),
            "{source:?}: {}",
            shown(&rt)
        );
    }
}

#[test]
fn a_plain_arrow_goes_to_an_end_of_the_selection() {
    let source = "one\n\ntwo\n\nthree\n\nfour\n";
    for (key, expected) in [
        (Key::Left, "one\n\nt|wo\n\nthree\n\nfour\n"),
        (Key::Right, "one\n\ntwo\n\nt|hree\n\nfour\n"),
        (Key::Up, "o|ne\n\ntwo\n\nthree\n\nfour\n"),
        (Key::Down, "one\n\ntwo\n\nthree\n\nf|our\n"),
        (Key::Home, "one\n\ntwo\n\n|three\n\nfour\n"),
        (Key::End, "one\n\ntwo\n\nthree|\n\nfour\n"),
        (Key::Escape, "one\n\ntwo\n\nt|hree\n\nfour\n"),
    ] {
        let mut rt = open_at(source, 6);
        press_with(&mut rt, Key::Down, shift());
        assert_eq!(selected(&rt), "one\n\nt[wo\n\nt|hree\n\nfour\n");
        press(&mut rt, key.clone());
        assert_eq!(shown(&rt), expected, "{key:?}");
        assert_eq!(page(&rt).selected, None);
    }
}

#[test]
fn a_selection_from_an_empty_row_closes_it() {
    let mut rt = open("- one|\n\nend\n");
    press(&mut rt, Key::Enter);
    press_with(&mut rt, Key::Up, shift());
    assert_eq!(page(&rt).active.place, Where::Piece(0));
    assert!(page(&rt).row.is_none());
}

#[test]
fn shift_and_backspace_still_join_blocks() {
    let mut rt = open("one\n\n|two\n");
    press_with(&mut rt, Key::Backspace, shift());
    assert_eq!(shown(&rt), "one|two\n");
}

#[test]
fn a_place_found_after_an_edit_selects_nothing() {
    let source = "some words\n\n".repeat(300);
    let mut rt = open_at(&source, 0);
    for _ in 0..2 {
        press_with(&mut rt, Key::PageDown, shift());
    }
    rt.key(KeyEvent {
        key: Key::PageDown,
        mods: shift(),
    });
    press(&mut rt, Key::Backspace);
    let after = text(&rt).len();
    assert!(after < source.len(), "deleted");
    assert_eq!(page(&rt).selected, None);
    press(&mut rt, Key::Text("x".to_owned()));
    assert_eq!(text(&rt).len(), after + 1);
}

#[test]
fn a_selection_from_the_language_of_code_goes_into_the_code() {
    extends(
        "```rust|\nab\n```\n\nend\n",
        &[
            (Key::Right, "```rust[\n|ab\n```\n\nend\n"),
            (Key::Right, "```rust[\na|b\n```\n\nend\n"),
        ],
    );
    extends(
        "```rust|\nab\n```\n\nend\n",
        &[(Key::Down, "```rust[\nab|\n```\n\nend\n")],
    );
}

#[test]
fn a_selection_from_a_row_above_the_text_passes_no_block() {
    for key in [Key::Right, Key::Down] {
        extends("|\n\nabc\n\ndef\n", &[(key, "[\n\n|abc\n\ndef\n")]);
    }
    let quote = "one\n\n>|\n> b\n\nend\n";
    extends(quote, &[(Key::Left, "one|\n\n>[\n> b\n\nend\n")]);
    extends(quote, &[(Key::Right, "one\n\n>[\n> |b\n\nend\n")]);
}
