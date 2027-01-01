//! Ctrl+Enter makes a new box.

use nagira_core::history::StepKind;
use nagira_markdown::flowchart::ChartPart::{self, Arrow, Box};
use rune::{Ime, Key, KeyEvent, KeyPlatform, Mods, Runtime};

use super::super::keys::tests::{press, press_with};
use super::super::on_block::tests::{go, place};
use super::super::tests::{assert_focused, click_at, page, put_caret, rect_of, text};
use super::tests::{click_part, drawn, go_onto, part_of, part_rect, wait};
use super::*;
use crate::document::undo::Way;
use crate::tests::acts::steps;
use crate::tests::helpers::{centre, has_text, primary, settle};

const COUNTED: &str =
    "Arrows cannot be added or deleted while a line of this diagram is not understood.";

fn document(code: &str) -> String {
    format!("a\n\n```mermaid\n{code}```\n\nb\n")
}

/// The page of a chart with this code between two paragraphs, as piece 1.
fn open(code: &str) -> Runtime<State> {
    drawn(&document(code))
}

pub(super) fn add_key() -> KeyEvent {
    KeyEvent {
        key: Key::Enter,
        ..primary('x')
    }
}

/// The same key with Control or Command, whichever is the main key of the platform that is set. `primary` has that of
/// the system the test runs on.
pub(super) fn on_any_platform(event: &KeyEvent) -> KeyEvent {
    KeyEvent {
        key: event.key.clone(),
        mods: Mods::CMD,
    }
}

fn add(rt: &mut Runtime<State>) {
    press_with(rt, Key::Enter, add_key().mods);
}

fn letters(rt: &mut Runtime<State>, all: &str) {
    for letter in all.chars() {
        press(rt, Key::Text(letter.to_string()));
    }
}

fn announced(rt: &mut Runtime<State>) -> Vec<String> {
    let said = rt.take_announcements();
    said.into_iter().map(|(text, _)| text).collect()
}

/// Where the field of the part is that is selected.
fn own_rect(rt: &Runtime<State>) -> [f32; 4] {
    rect_of(rt, &page(rt).active_key())
}

/// The code of the chart.
fn code(rt: &Runtime<State>) -> String {
    code_of(text(rt), &page(rt).split.pieces, 1)
}

#[test]
fn ways_to_a_new_box() {
    type Row = (&'static str, Option<ChartPart>, bool, &'static str, u32);
    let rows: [Row; 9] = [
        // From a box that is selected, and from its open text.
        (
            "A --> B\n",
            Some(Box(1)),
            false,
            "A --> B\nB --> C[New]\n",
            2,
        ),
        (
            "A --> B\n",
            Some(Box(1)),
            true,
            "A --> B\nB --> C[New]\n",
            2,
        ),
        (
            "A --> B\n",
            Some(Box(0)),
            false,
            "A --> B\nA --> C[New]\n",
            2,
        ),
        // From an arrow, from its open text, and from the diagram.
        ("A --> B\n", Some(Arrow(0)), false, "A --> B\nC[New]\n", 2),
        (
            "A -->|x| B\n",
            Some(Arrow(0)),
            true,
            "A -->|x| B\nC[New]\n",
            2,
        ),
        ("A --> B\n", None, false, "A --> B\nC[New]\n", 2),
        // Names of their own, and a comment behind.
        (
            "open --> go\n%% x\n",
            Some(Box(1)),
            false,
            "open --> go\ngo --> n1[New]\n%% x\n",
            2,
        ),
        // In a subgraph it is in that one, and a `linkStyle` counts on.
        (
            "subgraph s\nA --> B\nend\nA --> C\nlinkStyle 1 stroke:red\n",
            Some(Box(1)),
            false,
            "subgraph s\nA --> B\nB --> D[New]\nend\nA --> C\nlinkStyle 2 stroke:red\n",
            2,
        ),
        // A box without an arrow is the last one.
        ("A\n", Some(Box(0)), false, "A\nA --> B[New]\n", 1),
    ];
    for (before, part, is_open, after, number) in rows {
        let [before, after] = [before, after].map(|code| format!("flowchart LR\n{code}"));
        let mut rt = open(&before);
        match part {
            Some(part) => click_part(&mut rt, 1, part),
            None => go_onto(&mut rt, 1),
        }
        if is_open {
            press(&mut rt, Key::Enter);
        }
        announced(&mut rt);
        add(&mut rt);
        assert_eq!(text(&rt), document(&after), "{before:?} {part:?}");
        assert_eq!(part_of(&rt, 1), Some(Box(number)), "{before:?} {part:?}");
        assert_eq!(announced(&mut rt), ["New box"]);
        assert!(!page(&rt).is_text_open());
        assert_focused(&rt, "before the drawing");
        let doc = rt.state.doc.as_ref().expect("a document");
        assert_eq!(doc.steps(Way::Undo), [StepKind::NewBox]);
        wait(&mut rt);
        assert_eq!(part_of(&rt, 1), Some(Box(number)));
        assert!(has_text(&rt, "New"));
        letters(&mut rt, "Go");
        assert_eq!(text(&rt), document(&after.replace("New", "Go")));
        assert_eq!(steps(&rt, Way::Undo), 2, "the text is a step of its own");
    }
}

#[test]
fn the_document_around_it_stays() {
    for (before, after) in [
        (
            "> a\r\n>\r\n>```mermaid\r\n>flowchart LR\r\n>  A --> B\r\n>```\r\n",
            "> a\r\n>\r\n>```mermaid\r\n>flowchart LR\r\n>  A --> B\r\n>  B --> C[New]\r\n>```\r\n",
        ),
        (
            "- a\r\n\r\n  ```mermaid\r\n  graph TD\r\n\tA --> B\r\n  ```\r\n",
            "- a\r\n\r\n  ```mermaid\r\n  graph TD\r\n\tA --> B\r\n    B --> C[New]\r\n  ```\r\n",
        ),
        (
            "a\n\n~~~mermaid\ngraph TD; A --> B\n~~~",
            "a\n\n~~~mermaid\ngraph TD; A --> B\nB --> C[New]\n~~~",
        ),
    ] {
        let mut rt = drawn(before);
        click_part(&mut rt, 1, Box(1));
        add(&mut rt);
        assert_eq!(text(&rt), after);
        go(&mut rt, Way::Undo);
        assert_eq!(text(&rt), before);
    }
}

#[test]
fn new_is_typed_over() {
    let begin = || {
        let mut rt = open("flowchart LR\nA --> B\n");
        click_part(&mut rt, 1, Box(1));
        add(&mut rt);
        rt
    };
    let named = |name: &str| document(&format!("flowchart LR\nA --> B\nB --> C[{name}]\n"));
    // Each letter before the drawing is there.
    let mut rt = begin();
    assert!(rt.state.diagrams.is_asking());
    letters(&mut rt, "Go on");
    assert_eq!(text(&rt), named("Go on"));
    wait(&mut rt);
    assert_eq!(page(&rt).shown_text(), "Go on");
    letters(&mut rt, "!");
    assert_eq!(text(&rt), named("Go on!"));
    // With an input method.
    let mut rt = begin();
    rt.ime(Ime::Preedit("に".into(), Some((3, 3)), Vec::new()));
    settle(&mut rt);
    assert_eq!(text(&rt), named("New"), "what is composed waits");
    wait(&mut rt);
    assert_eq!(page(&rt).shown_text(), "に");
    rt.ime(Ime::Commit("日本".into()));
    settle(&mut rt);
    assert_eq!(text(&rt), named("日本"));
    // Composed text is written first, and the next box is another one.
    rt.ime(Ime::Preedit("に".into(), Some((3, 3)), Vec::new()));
    settle(&mut rt);
    add(&mut rt);
    assert_eq!(text(&rt), named("日本"), "the input method has the keys");
}

#[test]
fn undo_of_a_new_box() {
    let before = "flowchart LR\nA --> B\n";
    let mut rt = open(before);
    click_part(&mut rt, 1, Box(1));
    add(&mut rt);
    wait(&mut rt);
    letters(&mut rt, "Go");
    wait(&mut rt);
    go(&mut rt, Way::Undo);
    assert_eq!(code(&rt), "flowchart LR\nA --> B\nB --> C[New]");
    assert_eq!(part_of(&rt, 1), Some(Box(2)));
    go(&mut rt, Way::Undo);
    assert_eq!(text(&rt), document(before));
    assert_eq!(part_of(&rt, 1), Some(Box(1)), "the one that it came from");
    assert!(!page(&rt).is_text_open());
    wait(&mut rt);
    go(&mut rt, Way::Redo);
    assert_eq!(part_of(&rt, 1), Some(Box(2)));
    wait(&mut rt);
    // It is not the box that was just added any more, and nothing of it is marked.
    letters(&mut rt, "x");
    assert_eq!(code(&rt), "flowchart LR\nA --> B\nB --> C[Newx]");
}

/// What is marked in the field with the keyboard, if one sees it.
pub(super) fn marked(rt: &Runtime<State>) -> Option<String> {
    let elements = rt.elements();
    let own = elements.iter().find(|e| e.focused).expect("a field");
    let edit = &page(rt).active.edit;
    let (from, to) = edit.range();
    let is_seen = own.text_color.is_none_or(|color| color.a > 0.0);
    (is_seen && from < to).then(|| edit.text[from..to].to_owned())
}

#[test]
fn only_what_is_marked_is_replaced() {
    let before = "flowchart LR\nA --> B\n";
    let new = |name: &str| format!("flowchart LR\nA --> B\nB --> C[{name}]");
    let added = || {
        let mut rt = open(before);
        click_part(&mut rt, 1, Box(1));
        add(&mut rt);
        wait(&mut rt);
        assert_eq!(marked(&rt).as_deref(), Some("New"));
        assert!(!page(&rt).is_text_open());
        rt
    };
    let mut rt = added();
    letters(&mut rt, "Go");
    assert_eq!(code(&rt), new("Go"));
    let mut rt = added();
    rt.use_clipboard(&rune::clipboard::memory());
    rt.key(primary('c'));
    settle(&mut rt);
    assert_eq!(
        marked(&rt).as_deref(),
        Some("New"),
        "a copy changes nothing"
    );
    rt.key(primary('v'));
    settle(&mut rt);
    assert_eq!(code(&rt), new("New"), "a paste replaces it too");
    // A theme and a save are no change of the box.
    let mut rt = added();
    rt.set_system_dark(true);
    settle(&mut rt);
    wait(&mut rt);
    assert_eq!(marked(&rt).as_deref(), Some("New"));

    // Once it was left or opened, it is a text like any other.
    let leave: [&[Key]; 4] = [
        &[Key::Tab, Key::Tab, Key::Tab, Key::Enter],
        &[Key::Left, Key::Right],
        &[Key::Enter],
        &[Key::Enter, Key::Escape],
    ];
    for keys in leave {
        let mut rt = added();
        for key in keys {
            press(&mut rt, key.clone());
        }
        let (x, y) = centre(part_rect(&rt, 1, Box(2)));
        if part_of(&rt, 1) != Some(Box(2)) {
            click_at(&mut rt, x, y);
        }
        assert_eq!(part_of(&rt, 1), Some(Box(2)), "{keys:?}");
        assert_eq!(marked(&rt), None, "{keys:?}");
        letters(&mut rt, "er");
        assert_eq!(code(&rt), new("Newer"), "{keys:?}");
    }
}

#[test]
fn a_text_composed_into_a_new_box_replaces_its_own() {
    let mut rt = open("flowchart LR\nA --> B\n");
    click_part(&mut rt, 1, Box(1));
    add(&mut rt);
    wait(&mut rt);
    let compose = |rt: &mut Runtime<State>, draft: &str| {
        rt.ime(Ime::Preedit(draft.into(), None, Vec::new()));
        settle(rt);
    };
    compose(&mut rt, "に");
    compose(&mut rt, "");
    assert_eq!(marked(&rt).as_deref(), Some("New"), "cancelled");
    compose(&mut rt, "に");
    rt.ime(Ime::Commit("日".into()));
    settle(&mut rt);
    assert_eq!(code(&rt), "flowchart LR\nA --> B\nB --> C[日]");
}

#[test]
fn a_held_key_makes_one_box() {
    let mut rt = open("flowchart LR\nA --> B\n");
    click_part(&mut rt, 1, Box(1));
    add(&mut rt);
    for _ in 0..10 {
        rt.repeat_key(add_key());
        settle(&mut rt);
    }
    assert_eq!(steps(&rt, Way::Undo), 1);
    wait(&mut rt);
    rt.repeat_key(add_key());
    settle(&mut rt);
    assert_eq!(steps(&rt, Way::Undo), 1);
    // A new press goes on from the new one, and Backspace takes it back.
    add(&mut rt);
    wait(&mut rt);
    assert_eq!(
        code(&rt),
        "flowchart LR\nA --> B\nB --> C[New]\nC --> D[New]"
    );
    press(&mut rt, Key::Backspace);
    assert_eq!(code(&rt), "flowchart LR\nA --> B\nB --> C[New]");
}

#[test]
fn a_new_box_is_where_the_picture_has_it() {
    for (header, x, y) in [
        ("LR", 1.0, 0.5),
        ("TD", 0.5, 1.0),
        ("RL", 0.0, 0.5),
        ("BT", 0.5, 0.0),
    ] {
        let mut rt = open(&format!("flowchart {header}\nA --> B\n"));
        click_part(&mut rt, 1, Box(1));
        let [left, top, width, height] = part_rect(&rt, 1, Box(1));
        let is_at = |rt: &Runtime<State>, at: (f32, f32)| {
            let field = centre(own_rect(rt));
            (field.0 - at.0).abs() < 2.0 && (field.1 - at.1).abs() < 2.0
        };
        add(&mut rt);
        assert!(rt.state.diagrams.is_asking());
        let handle = (left + x * width, top + y * height);
        assert!(
            is_at(&rt, handle),
            "{header} {:?} {handle:?}",
            own_rect(&rt)
        );
        letters(&mut rt, "Go");
        assert!(is_at(&rt, handle), "{header}, typed");
        wait(&mut rt);
        let place = part_rect(&rt, 1, Box(2));
        assert!(is_at(&rt, centre(place)), "{header}, drawn");
    }
}

#[test]
fn at_the_limit() {
    // Comments fill it up to a few bytes.
    let chart = "flowchart LR\nA --> B\n";
    let left = LIMITS.bytes - chart.len() - 5;
    let comment = format!("%% {}\n", "x".repeat(496));
    let last = format!("%%{}\n", "x".repeat(left % comment.len() - 3));
    let full = [chart, &comment.repeat(left / comment.len()), &last].concat();
    for (before, part, note) in [
        (
            full.as_str(),
            Box(0),
            "This would make the diagram too large.",
        ),
        (
            "flowchart LR\nA --> B\na.b --> c\nlinkStyle 0 stroke:red\n",
            Box(0),
            COUNTED,
        ),
    ] {
        let mut rt = open(before);
        click_part(&mut rt, 1, part);
        announced(&mut rt);
        add(&mut rt);
        assert_eq!(text(&rt), document(before));
        assert_eq!(steps(&rt, Way::Undo), 0);
        assert_eq!(part_of(&rt, 1), Some(part));
        assert_eq!(announced(&mut rt), [note]);
        assert!(has_text(&rt, note));
        rt.repeat_key(add_key());
        settle(&mut rt);
        assert!(has_text(&rt, note), "while the key is held");
    }
}

#[test]
fn a_text_stays_open_if_no_box_is_made() {
    let mut rt = open("flowchart LR\nA --> B[Two]\na.b --> c\nlinkStyle 0 stroke:red\n");
    click_part(&mut rt, 1, Box(1));
    press(&mut rt, Key::Enter);
    letters(&mut rt, "s ");
    let before = text(&rt).to_owned();
    add(&mut rt);
    assert_eq!(text(&rt), before);
    assert!(page(&rt).is_text_open());
    assert_eq!(page(&rt).shown_text(), "Twos ");
    letters(&mut rt, "x");
    assert!(text(&rt).contains("B[Twos x]"));
}

#[test]
fn where_it_does_nothing() {
    for before in [
        // It is not drawn, it is no flowchart, and its boxes are not known.
        "flowchart LR\n???\n",
        "sequenceDiagram\nA->>B: x\n",
        "flowchart LR\nA[\"one\ntwo\"]\n",
    ] {
        let mut rt = open(before);
        go_onto(&mut rt, 1);
        add(&mut rt);
        assert_eq!(text(&rt), document(before));
        assert_eq!(steps(&rt, Way::Undo), 0);
        assert_eq!(place(&rt), Where::On(1));
    }
    // Shift or Alt with it is another key.
    for (shift, alt) in [(true, false), (false, true)] {
        let mut rt = open("flowchart LR\nA --> B\n");
        click_part(&mut rt, 1, Box(1));
        let mods = Mods {
            shift,
            alt,
            ..add_key().mods
        };
        press_with(&mut rt, Key::Enter, mods);
        assert_eq!(steps(&rt, Way::Undo), 0);
    }
}

#[test]
fn where_the_chart_runs() {
    use super::find::{Side, runs};
    let many: Vec<_> = (0..14)
        .map(|at| {
            format!(
                "n{at}[A box with a text] --> n{}[A box with a text]",
                at + 1
            )
        })
        .collect();
    let wide = format!("flowchart LR\n{}\n", many.join("\n"));
    let fan = |header: &str, count: usize| {
        let arrows = (0..count).map(|at| format!("A --> n{at}[A box with a text]\n"));
        format!("flowchart {header}\n{}", arrows.collect::<String>())
    };
    for (code, side) in [
        ("flowchart TD\nA --> B --> C\n", Side::Down),
        ("flowchart LR\nA --> B --> C\n", Side::Right),
        ("flowchart BT\nA --> B --> C\n", Side::Up),
        ("flowchart RL\nA --> B --> C\n", Side::Left),
        // The engine turns it.
        (wide.as_str(), Side::Down),
        ("flowchart LR\nA --> B --> C\nC --> A\n", Side::Right),
        ("flowchart LR\nA\nB\n", Side::Right),
        ("flowchart BT\nA --> A\n", Side::Up),
        // The boxes behind one are farther apart than the rows.
        (fan("TD", 2).as_str(), Side::Down),
        (fan("TD", 5).as_str(), Side::Down),
        (fan("BT", 4).as_str(), Side::Up),
        (fan("LR", 6).as_str(), Side::Right),
        (fan("RL", 6).as_str(), Side::Left),
    ] {
        let rt = open(code);
        let code = code.trim_end();
        let picture = rt.state.diagrams.picture(code).expect("a picture");
        let places = picture.places.as_ref().expect("places");
        for own in places.boxes.iter().flatten() {
            assert_eq!(runs(places, own), side, "{code}");
        }
    }
}

#[test]
fn what_is_typed_before_the_drawing_is_scrolled_to() {
    let names: Vec<_> = (0..14).map(|n| format!("N{n}[A long name]")).collect();
    let chart = format!("flowchart TD\n{}\n", names.join(" --> "));
    for (count, closes) in [(1, false), (1, true), (2, false)] {
        let mut rt = open(&chart);
        go_onto(&mut rt, 1);
        press(&mut rt, Key::Enter);
        for _ in 1..names.len() {
            press(&mut rt, Key::Tab);
        }
        assert_eq!(part_of(&rt, 1), Some(Box(13)));
        for _ in 0..count {
            add(&mut rt);
            letters(&mut rt, "Go");
        }
        if closes {
            press(&mut rt, Key::Enter);
        }
        assert!(rt.state.diagrams.is_asking());
        wait(&mut rt);
        let [_, top, _, height] = part_rect(&rt, 1, Box(13 + count));
        let [_, own_top, _, own_height] = rect_of(&rt, "doc");
        assert!(
            top >= own_top - 1.0 && top + height <= own_top + own_height + 1.0,
            "{count} new, closed {closes}: at {top}"
        );
    }
}

#[test]
fn a_second_box_before_the_drawing_is_where_the_first_one_is() {
    let mut rt = open("flowchart LR\nA --> B\n");
    click_part(&mut rt, 1, Box(1));
    add(&mut rt);
    let first = centre(own_rect(&rt));
    add(&mut rt);
    assert!(rt.state.diagrams.is_asking());
    assert_eq!(part_of(&rt, 1), Some(Box(3)));
    let second = centre(own_rect(&rt));
    assert!(
        (first.0 - second.0).abs() < 2.0 && (first.1 - second.1).abs() < 2.0,
        "{first:?} {second:?}"
    );
}

/// All of what the keys can do: they make the chart of the spec's picture out of nothing, change its texts, and delete it.
#[test]
fn the_keys_alone() {
    for platform in [KeyPlatform::Windows, KeyPlatform::Mac] {
        let empty = "a\n\n```mermaid\n```\n\nb\n";
        let mut rt = drawn(empty);
        rt.set_key_platform(platform);
        let add = |rt: &mut Runtime<State>| {
            rt.key(on_any_platform(&add_key()));
            settle(rt);
        };
        // At the end of the line: Down goes there first on a Mac.
        put_caret(&mut rt, 1);
        press(&mut rt, Key::Down);
        add(&mut rt);
        wait(&mut rt);
        letters(&mut rt, "Start");
        add(&mut rt);
        wait(&mut rt);
        letters(&mut rt, "Ready?");
        for name in ["Go", "Wait"] {
            add(&mut rt);
            wait(&mut rt);
            letters(&mut rt, name);
            press(&mut rt, Key::Escape);
            wait(&mut rt);
            press(&mut rt, Key::Up);
            assert_eq!(part_of(&rt, 1), Some(Box(1)), "{platform:?} {name}");
        }
        let made =
            "flowchart TD\n    A[Start]\n    A --> B[Ready?]\n    B --> C[Go]\n    B --> D[Wait]";
        assert_eq!(code(&rt), made);
        // From the second box over the other two and the first arrow.
        for _ in 0..4 {
            press(&mut rt, Key::Tab);
        }
        letters(&mut rt, "Yes");
        press(&mut rt, Key::Tab);
        letters(&mut rt, "No");
        let with_texts = made.replace("> C", ">|Yes| C").replace("> D", ">|No| D");
        assert_eq!(code(&rt), with_texts);
        // Tab goes to the whole diagram, and Enter to its first box again.
        press(&mut rt, Key::Tab);
        for _ in 0..4 {
            press(&mut rt, Key::Enter);
            wait(&mut rt);
            if part_of(&rt, 1) != Some(Box(0)) {
                break;
            }
            press(&mut rt, Key::Delete);
            wait(&mut rt);
            if part_of(&rt, 1).is_some() {
                press(&mut rt, Key::Escape);
            }
        }
        assert!(read(&code(&rt), &LIMITS).is_ok_and(|chart| chart.boxes().is_empty()));
        while steps(&rt, Way::Undo) > 0 {
            go(&mut rt, Way::Undo);
        }
        assert_eq!(text(&rt), empty);
    }
}
