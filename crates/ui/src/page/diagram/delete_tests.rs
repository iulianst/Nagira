//! Backspace and Delete on a part of a diagram.

use nagira_core::history::StepKind;
use nagira_markdown::flowchart::ChartPart::{self, Arrow, Box};
use rune::{Key, Mods, Runtime};

use super::super::keys::tests::{press, press_with};
use super::super::on_block::tests::{go, place, repeat};
use super::super::tests::{assert_focused, click_at, page, rect_of, text};
use super::tests::{click_part, drawn, part_of, part_rect, tall_chart, wait};
use super::*;
use crate::document::undo::Way;
use crate::tests::acts::steps;
use crate::tests::helpers::{centre, settle, text_rect};

/// The page of a chart with this code between two paragraphs, as piece 1.
fn open(code: &str) -> Runtime<State> {
    drawn(&document(code))
}

fn document(code: &str) -> String {
    format!("a\n\n```mermaid\nflowchart LR\n{code}```\n\nb\n")
}

/// The name of the box that is selected.
fn own_name(rt: &Runtime<State>) -> Option<String> {
    let piece = page(rt).own_part()?.piece;
    let code = code_of(text(rt), &page(rt).split.pieces, piece);
    let chart = read(&code, &LIMITS).expect("a chart");
    match part_of(rt, piece)? {
        Box(number) => Some(chart.boxes()[number as usize].name.clone()),
        Arrow(_) => None,
    }
}

fn announced(rt: &mut Runtime<State>) -> Vec<String> {
    let said = rt.take_announcements();
    said.into_iter().map(|(text, _)| text).collect()
}

#[test]
fn a_press_deletes_one_part() {
    for key in [Key::Backspace, Key::Delete] {
        for is_drawn in [false, true] {
            let mut rt = open("A --> B[Go] --> C\n");
            click_part(&mut rt, 1, Box(1));
            announced(&mut rt);
            press(&mut rt, key.clone());
            if is_drawn {
                wait(&mut rt);
            }
            for _ in 0..10 {
                repeat(&mut rt, key.clone());
            }
            assert_eq!(text(&rt), document("A\nC\n"));
            assert_eq!(announced(&mut rt), ["Deleted box Go."]);
            assert!(own_name(&rt).is_some(), "the nearest one is selected");
            assert_focused(&rt, "after it");
            let doc = rt.state.doc.as_ref().expect("a document");
            assert_eq!(doc.steps(Way::Undo), [StepKind::DeleteBox]);
        }
    }
}

#[test]
fn shift_and_ctrl_change_nothing_about_it() {
    for key in [Key::Backspace, Key::Delete] {
        for (shift, ctrl) in [(true, false), (false, true)] {
            let mut rt = open("A --> B[Go] --> C\n");
            click_part(&mut rt, 1, Box(1));
            let mods = Mods {
                shift,
                ctrl,
                ..Mods::default()
            };
            press_with(&mut rt, key.clone(), mods);
            assert_eq!(text(&rt), document("A\nC\n"), "{key:?} {mods:?}");
        }
    }
}

#[test]
fn the_nearest_box_is_selected() {
    for (code, part, expected) in [
        // A long box moves the middle of the next one away.
        ("A --> B --> C[A very long text in it]\n", Box(1), "A"),
        ("A[A very long text in it] --> B --> C\n", Box(1), "C"),
        ("A --> B --> C --> D\n", Box(3), "C"),
        ("A --> B\nA --> C\nA --> D\n", Box(2), "B"),
    ] {
        let mut rt = open(code);
        click_part(&mut rt, 1, part);
        press(&mut rt, Key::Delete);
        let first = own_name(&rt);
        assert!(first.is_some(), "{code}");
        if code.starts_with("A --> B\n") {
            // The one above and the one below are as near.
            assert_ne!(first.as_deref(), Some("A"));
        } else {
            assert_eq!(first.as_deref(), Some(expected), "{code}");
        }
        wait(&mut rt);
        assert_eq!(own_name(&rt), first, "{code}");
    }
}

#[test]
fn down_to_nothing() {
    let mut rt = open("A --> B --> C\n");
    click_part(&mut rt, 1, Box(0));
    let mut found = Vec::new();
    for _ in 0..4 {
        press(&mut rt, Key::Backspace);
        repeat(&mut rt, Key::Backspace);
        wait(&mut rt);
        found.push(text(&rt).to_owned());
        assert_focused(&rt, "each time");
    }
    let expected = [
        document("B --> C\n"),
        document("C\n"),
        document(""),
        "a\n\n\n\nb\n".to_owned(),
    ];
    assert_eq!(found, expected);
    for expected in expected.iter().rev().skip(1) {
        go(&mut rt, Way::Undo);
        assert_eq!(text(&rt), expected);
    }
    go(&mut rt, Way::Undo);
    assert_eq!(text(&rt), document("A --> B --> C\n"));
    assert_eq!(steps(&rt, Way::Undo), 0);
}

#[test]
fn the_last_box_leaves_the_frame() {
    let mut rt = open("A[One]\n");
    click_part(&mut rt, 1, Box(0));
    press(&mut rt, Key::Delete);
    assert_eq!(place(&rt), Where::On(1));
    assert_eq!(text(&rt), document(""));
    wait(&mut rt);
    for _ in 0..3 {
        repeat(&mut rt, Key::Delete);
    }
    assert_eq!(text(&rt), document(""), "a held key leaves the block");
}

#[test]
fn an_arrow_goes_alone() {
    for (code, part, expected, said) in [
        (
            "A[One] --> B[Two]\nA -->|again| B\n",
            Arrow(0),
            "A[One]\nB[Two]\nA -->|again| B\n",
            "Deleted arrow One to Two.",
        ),
        (
            "A[One] --> B[Two]\nA -->|again| B\n",
            Arrow(1),
            "A[One] --> B[Two]\n",
            "Deleted arrow One to Two.",
        ),
        (
            "A & B --> C\n",
            Arrow(1),
            "A & B\nA --> C\n",
            "Deleted arrow B to C.",
        ),
    ] {
        let mut rt = open(code);
        click_part(&mut rt, 1, part);
        announced(&mut rt);
        press(&mut rt, Key::Delete);
        assert_eq!(text(&rt), document(expected));
        assert_eq!(announced(&mut rt), [said]);
        let doc = rt.state.doc.as_ref().expect("a document");
        assert_eq!(doc.steps(Way::Undo), [StepKind::DeleteArrow]);
    }
}

#[test]
fn undo_selects_it_again() {
    let code = "A --> B\nB -->|yes| C\n";
    for part in [Box(1), Arrow(1), Box(2)] {
        let mut rt = open(code);
        click_part(&mut rt, 1, part);
        press(&mut rt, Key::Delete);
        let after = (text(&rt).to_owned(), part_of(&rt, 1));
        wait(&mut rt);
        for _ in 0..2 {
            go(&mut rt, Way::Undo);
            assert_eq!(text(&rt), document(code));
            assert_eq!(part_of(&rt, 1), Some(part));
            assert_focused(&rt, "after an undo");
            go(&mut rt, Way::Redo);
            assert_eq!((text(&rt).to_owned(), part_of(&rt, 1)), after);
        }
        go(&mut rt, Way::Undo);
        press(&mut rt, Key::Delete);
        assert_eq!(text(&rt), after.0, "it is the same part");
    }
}

/// Deletes a part, and checks that the document is the same.
fn assert_refused(rt: &mut Runtime<State>, part: ChartPart) {
    let before = text(rt).to_owned();
    click_part(rt, 1, part);
    announced(rt);
    for _ in 0..2 {
        press(rt, Key::Delete);
        repeat(rt, Key::Delete);
        assert_eq!(text(rt), before);
        assert_eq!(part_of(rt, 1), Some(part), "it is still selected");
        assert_eq!(steps(rt, Way::Undo), 0);
    }
}

#[test]
fn what_cannot_be_deleted_stays() {
    // Mermaid can take the second line for an arrow, and count it.
    let mut rt = open("A --> B\na.b --> c\nB --> C\nlinkStyle 0 stroke:red\n");
    assert_refused(&mut rt, Arrow(1));
}

#[test]
fn nothing_else_is_deleted_after_a_failure() {
    let mut rt = open("A --> B --> C\n");
    click_part(&mut rt, 1, Box(1));
    press(&mut rt, Key::Delete);
    wait(&mut rt);
    rt.update(|s, _| s.diagrams.fail());
    settle(&mut rt);
    assert_eq!(text(&rt), document("A\nC\n"));
    let part = part_of(&rt, 1);
    assert!(part.is_some());
    press(&mut rt, Key::Delete);
    assert_eq!(text(&rt), document("A\nC\n"));
    assert_eq!(part_of(&rt, 1), part);
    go(&mut rt, Way::Undo);
    assert_eq!(text(&rt), document("A --> B --> C\n"));
    assert_eq!(part_of(&rt, 1), Some(Box(1)));
}

#[test]
fn nothing_is_deleted_that_is_not_seen() {
    for fails in [true, false] {
        let mut rt = open("A --> B --> C\n");
        click_part(&mut rt, 1, Box(1));
        press(&mut rt, Key::Delete);
        wait(&mut rt);
        go(&mut rt, Way::Undo);
        // The last drawing goes with the caret.
        press(&mut rt, Key::Escape);
        press(&mut rt, Key::Down);
        assert_eq!(place(&rt), Where::Piece(2));
        rt.update(move |s, _| {
            if fails {
                s.diagrams.fail();
            } else {
                s.diagrams.clear();
            }
        });
        settle(&mut rt);
        go(&mut rt, Way::Redo);
        assert_eq!(text(&rt), document("A\nC\n"));
        let part = part_of(&rt, 1);
        assert!(part.is_some());
        press(&mut rt, Key::Delete);
        assert_eq!(text(&rt), document("A\nC\n"), "fails: {fails}");
        assert_eq!(part_of(&rt, 1), part);
        assert_eq!(steps(&rt, Way::Undo), 1);
        if !fails {
            wait(&mut rt);
            press(&mut rt, Key::Delete);
            assert_ne!(text(&rt), document("A\nC\n"), "it is seen now");
        }
    }
}

#[test]
fn what_is_selected_next_is_in_view() {
    let mut rt = drawn(&tall_chart());
    rt.wheel_xy(400.0, 300.0, 0.0, -1000.0);
    settle(&mut rt);
    let (x, y) = centre(text_rect(&rt, "N16"));
    click_at(&mut rt, x, y);
    assert_eq!(part_of(&rt, 1), Some(Box(16)));
    for _ in 0..3 {
        press(&mut rt, Key::Delete);
        wait(&mut rt);
        let part = part_of(&rt, 1).expect("a box");
        let [_, top, _, height] = part_rect(&rt, 1, part);
        assert!(top > 60.0 && top + height < 700.0, "{part:?} at {top}");
    }
}

#[test]
fn in_a_quote_with_windows_line_breaks() {
    let source = "> a\r\n>\r\n> ```mermaid\r\n> flowchart LR\r\n>   A --> B --> C\r\n>   %% note\r\n\
                  >   style B fill:#eee\r\n> ```\r\n>\r\n> b\r\n";
    let mut rt = drawn(source);
    click_part(&mut rt, 1, Box(1));
    press(&mut rt, Key::Backspace);
    let expected = "> a\r\n>\r\n> ```mermaid\r\n> flowchart LR\r\n>   A\r\n>   C\r\n>   %% note\r\n\
                    > ```\r\n>\r\n> b\r\n";
    assert_eq!(text(&rt), expected);
    go(&mut rt, Way::Undo);
    assert_eq!(text(&rt), source);
}

#[test]
fn at_the_edges_of_a_document() {
    for (before, after) in [
        // It is all there is, and has no line break at the end.
        (
            "```mermaid\ngraph LR\nA --> B --> C\n```",
            "```mermaid\ngraph LR\nA\nC\n```",
        ),
        (
            "```mermaid\rgraph LR\rA --> B --> C\r```\r",
            "```mermaid\rgraph LR\rA\rC\r```\r",
        ),
        (
            "~~~~ mermaid\n\tgraph LR\n\tA --> B --> C\n~~~~\nb",
            "~~~~ mermaid\n\tgraph LR\n\tA\n\tC\n~~~~\nb",
        ),
        (
            "> - ```mermaid\n>   graph LR\n>   A --> B --> C\n>   ```\n>   b",
            "> - ```mermaid\n>   graph LR\n>   A\n>   C\n>   ```\n>   b",
        ),
        (
            "```mermaid\ngraph LR; A --> B --> C\n```\n",
            "```mermaid\ngraph LR; A; C\n```\n",
        ),
    ] {
        let mut rt = drawn(before);
        click_part(&mut rt, 0, Box(1));
        press(&mut rt, Key::Delete);
        assert_eq!(text(&rt), after);
        go(&mut rt, Way::Undo);
        assert_eq!(text(&rt), before);
        assert_eq!(part_of(&rt, 0), Some(Box(1)));
    }
}

#[test]
fn what_is_selected_next_is_in_view_sideways() {
    // All side by side below the first one.
    let below: Vec<_> = (1..18).map(|n| format!("N{n}[A long name]")).collect();
    let code = format!("N0[Top] --> {}\n", below.join(" & "));
    let source = document(&code).replace("flowchart LR", "flowchart TD");
    let mut rt = drawn(&source);
    rt.update(|s: &mut State, _| {
        s.on_page(|page, doc| page.go_into(doc.text(), 1, true));
    });
    settle(&mut rt);
    let scroll = format!("diagram-scroll-{}", page(&rt).ids[1]);
    let [left, top, width, _] = rect_of(&rt, &scroll);
    rt.wheel_xy(500.0, top + 20.0, -400.0, 0.0);
    settle(&mut rt);
    let (x, y) = centre(part_rect(&rt, 1, Box(6)));
    click_at(&mut rt, x, y);
    assert_eq!(part_of(&rt, 1), Some(Box(6)));
    for _ in 0..4 {
        press(&mut rt, Key::Delete);
        wait(&mut rt);
        let part = part_of(&rt, 1).expect("a box");
        let [start, _, own, _] = part_rect(&rt, 1, part);
        assert!(
            left <= start && start + own <= left + width,
            "{part:?} at {start}"
        );
    }
}

#[test]
fn a_release_after_a_deletion_selects_nothing_else() {
    for is_drawn in [true, false] {
        let mut rt = open("A --> B --> C --> D\n");
        click_part(&mut rt, 1, Box(0));
        let (x, y) = centre(part_rect(&rt, 1, Box(2)));
        rt.pointer_down(x, y);
        settle(&mut rt);
        assert_eq!(part_of(&rt, 1), Some(Box(2)));
        press(&mut rt, Key::Delete);
        assert_eq!(text(&rt), document("A --> B\nD\n"));
        if is_drawn {
            wait(&mut rt);
        }
        let next = part_of(&rt, 1);
        assert!(next.is_some());
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert_eq!(part_of(&rt, 1), next);
        go(&mut rt, Way::Undo);
        assert_eq!(text(&rt), document("A --> B --> C --> D\n"));
        assert_eq!(part_of(&rt, 1), Some(Box(2)));
    }
}

#[test]
fn a_press_that_slips_after_a_deletion_does_not_select_the_diagram() {
    let mut rt = open("A --> B --> C --> D\n");
    click_part(&mut rt, 1, Box(2));
    let (x, y) = centre(part_rect(&rt, 1, Box(1)));
    rt.pointer_down(x, y);
    settle(&mut rt);
    press(&mut rt, Key::Delete);
    wait(&mut rt);
    let after = document("A\nC --> D\n");
    assert_eq!(text(&rt), after);
    rt.pointer_move(x + 8.0, y);
    settle(&mut rt);
    rt.pointer_up(x + 8.0, y);
    settle(&mut rt);
    assert_eq!(place(&rt), Where::On(1));
    assert!(page(&rt).selected.is_none());
    press(&mut rt, Key::Text("x".to_owned()));
    assert!(text(&rt).contains("A\nC --> D\n"), "{:?}", text(&rt));
}

#[test]
fn the_wheel_wins_over_the_part_that_is_awaited() {
    let mut rt = drawn(&tall_chart());
    click_part(&mut rt, 1, Box(1));
    press(&mut rt, Key::Delete);
    rt.wheel_xy(400.0, 300.0, 0.0, -1000.0);
    settle(&mut rt);
    let before = rt.state.scroll_y;
    assert!(before > 500.0, "{before}");
    wait(&mut rt);
    assert!(
        (rt.state.scroll_y - before).abs() < 100.0,
        "{before} and {}",
        rt.state.scroll_y
    );
}
