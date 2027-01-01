//! The plus on a selected box, which makes a new one behind it.

use nagira_core::history::StepKind;
use nagira_markdown::flowchart::ChartPart::{self, Arrow, Box};
use rune::{Key, Runtime};

use super::super::keys::tests::{press, shift};
use super::super::on_block::tests::{go, place};
use super::super::tests::{assert_focused, click_at, page, rect_of, text};
use super::actions::go_on_from;
use super::back_tests::reload;
use super::tests::{click_part, drawn, go_onto, part_of, part_rect, usable, wait};
use super::*;
use crate::document::undo::Way;
use crate::tests::acts::steps;
use crate::tests::helpers::{centre, drag, has_text, settle};

/// More than the time of a double click, in seconds.
const LONG: f64 = 2.0;

fn document(code: &str) -> String {
    format!("a\n\n```mermaid\n{code}```\n\nb\n")
}

/// The page of a chart with this code between two paragraphs, as piece 1.
fn open(code: &str) -> Runtime<State> {
    drawn(&document(code))
}

fn plus_key(rt: &Runtime<State>) -> String {
    format!("chart-{}-plus", page(rt).ids[1])
}

pub(super) fn has_plus(rt: &Runtime<State>) -> bool {
    let key = plus_key(rt);
    rt.elements()
        .iter()
        .any(|own| own.key.as_deref() == Some(&*key))
}

fn plus(rt: &Runtime<State>) -> (f32, f32) {
    centre(rect_of(rt, &plus_key(rt)))
}

/// Clicks the plus, later than the time of a double click after the last one.
pub(super) fn click_plus(rt: &mut Runtime<State>) {
    rt.frame(LONG);
    let (x, y) = plus(rt);
    click_at(rt, x, y);
}

#[test]
fn a_click_adds_a_box() {
    for (header, x, y) in [
        ("LR", 1.0, 0.5),
        ("TD", 0.5, 1.0),
        ("RL", 0.0, 0.5),
        ("BT", 0.5, 0.0),
    ] {
        let before = format!("flowchart {header}\nA --> B{{Two}}\n");
        let mut rt = open(&before);
        click_part(&mut rt, 1, Box(1));
        let [left, top, width, height] = part_rect(&rt, 1, Box(1));
        let at = plus(&rt);
        let is_near = |own: f32, side: f32| (own - side).abs() < 0.6;
        assert!(
            is_near(at.0, left + x * width) && is_near(at.1, top + y * height),
            "{header}: {at:?}"
        );
        click_plus(&mut rt);
        let after = format!("{before}B --> C[New]\n");
        assert_eq!(text(&rt), document(&after));
        assert_eq!(part_of(&rt, 1), Some(Box(2)));
        assert_focused(&rt, header);
        let doc = rt.state.doc.as_ref().expect("a document");
        assert_eq!(doc.steps(Way::Undo), [StepKind::NewBox]);
        assert!(!has_plus(&rt), "the new box is not drawn yet");
        wait(&mut rt);
        // The plus of the new box makes the next one.
        click_plus(&mut rt);
        wait(&mut rt);
        press(&mut rt, Key::Text("x".into()));
        let after = format!("{after}C --> D[x]\n");
        assert_eq!(text(&rt), document(&after));
        while steps(&rt, Way::Undo) > 0 {
            go(&mut rt, Way::Undo);
        }
        assert_eq!(text(&rt), document(&before));
        assert_eq!(part_of(&rt, 1), Some(Box(1)));
    }
}

/// A subgraph can run to another side than the chart.
#[test]
fn the_plus_is_where_the_new_box_comes() {
    let many = (0..14).map(|at| format!("n{at}[A box with a text] --> n{}\n", at + 1));
    let turned = format!(
        "flowchart LR\nsubgraph s\ndirection LR\nA --> B\nend\n{}",
        many.collect::<String>()
    );
    let subgraph = |at| format!("subgraph s{at}\ndirection TB\na{at} --> b{at}\nend\n");
    let names: Vec<_> = (0..9).map(|at| format!("s{at}")).collect();
    let around = format!(
        "flowchart LR\nStart --> {}\n{}",
        names.join(" --> "),
        (0..9).map(subgraph).collect::<String>()
    );
    for (code, number) in [
        // The engine turns the chart, but not the subgraph.
        (&*turned, 1),
        // It turns the chart, whose arrows all end at a subgraph.
        (&*around, 0),
        // An arrow from a box to the subgraph around it.
        ("flowchart TD\nsubgraph s\ndirection LR\nA --> s\nend\n", 0),
        (
            "flowchart TD\nsubgraph s\ndirection LR\nA --> B\nend\nC --> s\n",
            1,
        ),
        (
            "flowchart TD\nsubgraph s\ndirection LR\nA --> B\nend\nC --> s\n",
            2,
        ),
        ("flowchart TD\nsubgraph s\ndirection LR\nA\nend\n", 0),
        (
            "flowchart LR\nsubgraph s\ndirection BT\nA\nend\nC --> s\n",
            0,
        ),
        // Two that cancel each other out in the whole chart.
        (
            "flowchart TD\nsubgraph s\ndirection LR\nA --> B\nend\n\
             subgraph t\ndirection RL\nD --> E\nend\n",
            1,
        ),
        (
            "flowchart TD\nsubgraph s\ndirection LR\nA --> B\nend\n\
             subgraph t\ndirection RL\nD --> E\nend\n",
            3,
        ),
        // An arrow leaves it, so it runs as the chart.
        (
            "flowchart TD\nsubgraph s\ndirection LR\nA --> B\nend\nB --> C\n",
            2,
        ),
        (
            "flowchart TD\nsubgraph s\ndirection LR\nA\nend\nA --> C\n",
            0,
        ),
        // One in the other.
        (
            "flowchart LR\nsubgraph o\ndirection TB\nsubgraph s\ndirection RL\nA --> B\nend\n\
             subgraph t\nC --> D\nend\nend\n",
            1,
        ),
        (
            "flowchart LR\nsubgraph o\ndirection TB\nsubgraph s\ndirection RL\nA --> B\nend\n\
             subgraph t\nC --> D\nend\nend\n",
            3,
        ),
    ] {
        let mut rt = open(code);
        click_part(&mut rt, 1, Box(number));
        let middle = |rt: &Runtime<State>, number| centre(part_rect(rt, 1, Box(number)));
        let (at, own) = (plus(&rt), middle(&rt, number));
        let to_plus = (at.0 - own.0, at.1 - own.1);
        click_plus(&mut rt);
        wait(&mut rt);
        // It comes behind its box in the code too, so that one keeps its number.
        let Some(Box(new)) = part_of(&rt, 1).filter(|new| *new != Box(number)) else {
            panic!("no new box: {code}");
        };
        let (new, own) = (middle(&rt, new), middle(&rt, number));
        let to_new = (new.0 - own.0, new.1 - own.1);
        // The way to the plus is along one axis, and the new box is farther off along that one.
        let (along, across) = if to_plus.0.abs() > to_plus.1.abs() {
            (to_new.0 * to_plus.0.signum(), to_new.1)
        } else {
            (to_new.1 * to_plus.1.signum(), to_new.0)
        };
        assert!(
            along > across.abs(),
            "box {number}: the plus is at {to_plus:?}, the new box at {to_new:?}\n{code}"
        );
    }
}

#[test]
fn where_there_is_a_plus() {
    let mut rt = open("flowchart LR\nA --> B\n");
    assert!(!has_plus(&rt));
    go_onto(&mut rt, 1);
    assert!(!has_plus(&rt), "on the diagram");
    click_part(&mut rt, 1, Arrow(0));
    assert!(!has_plus(&rt), "on an arrow");
    click_part(&mut rt, 1, Box(0));
    assert!(has_plus(&rt));
    press(&mut rt, Key::Enter);
    assert!(!has_plus(&rt), "with an open text");
    press(&mut rt, Key::Escape);
    assert!(has_plus(&rt));
    press(&mut rt, Key::Text("x".into()));
    wait(&mut rt);
    rt.update(|s, _| s.diagrams.fail());
    press(&mut rt, Key::Escape);
    settle(&mut rt);
    assert!(!has_plus(&rt), "after a failure");
}

#[test]
fn a_double_click_where_the_plus_comes_opens_the_box() {
    let before = "flowchart LR\nA --> B[Two]\n";
    let mut rt = open(before);
    go_onto(&mut rt, 1);
    let [left, top, width, height] = part_rect(&rt, 1, Box(1));
    let (x, y) = (left + width - 2.0, top + height / 2.0);
    rt.frame(LONG);
    click_at(&mut rt, x, y);
    assert!(has_plus(&rt) && !page(&rt).is_text_open());
    click_at(&mut rt, x, y);
    assert_eq!(text(&rt), document(before));
    assert!(page(&rt).is_text_open());
    assert_eq!(part_of(&rt, 1), Some(Box(1)));
}

#[test]
fn a_double_click_on_the_plus_makes_one_box() {
    let mut rt = open("flowchart LR\nA --> B\n");
    rt.double_click_interval = 5.0;
    click_part(&mut rt, 1, Box(1));
    rt.frame(6.0);
    let (x, y) = plus(&rt);
    for _ in 0..3 {
        click_at(&mut rt, x, y);
        wait(&mut rt);
        assert_eq!(part_of(&rt, 1), Some(Box(2)));
        assert!(!page(&rt).is_text_open());
    }
    assert_eq!(steps(&rt, Way::Undo), 1);
}

#[test]
fn a_drag_from_the_plus_selects_nothing() {
    let mut rt = open("flowchart LR\nA --> B\n");
    click_part(&mut rt, 1, Box(1));
    rt.frame(LONG);
    let from = plus(&rt);
    drag(&mut rt, from, (from.0 + 5.0, from.1 + 300.0));
    wait(&mut rt);
    assert_eq!(steps(&rt, Way::Undo), 1);
    assert_eq!(part_of(&rt, 1), Some(Box(2)));
    assert!(page(&rt).selected.is_none());
}

#[test]
fn other_presses_on_the_plus_are_for_its_box() {
    let before = "flowchart LR\nA --> B\n";
    let mut rt = open(before);
    rt.use_clipboard(&rune::clipboard::memory());
    click_part(&mut rt, 1, Box(1));
    rt.frame(LONG);
    let (x, y) = plus(&rt);
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.frame(0.016);
    rt.secondary_up(x, y);
    settle(&mut rt);
    assert_eq!(part_of(&rt, 1), Some(Box(1)));
    assert!(usable(&rt).iter().any(|id| id == "delete-element"));
    rt.resolve_popup(None).expect("a menu");
    settle(&mut rt);
    rt.frame(LONG);
    rt.physical_input(rune::PhysicalInput::Modifiers(shift()));
    click_at(&mut rt, x, y);
    assert_eq!(text(&rt), document(before));
    assert_eq!(steps(&rt, Way::Undo), 0);
}

#[test]
fn at_the_edge_of_a_wide_chart_that_scrolls() {
    let names: Vec<_> = (0..9)
        .map(|n| format!("N{n}[\"A long name<br>of a box\"]"))
        .collect();
    let before = format!(
        "> a\r\n>\r\n> ```mermaid\r\n> flowchart TD\r\n> R --> {}\r\n> ```\r\n",
        names.join(" & ")
    );
    let mut rt = drawn(&before);
    go_onto(&mut rt, 1);
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Tab);
    for _ in 1..names.len() {
        press(&mut rt, Key::Tab);
    }
    assert_eq!(part_of(&rt, 1), Some(Box(9)));
    click_plus(&mut rt);
    let after = before.replace("> ```\r\n", "> N8 --> A[New]\r\n> ```\r\n");
    assert_eq!(text(&rt).replace("n1[", "A["), after);
    go(&mut rt, Way::Undo);
    assert_eq!(text(&rt), before);
}

#[test]
fn what_is_refused_says_why() {
    let before = "flowchart LR\nA --> B\na.b --> c\nlinkStyle 0 stroke:red\n";
    let mut rt = open(before);
    click_part(&mut rt, 1, Box(0));
    click_plus(&mut rt);
    assert_eq!(text(&rt), document(before));
    assert_eq!(part_of(&rt, 1), Some(Box(0)));
    assert!(has_text(
        &rt,
        "Arrows cannot be added or deleted while a line of this diagram is not understood."
    ));
}

#[test]
fn a_press_on_a_plus_that_has_gone() {
    let mut rt = open("flowchart LR\nA --> B\n");
    click_part(&mut rt, 1, Box(1));
    let id = page(&rt).ids[1];
    // Two presses before the page is drawn again.
    rt.update(move |s, tx| {
        go_on_from(s, tx, id, Box(1));
        go_on_from(s, tx, id, Box(1));
    });
    settle(&mut rt);
    assert_eq!(steps(&rt, Way::Undo), 1);
    // The box is gone from the file.
    let changed = document("flowchart LR\nA --> C\n");
    reload(&mut rt, changed.clone());
    let before = place(&rt);
    let part: ChartPart = Box(2);
    rt.update(move |s, tx| go_on_from(s, tx, id, part));
    settle(&mut rt);
    assert_eq!((text(&rt), place(&rt)), (&*changed, before));
}
