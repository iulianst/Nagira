//! What the page says about a diagram that is not edited, or not whole.

use nagira_i18n::{Localizer, Message};
use nagira_markdown::flowchart::ChartPart::{Arrow, Box};
use rune::{Key, Runtime};

use super::super::keys::tests::{press, press_with, shift};
use super::super::on_block::tests::{go, place};
use super::super::tests::{click_at, field_rect, page, text};
use super::tests::{click_part, drawn, part_of, wait};
use super::*;
use crate::document::undo::Way;
use crate::mode::Mode;
use crate::tests::helpers::{centre, has_text, settle};

const SOURCE_ONLY: &str = "This diagram can only be changed in Source Edit.";
const UNKNOWN: &str = "1 line is not shown.";
const REFUSED: &str = "This can only be deleted in Source Edit.";
const COUNTED: &str =
    "Arrows cannot be added or deleted while a line of this diagram is not understood.";

fn document(code: &str) -> String {
    format!("a\n\n```mermaid\n{code}\n```\n\nb\n")
}

/// The place of the element with a key.
fn rect_with(rt: &Runtime<State>, key: &str) -> Option<[f32; 4]> {
    let elements = rt.elements();
    let own = elements.iter().find(|e| e.key.as_deref() == Some(key));
    own.map(|own| own.rect)
}

fn announced(rt: &mut Runtime<State>) -> Vec<String> {
    let said = rt.take_announcements();
    said.into_iter().map(|(text, _)| text).collect()
}

#[test]
fn notes() {
    let long = "%% too long to read ".repeat(60);
    for (code, note, unknown) in [
        ("flowchart LR\nA --> B", None, None),
        (
            "flowchart LR\nA[\"one\ntwo\"] --> B",
            Some(SOURCE_ONLY),
            None,
        ),
        ("pie\n\"Dogs\" : 3\n\"Cats\" : 2", Some(SOURCE_ONLY), None),
        ("sequenceDiagram\nA->>B: Hi", Some(SOURCE_ONLY), None),
        ("flowchart LR\nA --> B\na.b --> c", None, Some(UNKNOWN)),
        (
            "flowchart LR\nA --> B\na.b --> c\nC --> D\nd.e --> f\ng.h --> i",
            None,
            Some("3 lines are not shown."),
        ),
        // These show their reason in the place of the drawing.
        ("kanban\nTodo", None, None),
        (&*format!("flowchart LR\nA --> B\n{long}"), None, None),
    ] {
        let mut rt = drawn(&document(code));
        let has_unknown = |rt: &Runtime<State>| {
            let texts = [UNKNOWN, "3 lines are not shown."];
            texts.into_iter().find(|text| has_text(rt, text))
        };
        assert_eq!(has_unknown(&rt), unknown, "without the caret: {code}");
        assert!(!has_text(&rt, SOURCE_ONLY), "without the caret: {code}");
        let height = rect_with(&rt, "drawn").expect("the diagram")[3];
        press(&mut rt, Key::Down);
        settle(&mut rt);
        assert_eq!(place(&rt), Where::On(1), "{code}");
        assert_eq!(has_text(&rt, SOURCE_ONLY), note.is_some(), "{code}");
        assert_eq!(has_unknown(&rt), unknown, "{code}");
        let after = rect_with(&rt, "drawn").expect("the diagram")[3];
        assert_eq!(after.to_bits(), height.to_bits(), "nothing moves: {code}");
        if note.is_some() {
            let [_, y, _, height] = rect_with(&rt, "page-float").expect("the panel");
            let [_, top, _, room] = rect_with(&rt, "drawn").expect("the diagram");
            assert!(y >= top + room && height > 0.0, "it is below: {code}");
        }
        press(&mut rt, Key::Down);
        settle(&mut rt);
        assert!(!has_text(&rt, SOURCE_ONLY), "after it: {code}");
        assert_eq!(text(&rt), document(code));
    }
}

#[test]
fn the_count_in_each_language() {
    for (tag, one, three) in [
        ("en-US", "1 line is not shown.", "3 lines are not shown."),
        ("en-GB", "1 line is not shown.", "3 lines are not shown."),
        (
            "es-ES",
            "1 línea no se muestra.",
            "3 líneas no se muestran.",
        ),
        (
            "fr-FR",
            "1 ligne n’est pas affichée.",
            "3 lignes ne sont pas affichées.",
        ),
    ] {
        let localizer = Localizer::for_locale(Some(tag));
        let text =
            |count| localizer.text_with_counts(Message::LinesNotShown, &[], &[("count", count)]);
        assert_eq!((&*text(1), &*text(3)), (one, three), "{tag}");
    }
}

#[test]
fn a_press_on_the_note() {
    let source = document("flowchart LR\nA --> B\n  a.b --> c\nd.e --> f");
    let expected = source.find("  a.b").expect("a line");
    for by_menu in [false, true] {
        for has_caret in [false, true] {
            let mut rt = drawn(&source);
            rt.use_clipboard(&rune::clipboard::memory());
            if has_caret || by_menu {
                press(&mut rt, Key::Down);
            }
            if by_menu {
                press(&mut rt, Key::ContextMenu);
                rt.resolve_popup(Some("show-in-source")).expect("an item");
            } else {
                let key = format!("unknown-{}", page(&rt).ids[1]);
                let (x, y) = centre(rect_with(&rt, &key).expect("the note"));
                rt.pointer_move(x, y);
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
            }
            settle(&mut rt);
            assert_eq!(rt.state.mode, Mode::Source);
            let doc = rt.state.doc.as_ref().expect("a document");
            assert_eq!(doc.edit.range(), (expected, expected));
        }
    }
}

#[test]
fn a_refused_edit_says_why() {
    for (code, part, note) in [
        (
            "flowchart LR\nA --> B\na.b --> c\nB --> C\nlinkStyle 0 stroke:red",
            Arrow(1),
            COUNTED,
        ),
        ("flowchart LR\nA e1@--> B\nA --> e1", Box(0), REFUSED),
    ] {
        let source = document(code);
        let mut rt = drawn(&source);
        click_part(&mut rt, 1, part);
        assert!(!has_text(&rt, note));
        announced(&mut rt);
        for _ in 0..2 {
            press(&mut rt, Key::Delete);
            assert!(has_text(&rt, note), "{code}");
            assert_eq!(announced(&mut rt), [note]);
            assert_eq!(text(&rt), source);
        }
        // It goes with the next key, and with a click.
        press_with(&mut rt, Key::Enter, shift());
        assert!(!has_text(&rt, note), "{code}");
        assert_eq!(part_of(&rt, 1), Some(part));
        press(&mut rt, Key::Delete);
        assert!(has_text(&rt, note), "{code}");
        click_part(&mut rt, 1, part);
        assert!(!has_text(&rt, note), "{code}");
        press(&mut rt, Key::Delete);
        press(&mut rt, Key::Escape);
        assert!(!has_text(&rt, note), "{code}");
    }
}

#[test]
fn an_edit_that_cannot_be_drawn_says_why() {
    let source = document("flowchart LR\nA --> B --> C");
    let mut rt = drawn(&source);
    click_part(&mut rt, 1, Box(1));
    press(&mut rt, Key::Delete);
    wait(&mut rt);
    rt.update(|s, _| s.diagrams.fail());
    settle(&mut rt);
    let reason = rt.state.localizer.text(Message::DiagramFailed);
    announced(&mut rt);
    press(&mut rt, Key::Delete);
    assert_eq!(announced(&mut rt), [reason]);
    go(&mut rt, Way::Undo);
    assert_eq!(text(&rt), source);
}

#[test]
fn a_note_leaves_the_mouse_to_what_it_covers() {
    let mut rt = drawn(&document("pie\n\"Dogs\" : 3\n\"Cats\" : 2"));
    press(&mut rt, Key::Down);
    settle(&mut rt);
    let [x, y, width, height] = rect_with(&rt, "page-float").expect("the panel");
    let [_, top, _, room] = field_rect(&rt, 2);
    let at = y + height / 2.0;
    assert!(top <= at && at <= top + room, "it covers the text below");
    click_at(&mut rt, x + width / 2.0, at);
    assert_eq!(place(&rt), Where::Piece(2));
    assert!(!has_text(&rt, SOURCE_ONLY));
}

#[test]
fn a_note_goes_out_of_view_with_its_diagram() {
    let source = document("pie\n\"Dogs\" : 3\n\"Cats\" : 2") + &"\nc\n".repeat(200);
    let mut rt = drawn(&source);
    press(&mut rt, Key::Down);
    settle(&mut rt);
    let is_seen = |rt: &Runtime<State>| {
        let [x, _, width, _] = rect_with(rt, "page-float").expect("the panel");
        x + width > 0.0
    };
    // Partly in view, just out of it, so far that its row is not built, and back.
    for (to, expected) in [
        (0.0, true),
        (150.0, true),
        (500.0, false),
        (4000.0, false),
        (0.0, true),
    ] {
        rt.update(move |_, tx| tx.scroll_to_y("doc", to));
        settle(&mut rt);
        assert_eq!(is_seen(&rt), expected, "at {to}");
    }
}

#[test]
fn a_failure_hides_the_number_of_lines_of_the_code_before() {
    let mut rt = drawn(&document("flowchart LR\nA --> B --> C\na.b --> c"));
    click_part(&mut rt, 1, Box(1));
    press(&mut rt, Key::Delete);
    wait(&mut rt);
    assert!(has_text(&rt, UNKNOWN));
    rt.update(|s, _| s.diagrams.fail());
    settle(&mut rt);
    let reason = rt.state.localizer.text(Message::DiagramFailed);
    assert!(has_text(&rt, &reason) && !has_text(&rt, UNKNOWN));
}
