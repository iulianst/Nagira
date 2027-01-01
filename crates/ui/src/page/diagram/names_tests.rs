//! What a screen reader gets of a flowchart, as the tree that Rune gives it.

use nagira_i18n::Localizer;
use nagira_markdown::flowchart::ChartPart::{Arrow, Box};
use rune::{Key, Runtime};

use super::super::keys::tests::press;
use super::super::tests::page;
use super::new_tests::add_key;
use super::tests::{click_part, drawn, go_onto, wait};
use super::*;
use crate::tests::helpers::settle;

const CHART: &str = "flowchart TD\nA[Start] --> B{Ready?}\nB -->|Yes| C[Go]\nB -->|No| D[Wait]\n\
                     D --> B\nA ~~~ C\n";

fn open(code: &str) -> Runtime<State> {
    drawn(&format!("a\n\n```mermaid\n{code}```\n\nb\n"))
}

/// The name, the description and the value of what has the focus.
fn focused(rt: &Runtime<State>) -> [String; 3] {
    let tree = rt.accessibility_tree();
    let mut nodes = tree.nodes.iter();
    let (_, node) = nodes
        .find(|(id, _)| *id == tree.focus)
        .expect("what has the focus");
    [node.label(), node.description(), node.value()].map(|own| own.unwrap_or_default().to_owned())
}

fn assert_named(rt: &Runtime<State>, [name, description]: [&str; 2], what: &str) {
    let [own_name, own_description, _] = focused(rt);
    assert_eq!(
        [&*own_name, &*own_description],
        [name, description],
        "{what}"
    );
}

/// Whether anything in the tree has this name.
fn has_name(rt: &Runtime<State>, name: &str) -> bool {
    let tree = rt.accessibility_tree();
    tree.nodes
        .iter()
        .any(|(_, node)| node.label() == Some(name))
}

#[test]
fn what_a_screen_reader_gets() {
    type Row = (
        &'static str,
        [&'static str; 2],
        [&'static str; 2],
        &'static str,
    );
    let rows: [Row; 4] = [
        (
            "en-US",
            ["Flowchart, 4 boxes, 4 arrows", "Enter edits it."],
            ["Box Ready?", "2 of 4. Arrows to Go, Wait."],
            "Arrow Ready? to Wait",
        ),
        (
            "en-GB",
            ["Flowchart, 4 boxes, 4 arrows", "Enter edits it."],
            ["Box Ready?", "2 of 4. Arrows to Go, Wait."],
            "Arrow Ready? to Wait",
        ),
        (
            "es-ES",
            [
                "Diagrama de flujo, 4 cuadros, 4 flechas",
                "Intro para editarlo.",
            ],
            ["Cuadro Ready?", "2 de 4. Flechas a Go, Wait."],
            "Flecha de Ready? a Wait",
        ),
        (
            "fr-FR",
            [
                "Organigramme, 4 boîtes, 4 flèches",
                "Entrée pour le modifier.",
            ],
            ["Boîte Ready?", "2 sur 4. Flèches vers Go, Wait."],
            "Flèche de Ready? vers Wait",
        ),
    ];
    for (language, chart, own_box, arrow) in rows {
        let mut rt = open(CHART);
        rt.update(move |s: &mut State, _| {
            s.localizer = Localizer::for_locale(Some(language)).into();
        });
        settle(&mut rt);
        assert!(has_name(&rt, chart[0]), "{language}, without the caret");
        go_onto(&mut rt, 1);
        assert_named(&rt, chart, language);
        click_part(&mut rt, 1, Box(1));
        assert_named(&rt, own_box, language);
        assert_eq!(focused(&rt)[2], "Ready?");
        click_part(&mut rt, 1, Arrow(2));
        assert_named(&rt, [arrow, ""], language);
        assert_eq!(focused(&rt)[2], "No");
    }
}

#[test]
fn charts_with_few_parts() {
    for (code, name, own) in [
        (
            "flowchart LR\nA[One]\n",
            "Flowchart, 1 box, 0 arrows",
            ["Box One", "1 of 1."],
        ),
        (
            "flowchart LR\nA[\" \"] --> A\n",
            "Flowchart, 1 box, 1 arrow",
            ["Box A", "1 of 1. Arrow to A."],
        ),
        (
            "flowchart LR\nA[One<br>two] --> s\nsubgraph s [\"The group\"]\nB\nend\n",
            "Flowchart, 2 boxes, 1 arrow",
            ["Box One two", "1 of 2. Arrow to The group."],
        ),
        (
            "flowchart LR\nA --> s\nsubgraph s [\"One &amp; <br>#quot;two#quot;\"]\nB\nend\n",
            "Flowchart, 2 boxes, 1 arrow",
            ["Box A", "1 of 2. Arrow to One & \"two\"."],
        ),
        (
            "flowchart LR\nA --> s\nsubgraph s [\" \"]\nB\nend\n",
            "Flowchart, 2 boxes, 1 arrow",
            ["Box A", "1 of 2. Arrow to s."],
        ),
    ] {
        let mut rt = open(code);
        go_onto(&mut rt, 1);
        assert_named(&rt, [name, "Enter edits it."], code);
        press(&mut rt, Key::Enter);
        assert_named(&rt, own, code);
    }
}

#[test]
fn the_name_follows_the_code() {
    let mut rt = open("flowchart LR\nA[One] --> B[Two]\n");
    click_part(&mut rt, 1, Box(1));
    press(&mut rt, Key::Text("x".into()));
    assert_named(&rt, ["Box Twox", "2 of 2."], "before the drawing");
    wait(&mut rt);
    assert_named(&rt, ["Box Twox", "2 of 2."], "after it");
    press(&mut rt, Key::Escape);
    rt.key(add_key());
    settle(&mut rt);
    assert_named(&rt, ["Box New", "3 of 3."], "a new box");
    wait(&mut rt);
    press(&mut rt, Key::Up);
    press(&mut rt, Key::Left);
    assert_named(
        &rt,
        ["Box Twox", "2 of 3. Arrow to New."],
        "the one before it",
    );
}

#[test]
fn what_has_no_parts() {
    for (code, expected) in [
        ("pie\n\"a\": 1\n", ["Diagram", "pie\n\"a\": 1"]),
        ("flowchart LR\n", ["Empty flowchart", ""]),
        ("", ["Empty diagram", ""]),
    ] {
        let mut rt = open(code);
        assert!(has_name(&rt, expected[0]), "{code:?}");
        go_onto(&mut rt, 1);
        assert_named(&rt, expected, code);
    }
}

#[test]
fn what_cannot_be_read() {
    let long = "x".repeat(1_001);
    let flowchart = format!("flowchart LR\nA --> B\n%% {long}\n");
    let other = format!("sequenceDiagram\nA->>B: {long}\n");
    let source_only = "This diagram can only be changed in Source Edit.";
    for (code, expected) in [
        ("flowchart LR\nA[\"one\ntwo\"] --> B\n", source_only),
        (&*flowchart, ""),
        (&*other, other.trim_end()),
    ] {
        let mut rt = open(code);
        assert!(has_name(&rt, "Diagram"), "{code:?}");
        go_onto(&mut rt, 1);
        assert_named(&rt, ["Diagram", expected], code);
    }
}

#[test]
fn no_code_is_told_of_a_flowchart() {
    let mut rt = open(CHART);
    let check = |rt: &Runtime<State>| {
        let tree = rt.accessibility_tree();
        for (_, node) in &tree.nodes {
            for told in [node.label(), node.description(), node.value()] {
                assert!(!told.unwrap_or_default().contains("-->"), "{told:?}");
            }
        }
    };
    check(&rt);
    go_onto(&mut rt, 1);
    check(&rt);
    press(&mut rt, Key::Enter);
    check(&rt);
    assert!(page(&rt).own_part().is_some());
}
