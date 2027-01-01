//! What the right-click menu does with the boxes and arrows of a flowchart.

use nagira_core::history::StepKind;
use nagira_markdown::flowchart::ChartPart::{self, Arrow, Box};
use rune::{Key, Runtime};

use super::super::keys::tests::press;
use super::super::on_block::tests::{go, place};
use super::super::tests::{assert_focused, click_at, page, text};
use super::back_tests::reload;
use super::tests::{click_part, drawn, go_onto, open_menu, part_of, part_rect, usable, wait};
use super::*;
use crate::document::undo::Way;
use crate::tests::acts::steps;
use crate::tests::helpers::{centre, has_text, settle};

const CHART: &str = "flowchart LR\nA[One] --> B{Two}\nB -->|yes| C\n";

fn document(code: &str) -> String {
    format!("a\n\n```mermaid\n{code}```\n\nb\n")
}

/// The page of a chart with this code between two paragraphs, as piece 1, and a clipboard of its own.
fn open(code: &str) -> Runtime<State> {
    open_document(&document(code))
}

fn open_document(source: &str) -> Runtime<State> {
    let mut rt = drawn(source);
    rt.use_clipboard(&rune::clipboard::memory());
    rt
}

fn right_click(rt: &mut Runtime<State>, part: ChartPart) {
    if part_of(rt, 1).is_none() {
        // The parts have places with a name only while the caret is on the diagram.
        go_onto(rt, 1);
    }
    let (x, y) = centre(part_rect(rt, 1, part));
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.frame(0.016);
    rt.secondary_up(x, y);
    settle(rt);
}

fn pick(rt: &mut Runtime<State>, id: &str) {
    assert!(usable(rt).iter().any(|own| own == id), "{id}");
    rt.resolve_popup(Some(id)).expect("an item");
    settle(rt);
}

/// What the menu of the page has for the chart, whether it can be picked or not.
fn of_chart(rt: &Runtime<State>) -> Vec<(&'static str, bool)> {
    let menu = rt.popup_menu().expect("a menu");
    let ids = ["add-box", "delete-element"].into_iter();
    ids.filter_map(|id| menu.find(id).map(|item| (id, item.is_enabled())))
        .collect()
}

fn last_step(rt: &Runtime<State>) -> StepKind {
    let doc = rt.state.doc.as_ref().expect("a document");
    *doc.steps(Way::Undo).first().expect("a step")
}

#[test]
fn what_the_menu_does() {
    type Row = (ChartPart, &'static str, &'static str, StepKind, ChartPart);
    let rows: [Row; 4] = [
        (
            Box(1),
            "add-box",
            "flowchart LR\nA[One] --> B{Two}\nB -->|yes| C\nB --> D[New]\n",
            StepKind::NewBox,
            Box(3),
        ),
        (
            Box(0),
            "delete-element",
            "flowchart LR\nB{Two}\nB -->|yes| C\n",
            StepKind::DeleteBox,
            Box(0),
        ),
        (
            Arrow(0),
            "delete-element",
            "flowchart LR\nA[One]\nB{Two}\nB -->|yes| C\n",
            StepKind::DeleteArrow,
            Box(0),
        ),
        (
            Arrow(1),
            "delete-element",
            "flowchart LR\nA[One] --> B{Two}\nC\n",
            StepKind::DeleteArrow,
            Box(2),
        ),
    ];
    for (part, id, after, kind, next) in rows {
        let mut rt = open(CHART);
        right_click(&mut rt, part);
        assert_eq!(part_of(&rt, 1), Some(part), "a right click selects it");
        rt.take_announcements();
        pick(&mut rt, id);
        assert_eq!(text(&rt), document(after), "{id} on {part:?}");
        assert_eq!(part_of(&rt, 1), Some(next), "{id} on {part:?}");
        assert_eq!((steps(&rt, Way::Undo), last_step(&rt)), (1, kind));
        assert_eq!(rt.take_announcements().len(), 1);
        assert_focused(&rt, id);
        wait(&mut rt);
        assert_eq!(part_of(&rt, 1), Some(next));
        // The keys go on from there.
        press(&mut rt, Key::Text("x".into()));
        assert_eq!(steps(&rt, Way::Undo), 2, "{id} on {part:?}");
        go(&mut rt, Way::Undo);
        go(&mut rt, Way::Undo);
        assert_eq!(text(&rt), document(CHART));
        assert_eq!(part_of(&rt, 1), Some(part));
    }
}

#[test]
fn what_the_menu_has() {
    let of_box: &[_] = &[("add-box", true), ("delete-element", true)];
    let of_arrow: &[_] = &[("delete-element", true)];
    for (part, expected) in [
        (Some(Box(2)), of_box),
        (Some(Arrow(1)), of_arrow),
        (None, &[("add-box", true)]),
    ] {
        let mut rt = open(CHART);
        match part {
            Some(part) => click_part(&mut rt, 1, part),
            None => go_onto(&mut rt, 1),
        }
        open_menu(&mut rt);
        assert_eq!(of_chart(&rt), expected, "{part:?}");
    }
    // Beside the chart, and on what takes no box.
    let mut rt = open(CHART);
    open_menu(&mut rt);
    assert_eq!(of_chart(&rt), []);
    for code in ["pie\n\"a\": 1\n", "flowchart LR\nA[\"One\n\"]\n", "what\n"] {
        let mut rt = open(code);
        go_onto(&mut rt, 1);
        open_menu(&mut rt);
        assert_eq!(of_chart(&rt), [], "{code:?}");
    }
}

#[test]
fn a_box_alone_and_the_first_one() {
    for (before, after) in [
        ("flowchart LR\nA --> B\n", "flowchart LR\nA --> B\nC[New]\n"),
        ("flowchart LR\n", "flowchart LR\n    A[New]\n"),
        ("", "flowchart TD\n    A[New]\n"),
    ] {
        let mut rt = open(before);
        go_onto(&mut rt, 1);
        open_menu(&mut rt);
        pick(&mut rt, "add-box");
        assert_eq!(text(&rt), document(after));
        assert!(matches!(part_of(&rt, 1), Some(Box(_))));
        assert_focused(&rt, "a new box");
    }
}

#[test]
fn with_an_open_text() {
    for (id, after) in [
        (
            "add-box",
            "flowchart LR\nA[One] --> B{Twos}\nB -->|yes| C\nB --> D[New]\n",
        ),
        ("delete-element", "flowchart LR\nA[One]\nC\n"),
    ] {
        let mut rt = open(CHART);
        click_part(&mut rt, 1, Box(1));
        press(&mut rt, Key::Enter);
        press(&mut rt, Key::Text("s".into()));
        // A blank at the end waits, and goes with the text.
        press(&mut rt, Key::Text(" ".into()));
        wait(&mut rt);
        right_click(&mut rt, Box(1));
        assert!(page(&rt).is_text_open());
        pick(&mut rt, id);
        assert_eq!(text(&rt), document(after), "{id}");
        assert!(!page(&rt).is_text_open());
        assert_focused(&rt, id);
    }
}

#[test]
fn what_is_refused_says_why() {
    let counted =
        "Arrows cannot be added or deleted while a line of this diagram is not understood.";
    let before = "flowchart LR\nA --> B\na.b --> c\nlinkStyle 0 stroke:red\n";
    for (part, id) in [(Box(0), "add-box"), (Arrow(0), "delete-element")] {
        let mut rt = open(before);
        right_click(&mut rt, part);
        rt.take_announcements();
        pick(&mut rt, id);
        assert_eq!(text(&rt), document(before));
        assert_eq!(steps(&rt, Way::Undo), 0);
        assert_eq!(part_of(&rt, 1), Some(part));
        assert!(has_text(&rt, counted), "{id}");
        let said = rt.take_announcements();
        assert!(said.iter().any(|(text, _)| text == counted), "{id}");
    }
}

#[test]
fn nothing_is_changed_that_is_not_seen() {
    let mut rt = open(CHART);
    click_part(&mut rt, 1, Box(1));
    press(&mut rt, Key::Backspace);
    wait(&mut rt);
    rt.update(|s, _| s.diagrams.fail());
    settle(&mut rt);
    open_menu(&mut rt);
    assert_eq!(
        of_chart(&rt),
        [("add-box", false), ("delete-element", false)]
    );
}

#[test]
fn the_file_changes_while_the_menu_is_open() {
    for id in ["add-box", "delete-element"] {
        let mut rt = open(CHART);
        click_part(&mut rt, 1, Box(1));
        open_menu(&mut rt);
        // The box with that number is another one now.
        let changed = document("flowchart LR\nC --> A\nA[One] --> B{Two}\n");
        reload(&mut rt, changed.clone());
        let before = place(&rt);
        pick_gone(&mut rt, id);
        assert_eq!(text(&rt), changed, "{id}");
        assert_eq!(place(&rt), before);
    }
}

/// Picks an item that was there when the menu opened.
fn pick_gone(rt: &mut Runtime<State>, id: &str) {
    rt.resolve_popup(Some(id)).expect("an item");
    settle(rt);
}

#[test]
fn the_rest_of_a_double_click_on_the_menu_leaves_the_new_box() {
    let mut rt = open(CHART);
    rt.double_click_interval = 5.0;
    right_click(&mut rt, Box(1));
    pick(&mut rt, "add-box");
    wait(&mut rt);
    let (x, y) = centre(part_rect(&rt, 1, Box(0)));
    click_at(&mut rt, x, y);
    assert_eq!(part_of(&rt, 1), Some(Box(3)));
}

#[test]
fn in_a_quote_with_windows_line_breaks() {
    let before = "> a\r\n>\r\n>```mermaid\r\n>flowchart LR\r\n>  A --> B\r\n>  B --> C\r\n>```\r\n";
    for (id, after) in [
        (
            "add-box",
            before.replace("B --> C\r\n", "B --> C\r\n>  C --> D[New]\r\n"),
        ),
        ("delete-element", before.replace(">  B --> C\r\n", "")),
    ] {
        let mut rt = open_document(before);
        right_click(&mut rt, Box(2));
        pick(&mut rt, id);
        assert_eq!(text(&rt), after, "{id}");
        go(&mut rt, Way::Undo);
        assert_eq!(text(&rt), before, "{id}");
    }
}
