//! What shows of the diagram with the caret while its code changes.

use nagira_core::{ByteRange, Replacement};
use nagira_markdown::edit::BlockType;
use rune::{Key, Runtime};

use super::super::commands::tests::run;
use super::super::keys::tests::press;
use super::super::on_block::tests::{go, place};
use super::super::tests::{change, click_at, field_rect, page, rect_of};
use super::tests::{click_part, drawn, drawn_in, part_of, wait};
use super::*;
use crate::commands::Command;
use crate::document::undo::Way;
use crate::tests::helpers::{centre, has_text, settle, text_rect};
use crate::undo::travel;
use crate::{is_settled, poll};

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
    rect_of(&rt, &format!("begin-{id}"));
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

/// Types a letter, and gives how high the row of the diagram is then, before its drawing is there.
fn typed(rt: &mut Runtime<State>, letter: &str) -> f32 {
    press(rt, Key::Text(letter.to_owned()));
    assert!(rt.state.diagrams.is_asking());
    height(rt)
}

fn height(rt: &Runtime<State>) -> f32 {
    let row = rt.state.page_row_key(page(rt).ids[1]);
    rect_of(rt, &row)[3]
}

#[test]
fn leaving_before_the_drawing_is_there_does_not_flash() {
    for way in [Key::Down, Key::Up] {
        let mut rt = drawn(CHART);
        click_part(&mut rt, 1, ChartPart::Box(1));
        let before = typed(&mut rt, "S");
        press(&mut rt, Key::Escape);
        press(&mut rt, Key::Escape);
        press(&mut rt, way.clone());
        assert!(!matches!(place(&rt), Where::On(_) | Where::Part(_)));
        assert!(rt.state.diagrams.is_asking());
        assert!((height(&rt) - before).abs() < 1.0);
        assert!(has_text(&rt, "Two") && !has_text(&rt, "flowchart LR"));
        // Its parts are not those of the code of now, so a click finds none.
        let was = place(&rt);
        let (x, y) = centre(text_rect(&rt, "One"));
        click_at(&mut rt, x, y);
        assert_eq!(place(&rt), was);
        wait(&mut rt);
        assert!(has_text(&rt, "TwoS") && !has_text(&rt, "Two"));
    }
}

#[test]
fn theme_and_width_change_while_a_text_is_open() {
    let mut rt = drawn(CHART);
    click_part(&mut rt, 1, ChartPart::Box(1));
    typed(&mut rt, "S");
    rt.set_system_dark(true);
    settle(&mut rt);
    wait(&mut rt);
    press(&mut rt, Key::Text("i".to_owned()));
    // A narrow page has another layout.
    rt.set_viewport((360.0, 700.0), 2.0);
    settle(&mut rt);
    wait(&mut rt);
    press(&mut rt, Key::Text("x".to_owned()));
    wait(&mut rt);
    assert_eq!(part_of(&rt, 1), Some(ChartPart::Box(1)));
    assert!(page(&rt).is_text_open());
    assert_eq!(page(&rt).shown_text(), "TwoSix");
    assert!(super::super::tests::text(&rt).contains("B[TwoSix]"));
}

#[test]
fn a_text_grows_over_a_very_large_drawing_until_a_pause() {
    let lines = vec!["line"; 50].join("<br>");
    let boxes: Vec<_> = (0..11)
        .map(|number| format!("N{number}[{lines}]"))
        .collect();
    let chart = format!("flowchart LR\nA[One]\n{}", boxes.join("\n"));
    let mut rt = drawn_in(
        &format!("a\n\n```mermaid\n{chart}\n```\n"),
        (1600.0, 3000.0),
    );
    rt.poll = Some(poll);
    click_part(&mut rt, 1, ChartPart::Box(0));
    typed(&mut rt, "S");
    let old = rt.state.diagrams.seen(rt.state.diagram_owner(), "another");
    let old = old.expect("the last one").picture;
    let shows_old = |rt: &Runtime<State>| {
        let seen = rt.state.diagrams.seen(rt.state.diagram_owner(), "another");
        std::sync::Arc::ptr_eq(&seen.expect("a drawing").picture, &old)
    };
    let start = std::time::Instant::now();
    let clock = |rt: &mut Runtime<State>| {
        let (sender, now) = std::sync::mpsc::channel();
        rt.update(move |_, tx| sender.send(tx.clock()).expect("a receiver"));
        now.recv().expect("a time")
    };
    let typed_at = clock(&mut rt);
    while rt.state.diagrams.pause_left(0.0).is_none() {
        assert!(start.elapsed().as_secs() < 20, "the drawing does not come");
        std::thread::sleep(std::time::Duration::from_millis(1));
        rt.frame(0.0);
    }
    // It is there, and waits.
    assert!(shows_old(&rt) && !is_settled(&rt.state));
    while shows_old(&rt) {
        assert!(clock(&mut rt) - typed_at < 1.0, "it never shows");
        rt.frame(1.0 / 60.0);
    }
    let waited = clock(&mut rt) - typed_at;
    assert!((0.28..0.36).contains(&waited), "{waited}");
    assert!(is_settled(&rt.state));
}
