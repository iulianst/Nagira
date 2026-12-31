//! What shows of the diagram with the caret while its code changes.

use nagira_core::{ByteRange, Replacement};
use nagira_markdown::edit::BlockType;
use rune::{Key, Runtime};

use super::super::commands::tests::run;
use super::super::keys::tests::press;
use super::super::on_block::tests::{go, place};
use super::super::tests::{change, click_at, field_rect, page, rect_of};
use super::tests::{click_part, drawn, part_of, wait};
use super::*;
use crate::commands::Command;
use crate::document::undo::Way;
use crate::tests::helpers::{centre, has_text, settle, text_rect};
use crate::undo::travel;

const CHART: &str = "a\n\n```mermaid\nflowchart LR\nA[One] --> B[Two]\n```\n\nb\n";

/// The page of [`CHART`] with the caret on the chart, after `old` of it became `new`. Nothing has arrived yet.
fn changed(old: &str, new: &str) -> Runtime<State> {
    let mut rt = drawn(CHART);
    press(&mut rt, Key::Down);
    assert_eq!(place(&rt), Where::On(1));
    let at = CHART.find(old).expect("a part of it");
    change(&mut rt, at..at + old.len(), new);
    assert_eq!(place(&rt), Where::On(1));
    rt
}

#[test]
fn the_last_picture_stays_until_the_next() {
    let mut rt = drawn(CHART);
    press(&mut rt, Key::Down);
    let below = field_rect(&rt, 2);
    let at = CHART.find("Two").expect("a text");
    change(&mut rt, at..at + 3, "Six");
    assert!(has_text(&rt, "Two") && !has_text(&rt, "Six"));
    assert_eq!(field_rect(&rt, 2), below, "nothing moves");
    // A press on what is old does nothing.
    let (x, y) = centre(text_rect(&rt, "One"));
    click_at(&mut rt, x, y);
    assert_eq!(place(&rt), Where::On(1));
    wait(&mut rt);
    assert!(has_text(&rt, "Six") && !has_text(&rt, "Two"));
    click_at(&mut rt, x, y);
    assert_eq!(part_of(&rt, 1), Some(ChartPart::Box(0)));
}

#[test]
fn a_failure_leaves_the_last_picture() {
    let mut rt = changed("flowchart LR\nA[One] --> B[Two]", "kanban\nTodo");
    wait(&mut rt);
    let reason = "Nagira cannot draw this type of diagram: kanban.";
    let button = "Show in Source Edit";
    assert!(has_text(&rt, "Two") && has_text(&rt, reason));
    assert!(!has_text(&rt, button), "the reason is in the panel");
    // Once the caret has gone, the reason takes the place of the picture.
    press(&mut rt, Key::Down);
    assert_eq!(place(&rt), Where::Piece(2));
    assert!(!has_text(&rt, "Two") && has_text(&rt, reason) && has_text(&rt, button));
    press(&mut rt, Key::Up);
    assert!(!has_text(&rt, "Two") && has_text(&rt, reason));
}

#[test]
fn code_that_is_too_large_is_a_failure_too() {
    let long = format!("Two{}", "x".repeat(LIMITS.line));
    let rt = changed("Two", &long);
    let code = code_of(super::super::tests::text(&rt), &page(&rt).split.pieces, 1);
    let owner = rt.state.diagram_owner();
    let seen = rt.state.diagrams.seen(owner, &code).expect("the last one");
    assert!(seen.is_old && seen.failure.is_some());
}

#[test]
fn a_chart_without_boxes_shows_no_box() {
    let mut rt = changed("\nA[One] --> B[Two]", "");
    assert!(!has_text(&rt, "Two"));
    wait(&mut rt);
    let id = page(&rt).ids[1];
    rect_of(&rt, &format!("source-{id}"));
}

#[test]
fn another_diagram_never_shows_it() {
    let two = CHART.replace("\nb\n", "\n```mermaid\nflowchart LR\nC[Three]\n```\n");
    let mut rt = drawn(&two);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    assert_eq!(place(&rt), Where::On(2));
    let at = two.find("Three").expect("a text");
    change(&mut rt, at..at + 5, "Six");
    let count = |rt: &Runtime<State>, text: &str| {
        let elements = rt.elements();
        let own = elements.iter().filter(|e| e.text.as_deref() == Some(text));
        own.count()
    };
    assert_eq!((count(&rt, "Three"), count(&rt, "One")), (1, 1));
    settle(&mut rt);
    wait(&mut rt);
    assert_eq!((count(&rt, "Six"), count(&rt, "One")), (1, 1));
}

#[test]
fn a_closed_document_lets_go_of_it() {
    let mut rt = drawn(CHART);
    click_part(&mut rt, 1, ChartPart::Box(0));
    let owner = rt.state.diagram_owner();
    assert!(rt.state.diagrams.seen(owner, "graph LR\nX").is_some());
    rt.update(|s, _| s.diagrams.clear());
    assert!(rt.state.diagrams.seen(owner, "graph LR\nX").is_none());
}

/// Two diagrams, of which only the first can be drawn.
const WITH_A_BAD_ONE: &str =
    "```mermaid\nflowchart LR\nA[One] --> B[Two]\n```\n\n```mermaid\nkanban\nTodo\n```\n";

#[test]
fn a_deleted_diagram_does_not_come_back_in_the_next() {
    let mut rt = drawn(WITH_A_BAD_ONE);
    assert_eq!(place(&rt), Where::On(0));
    // The second one takes the blank line, and the caret comes to the next diagram.
    press(&mut rt, Key::Delete);
    press(&mut rt, Key::Delete);
    wait(&mut rt);
    assert_eq!(place(&rt), Where::On(0));
    assert_eq!(
        super::super::tests::text(&rt),
        "```mermaid\nkanban\nTodo\n```\n"
    );
    assert!(!has_text(&rt, "One") && has_text(&rt, "Show in Source Edit"));
}

#[test]
fn a_diagram_that_several_redos_delete_does_not_come_back_in_the_next() {
    let mut rt = drawn(WITH_A_BAD_ONE);
    press(&mut rt, Key::Delete);
    press(&mut rt, Key::Delete);
    // Both diagrams start alike, so the texts before and after look as if the code of the first one changed.
    rt.update(|s, tx| travel(s, tx, Way::Undo, 2));
    settle(&mut rt);
    wait(&mut rt);
    assert_eq!(place(&rt), Where::On(0));
    assert!(has_text(&rt, "One"));
    rt.update(|s, tx| travel(s, tx, Way::Redo, 2));
    settle(&mut rt);
    wait(&mut rt);
    assert_eq!(place(&rt), Where::On(0));
    assert!(!has_text(&rt, "One") && has_text(&rt, "Show in Source Edit"));
}

#[test]
fn an_undo_in_another_diagram_does_not_show_the_last_one_there() {
    let mut rt = drawn(WITH_A_BAD_ONE);
    press(&mut rt, Key::Down);
    run(&mut rt, Command::Block(BlockType::Quote));
    click_part(&mut rt, 0, ChartPart::Box(0));
    go(&mut rt, Way::Undo);
    wait(&mut rt);
    assert_eq!(place(&rt), Where::On(1));
    let elements = rt.elements();
    let count = elements.iter().filter(|e| e.text.as_deref() == Some("One"));
    assert_eq!(count.count(), 1);
    assert!(has_text(&rt, "Show in Source Edit"));
}

#[test]
fn an_edit_above_leaves_the_last_picture() {
    let mut rt = changed("flowchart LR\nA[One] --> B[Two]", "kanban\nTodo");
    wait(&mut rt);
    rt.update(|s: &mut State, _| {
        s.on_page(|page, doc| {
            let made = Replacement {
                range: ByteRange::new(0, 1),
                text: "other".to_owned(),
            };
            let made = doc.replace(made).expect("it fits");
            let caret = made.moved(page.caret());
            page.update(doc.text(), &made, caret);
        });
    });
    settle(&mut rt);
    assert_eq!(place(&rt), Where::On(1));
    assert!(has_text(&rt, "Two"));
}
