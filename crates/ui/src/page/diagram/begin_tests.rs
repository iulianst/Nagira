//! An empty flowchart, and the first box of it.

use nagira_core::history::StepKind;
use nagira_markdown::flowchart::{ChartPart::Box, Refused};
use rune::{Key, Runtime};

use super::super::keys::tests::{press, press_with};
use super::super::on_block::tests::{go, place};
use super::super::tests::{assert_focused, click_at, page, rect_of, text};
use super::actions::begin_chart;
use super::back_tests::reload;
use super::new_tests::add_key;
use super::note::Note;
use super::tests::{click_part, drawn, go_onto, part_of, wait};
use super::*;
use crate::document::undo::Way;
use crate::mode::Mode;
use crate::show_mode;
use crate::tests::acts::steps;
use crate::tests::helpers::{centre, has_text, settle};

const FLOWCHART: &str = "Empty flowchart";
const DIAGRAM: &str = "Empty diagram";

fn add(rt: &mut Runtime<State>) {
    press_with(rt, Key::Enter, add_key().mods);
}

fn plus(rt: &Runtime<State>) -> (f32, f32) {
    centre(rect_of(rt, &format!("begin-{}", page(rt).ids[1])))
}

#[test]
fn the_first_box() {
    for (before, after, name) in [
        (
            "a\n\n```mermaid\n```\n\nb\n",
            "a\n\n```mermaid\nflowchart TD\n    A[New]\n```\n\nb\n",
            DIAGRAM,
        ),
        (
            "a\n\n```mermaid\n\n```\n",
            "a\n\n```mermaid\nflowchart TD\n    A[New]\n```\n",
            DIAGRAM,
        ),
        (
            "a\n\n```mermaid\n%% note\n```\n",
            "a\n\n```mermaid\n%% note\nflowchart TD\n    A[New]\n```\n",
            DIAGRAM,
        ),
        (
            "a\n\n```mermaid\nflowchart LR\n```\n",
            "a\n\n```mermaid\nflowchart LR\n    A[New]\n```\n",
            FLOWCHART,
        ),
        (
            "a\n\n```mermaid\ngraph LR\n  classDef x fill:red\n```\n",
            "a\n\n```mermaid\ngraph LR\n  classDef x fill:red\n  A[New]\n```\n",
            FLOWCHART,
        ),
        (
            "> a\n>\n> ```mermaid\n> ```\n",
            "> a\n>\n> ```mermaid\n> flowchart TD\n>     A[New]\n> ```\n",
            DIAGRAM,
        ),
        (
            "- a\r\n\r\n  ```mermaid\r\n  ```\r\n",
            "- a\r\n\r\n  ```mermaid\r\n  flowchart TD\r\n      A[New]\r\n  ```\r\n",
            DIAGRAM,
        ),
        (
            "a\n\n~~~mermaid\n~~~",
            "a\n\n~~~mermaid\nflowchart TD\n    A[New]\n~~~",
            DIAGRAM,
        ),
    ] {
        for is_click in [false, true] {
            let mut rt = drawn(before);
            assert!(has_text(&rt, name), "{before:?}");
            if is_click {
                let (x, y) = plus(&rt);
                click_at(&mut rt, x, y);
            } else {
                go_onto(&mut rt, 1);
                press(&mut rt, Key::Enter);
                assert_eq!(text(&rt), before, "Enter does nothing");
                assert_eq!(place(&rt), Where::On(1));
                add(&mut rt);
            }
            assert_eq!(text(&rt), after, "{before:?} {is_click}");
            assert_eq!(part_of(&rt, 1), Some(Box(0)));
            assert!(!page(&rt).is_text_open());
            assert_focused(&rt, "the new box");
            let doc = rt.state.doc.as_ref().expect("a document");
            assert_eq!(doc.steps(Way::Undo), [StepKind::NewBox]);
            press(&mut rt, Key::Text("x".to_owned()));
            assert_eq!(text(&rt), after.replace("New", "x"));
            wait(&mut rt);
            assert!(has_text(&rt, "x") && !has_text(&rt, name));
            go(&mut rt, Way::Undo);
            go(&mut rt, Way::Undo);
            assert_eq!(text(&rt), before);
            if !is_click {
                assert_eq!(place(&rt), Where::On(1));
            }
            wait(&mut rt);
            assert!(has_text(&rt, name));
        }
    }
}

#[test]
fn delete_all_and_begin_again() {
    let document = |code: &str| format!("a\n\n```mermaid\nflowchart LR\n{code}```\n\nb\n");
    let mut rt = drawn(&document("A[Old] --> B\n%% x\n"));
    click_part(&mut rt, 1, Box(1));
    press(&mut rt, Key::Delete);
    wait(&mut rt);
    press(&mut rt, Key::Delete);
    assert_eq!(text(&rt), document("%% x\n"));
    assert_eq!(place(&rt), Where::On(1));
    assert!(!has_text(&rt, "Old"));
    // Before the thread has told that there is nothing to draw, and after.
    for is_told in [false, true] {
        if is_told {
            wait(&mut rt);
            assert!(has_text(&rt, FLOWCHART));
        }
        add(&mut rt);
        assert_eq!(text(&rt), document("    A[New]\n%% x\n"), "{is_told}");
        assert!(
            !has_text(&rt, "Old"),
            "a box that is gone does not come back"
        );
        assert_eq!(part_of(&rt, 1), Some(Box(0)));
        wait(&mut rt);
        assert!(has_text(&rt, "New"));
        press(&mut rt, Key::Backspace);
        assert_eq!(text(&rt), document("%% x\n"));
    }
    wait(&mut rt);
    // A new press deletes the diagram.
    press(&mut rt, Key::Backspace);
    assert_eq!(text(&rt), "a\n\n\n\nb\n");
}

#[test]
fn read_mode_is_as_before() {
    for before in [
        "a\n\n```mermaid\n%% note\n```\n",
        "a\n\n```mermaid\nflowchart LR\n```\n",
    ] {
        let mut rt = drawn(before);
        rt.update(|s, tx| show_mode(s, tx, Mode::Read));
        settle(&mut rt);
        wait(&mut rt);
        assert!(has_text(&rt, "This diagram cannot be drawn."));
        assert!(!has_text(&rt, FLOWCHART) && !has_text(&rt, DIAGRAM));
    }
}

#[test]
fn an_empty_one_with_a_line_that_is_not_understood() {
    let before = "a\n\n```mermaid\nflowchart LR\n???\n```\n";
    let mut rt = drawn(before);
    assert!(has_text(&rt, "Line 2 of this diagram cannot be read."));
    assert!(!has_text(&rt, FLOWCHART));
    go_onto(&mut rt, 1);
    add(&mut rt);
    assert_eq!(text(&rt), before);
}

#[test]
fn two_clicks_make_one_box() {
    let mut rt = drawn("a\n\n```mermaid\n```\n");
    let (x, y) = plus(&rt);
    click_at(&mut rt, x, y);
    click_at(&mut rt, x, y);
    wait(&mut rt);
    assert_eq!(
        text(&rt),
        "a\n\n```mermaid\nflowchart TD\n    A[New]\n```\n"
    );
    assert_eq!(steps(&rt, Way::Undo), 1);
}

#[test]
fn the_rest_of_a_double_click_leaves_the_new_box() {
    let mut rt = drawn("a\n\n```mermaid\n```\n");
    // Later than the time of a double click after the start.
    rt.double_click_interval = 5.0;
    rt.frame(6.0);
    let (x, y) = plus(&rt);
    for _ in 0..3 {
        click_at(&mut rt, x, y);
        wait(&mut rt);
        assert_eq!(part_of(&rt, 1), Some(Box(0)));
        assert!(!page(&rt).is_text_open());
    }
    assert_eq!(steps(&rt, Way::Undo), 1);
}

#[test]
fn a_press_on_a_plus_that_has_gone() {
    let mut rt = drawn("a\n\n```mermaid\n```\n");
    let id = page(&rt).ids[1];
    // Two presses before the page is drawn again.
    rt.update(move |s, tx| {
        begin_chart(s, tx, id);
        begin_chart(s, tx, id);
    });
    settle(&mut rt);
    assert_eq!(part_of(&rt, 1), Some(Box(0)));
    assert_eq!(steps(&rt, Way::Undo), 1);
    // The file has changed on the disk since the press.
    for changed in [
        "a\n\n```mermaid\nflowchart LR\nA[Old]\n```\n",
        "a\n\n```rust\n```\n",
    ] {
        let mut rt = drawn("a\n\n```mermaid\n```\n");
        let id = page(&rt).ids[1];
        reload(&mut rt, changed.to_owned());
        assert_eq!(page(&rt).ids[1], id);
        let before = place(&rt);
        rt.update(move |s, tx| begin_chart(s, tx, id));
        settle(&mut rt);
        assert_eq!(text(&rt), changed);
        assert_eq!(place(&rt), before);
    }
}

#[test]
fn no_room_for_the_first_box() {
    let line = format!("%% {}\n", "x".repeat(900));
    let code = line.repeat(LIMITS.bytes / line.len());
    let rest = LIMITS.bytes - 10 - code.len();
    let before = format!("a\n\n```mermaid\n{code}%%{}\n```\n", "x".repeat(rest));
    let mut rt = drawn(&before);
    let (x, y) = plus(&rt);
    click_at(&mut rt, x, y);
    assert_eq!(text(&rt), before);
    let note = rt.state.diagram_note();
    assert_eq!(note, Some(Note::Refused(Refusal::New(Refused::TooLarge))));
}
