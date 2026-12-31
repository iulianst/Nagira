//! What the keys, the mouse and the commands do with a diagram that has the caret. It has the rules of a `math` block,
//! which [`super::tests`] has more of.

use nagira_core::history::StepKind;
use nagira_markdown::edit::BlockType;
use rune::{Key, Mods, PopupEntry, Runtime};

use super::super::Where;
use super::super::commands::tests::{can_apply, run};
use super::super::keys::tests::{press, press_all, press_with, shift};
use super::super::mouse::tests::{clicks, selected};
use super::super::tests::{assert_focused, open, open_at, page, shown, text};
use super::tests::{go, letter, place, repeat, row};
use crate::commands::Command;
use crate::document::undo::Way;
use crate::mode::Mode;
use crate::tests::helpers::{centre, click, drag, primary, settle};
use crate::{State, show_mode};

const BLOCK: &str = "```mermaid\ngraph TD\nA\n```";
const ONE: &str = "a\n\n```mermaid\ngraph TD\nA\n```\n\nb\n";

/// The page of [`ONE`] with the caret on the diagram.
fn on_it() -> Runtime<State> {
    let rt = open_at(ONE, 20);
    assert_eq!(place(&rt), Where::On(1));
    rt
}

#[test]
fn each_key_on_a_diagram() {
    let mut rt = open("a|\n\n```mermaid\ngraph TD\nA\n```\n\nb\n");
    for (key, expected) in [
        (Key::Down, Where::On(1)),
        (Key::Down, Where::Piece(2)),
        (Key::Up, Where::On(1)),
        (Key::Up, Where::Piece(0)),
        (Key::Right, Where::On(1)),
        (Key::Right, Where::Piece(2)),
        (Key::Left, Where::On(1)),
        (Key::Left, Where::Piece(0)),
        // Neither deletes something from beside it.
        (Key::Delete, Where::On(1)),
    ] {
        if matches!(key, Key::Right | Key::Delete) && place(&rt) == Where::Piece(0) {
            press(&mut rt, Key::End);
        }
        press(&mut rt, key.clone());
        assert_eq!(place(&rt), expected, "{key:?}");
        assert_focused(&rt, "each place has the keyboard");
        assert_eq!(text(&rt), ONE, "{key:?}");
    }
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Backspace);
    assert_eq!(place(&rt), Where::On(1));
    for (key, mods) in [
        (Key::Enter, Mods::default()),
        (Key::Enter, shift()),
        (Key::Tab, Mods::default()),
        (Key::Tab, shift()),
    ] {
        press_with(&mut rt, key.clone(), mods);
        assert_eq!(text(&rt), ONE, "{key:?} {mods:?}");
        assert_eq!(place(&rt), Where::On(1), "{key:?} {mods:?}");
        assert!(!page(&rt).is_formula_open());
    }
    let typed = format!("a\n\n{BLOCK}\n\nc\n\nb\n");
    letter(&mut rt, "c");
    assert_eq!(text(&rt), typed);
    go(&mut rt, Way::Undo);
    assert_eq!(place(&rt), Where::On(1));
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    board.set_text("c");
    rt.key(primary('v'));
    settle(&mut rt);
    assert_eq!(text(&rt), typed);
    go(&mut rt, Way::Undo);
    assert_eq!(text(&rt), ONE);
}

#[test]
fn from_an_empty_row() {
    let source = format!("a\n\n{BLOCK}\n\n|\n\nb\n");
    let mut rt = open(&source);
    let before = text(&rt).to_owned();
    assert_eq!(place(&rt), Where::Row);
    press(&mut rt, Key::Backspace);
    assert_eq!(place(&rt), Where::On(1));
    assert_eq!(text(&rt), before);
    let mut rt = open(&source);
    press(&mut rt, Key::Delete);
    assert_eq!(shown(&rt), format!("a\n\n{BLOCK}\n\n|b\n"));
}

#[test]
fn a_held_key_stops_on_it() {
    for (source, key) in [
        ("a\n\n```mermaid\ngraph TD\nA\n```\n\nb|\n", Key::Backspace),
        ("|a\n\n```mermaid\ngraph TD\nA\n```\n\nb\n", Key::Delete),
    ] {
        let mut rt = open(source);
        press(&mut rt, key.clone());
        for _ in 0..10 {
            repeat(&mut rt, key.clone());
        }
        assert!(text(&rt).contains(BLOCK), "{:?}", text(&rt));
        assert!(matches!(place(&rt), Where::On(_)), "{:?}", place(&rt));
        press(&mut rt, key.clone());
        let left = text(&rt).to_owned();
        assert!(!left.contains("mermaid"), "{left:?}");
        for _ in 0..10 {
            repeat(&mut rt, key.clone());
        }
        assert_eq!(text(&rt), left);
        press(&mut rt, key);
        assert_ne!(text(&rt), left);
    }
}

#[test]
fn a_small_drag_is_a_click() {
    let below = format!("a\n\n{BLOCK}\n\nc\n\nb\n");
    for count in 0..=3 {
        let mut rt = open_at(ONE, 0);
        let middle = centre(row(&rt, 1));
        if count == 0 {
            drag(&mut rt, middle, (middle.0 + 5.0, middle.1));
        } else {
            clicks(&mut rt, middle, count);
        }
        assert_eq!(place(&rt), Where::On(1), "{count} clicks");
        letter(&mut rt, "c");
        assert_eq!(text(&rt), below, "{count} clicks");
    }
}

#[test]
fn the_caret_comes_back_onto_it() {
    let mut rt = on_it();
    for mode in [Mode::Read, Mode::Edit, Mode::Source, Mode::Edit] {
        rt.update(move |s: &mut State, tx| show_mode(s, tx, mode));
        settle(&mut rt);
    }
    assert_eq!(place(&rt), Where::On(1));
    letter(&mut rt, "c");
    go(&mut rt, Way::Undo);
    assert_eq!(place(&rt), Where::On(1));
    assert_eq!(text(&rt), ONE);
}

#[test]
fn backspace_deletes_the_block() {
    let long = format!("```mermaid\n{}\n```", "x".repeat(2_000));
    for block in [
        BLOCK,
        "```mermaid\ngraph TD\n%%\n((\n```",
        "```mermaid\nkanban\n  Todo\n```",
        "```mermaid\n```",
        "~~~ Mermaid x\ngraph TD\n\nA\n~~~",
        &long,
    ] {
        for key in [Key::Backspace, Key::Delete] {
            let source = format!("a\n\n{block}\n\nb\n");
            let mut rt = open_at(&source, 0);
            press(&mut rt, Key::Down);
            assert_eq!(place(&rt), Where::On(1), "{block:.40}");
            press(&mut rt, key.clone());
            assert_eq!(shown(&rt), "a\n\n|\n\nb\n", "{key:?} {block:.40}");
            let doc = rt.state.doc.as_ref().expect("a document");
            assert_eq!(doc.steps(Way::Undo), [StepKind::DeleteDiagram], "{key:?}");
            go(&mut rt, Way::Undo);
            assert_eq!(text(&rt), source);
            assert_eq!(place(&rt), Where::On(1));
        }
    }
}

#[test]
fn copy_takes_the_fences() {
    let quoted = "> a\n>\n> ```mermaid\n> graph TD\n> A\n> ```\n>\n> b\n";
    for (source, left) in [(ONE, "a\n\n\n\nb\n"), (quoted, "> a\n>\n> \n>\n> b\n")] {
        let mut rt = open_at(source, 0);
        press(&mut rt, Key::Down);
        let board = rune::clipboard::memory();
        rt.use_clipboard(&board);
        rt.key(primary('c'));
        settle(&mut rt);
        assert_eq!(board.text().as_deref().map(String::as_str), Some(BLOCK));
        assert_eq!(text(&rt), source);
        board.set_text("");
        rt.key(primary('x'));
        settle(&mut rt);
        assert_eq!(board.text().as_deref().map(String::as_str), Some(BLOCK));
        assert_eq!(text(&rt), left);
        go(&mut rt, Way::Undo);
        assert_eq!(text(&rt), source);
    }
}

#[test]
fn a_drag_over_a_diagram_takes_it_whole() {
    let around = |rt: &Runtime<State>| {
        let [x, y, _, height] = row(rt, 0);
        let above = (x + 1.0, y + height / 4.0);
        let [x, y, width, height] = row(rt, 2);
        (above, (x + width - 1.0, y + height / 4.0))
    };
    let rt = open_at(ONE, 0);
    let (above, below) = around(&rt);
    let middle = centre(row(&rt, 1));
    for (from, to, expected) in [
        (above, middle, format!("[a\n\n{BLOCK}|\n\nb\n")),
        (below, middle, format!("a\n\n|{BLOCK}\n\nb[\n")),
        (middle, above, format!("|a\n\n{BLOCK}[\n\nb\n")),
        (middle, below, format!("a\n\n[{BLOCK}\n\nb|\n")),
        (above, below, format!("[a\n\n{BLOCK}\n\nb|\n")),
    ] {
        let mut rt = open_at(ONE, 0);
        drag(&mut rt, from, to);
        assert_eq!(selected(&rt), expected);
    }
}

#[test]
fn shift_and_arrows_from_the_frame() {
    let source = format!("a\n\n{BLOCK}\n\nb\n\n{BLOCK}\n\nc\n");
    let first = source.find("```").expect("a diagram") as u32;
    let last = source.rfind("```m").expect("a diagram") as u32;
    for (start, key, back) in [
        (first, Key::Down, Key::Up),
        (last, Key::Up, Key::Down),
        (first, Key::Right, Key::Left),
        (last, Key::Left, Key::Right),
    ] {
        let mut rt = open_at(&source, start);
        let board = rune::clipboard::memory();
        rt.use_clipboard(&board);
        let mut copies = Vec::new();
        for _ in 0..6 {
            press_with(&mut rt, key.clone(), shift());
            rt.key(primary('c'));
            settle(&mut rt);
            let taken = board.text().expect("a copy").to_string();
            assert_eq!(taken.matches("```").count() % 2, 0, "{taken:?}");
            copies.push(taken);
        }
        assert_eq!(copies[0], BLOCK, "{key:?}");
        assert!(copies.iter().any(|copy| copy.matches(BLOCK).count() == 2));
        // At the end of the document, a key takes nothing more.
        let mut presses = 0;
        while !page(&rt).ends().range().is_empty() {
            press_with(&mut rt, back.clone(), shift());
            presses += 1;
            assert!(presses < 7, "{key:?}: {}", selected(&rt));
        }
        assert!(matches!(place(&rt), Where::On(_)), "{key:?}");
        press_with(&mut rt, key.clone(), shift());
        press(&mut rt, Key::Backspace);
        assert_eq!(text(&rt).matches(BLOCK).count(), 1, "{key:?}");
        assert!(text(&rt).contains("b\n"), "{key:?}");
    }
}

#[test]
fn which_commands_are_greyed() {
    let mut on_it = on_it();
    let mut over_three = open_at(ONE, 0);
    over_three.key(primary('a'));
    settle(&mut over_three);
    on_it.frame(0.1);
    for command in Command::all() {
        let around = matches!(
            command,
            Command::Block(BlockType::Quote | BlockType::BulletList | BlockType::NumberedList)
        );
        let on_a_diagram = around || command == Command::InsertTable;
        assert_eq!(can_apply(&on_it, command), on_a_diagram, "{command:?}");
        // Over text too, all that text can have is there.
        let over = matches!(command, Command::Text(_) | Command::Block(_))
            && command != Command::Block(BlockType::Paragraph)
            || command == Command::InsertTable;
        assert_eq!(can_apply(&over_three, command), over, "{command:?}");
    }
    assert_eq!(page(&on_it).type_of_block(ONE), None);
}

#[test]
fn a_selected_diagram_has_no_language() {
    for key in [Key::Down, Key::Up] {
        let mut rt = on_it();
        press_with(&mut rt, key.clone(), shift());
        assert!(!page(&rt).ends().range().is_empty(), "{key:?}");
        assert!(!can_apply(&rt, Command::Language), "{key:?}");
        run(&mut rt, Command::Language);
        assert_eq!(place(&rt), Where::On(1), "{key:?}");
    }
}

#[test]
fn quote_goes_around_it() {
    for (command, expected) in [
        (
            BlockType::Quote,
            "a\n\n> ```mermaid\n> graph TD\n> A\n> ```\n\nb\n",
        ),
        (
            BlockType::BulletList,
            "a\n\n- ```mermaid\n  graph TD\n  A\n  ```\n\nb\n",
        ),
        (
            BlockType::NumberedList,
            "a\n\n1. ```mermaid\n   graph TD\n   A\n   ```\n\nb\n",
        ),
    ] {
        let mut rt = on_it();
        run(&mut rt, Command::Block(command));
        assert_eq!(text(&rt), expected);
        assert_eq!(place(&rt), Where::On(1));
        run(&mut rt, Command::Block(command));
        assert_eq!(text(&rt), ONE);
        assert_eq!(place(&rt), Where::On(1));
    }
}

#[test]
fn a_table_goes_below_it() {
    let mut rt = on_it();
    run(&mut rt, Command::InsertTable);
    assert!(text(&rt).starts_with(&format!("a\n\n{BLOCK}\n\n|")));
    assert!(text(&rt).ends_with("|\n\nb\n"));
}

#[test]
fn down_on_the_last_diagram_opens_a_row() {
    let mut rt = open_at(&format!("a\n\n{BLOCK}\n"), 0);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    press_all(&mut rt, "c");
    assert_eq!(shown(&rt), format!("a\n\n{BLOCK}\n\nc|"));
}

#[test]
fn the_list_of_undo_names_it() {
    let mut rt = on_it();
    press(&mut rt, Key::Delete);
    click(&mut rt, "undo-steps");
    let menu = rt.popup_menu().expect("a list");
    let PopupEntry::Item(first) = &menu.entries()[0] else {
        panic!("a step");
    };
    assert_eq!(first.title, "Delete diagram");
}
