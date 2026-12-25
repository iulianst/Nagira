//! Headless tests of the line that says why a diagram stays code.

use rune::ElementInfo;

use super::*;

/// A document that copies as [`COPIED`]. Its diagram cannot be drawn.
const BETWEEN: &str = "Before.\n\n```mermaid\nkanban\n  Todo\n```\n\nAfter.\n";
const COPIED: &str = "Before.\nkanban\n  Todo\nAfter.";
const CODE: &str = "kanban\n  Todo";
const REASON: &str = "Nagira cannot draw this type of diagram: kanban.";

/// The same diagram in an item.
const IN_AN_ITEM: &str = "- One.\n\n  ```mermaid\n  kanban\n    Todo\n  ```\n\nAfter.\n";

/// What all four reasons have in common.
const COMMON: &str = "diagram";

fn english(mut s: State) -> State {
    s.localizer = Arc::new(Localizer::for_locale(Some("en-US")));
    s
}

/// The page of `markdown` in American English, before anything has arrived.
fn asked(markdown: &str) -> Page {
    window(english(state_of(markdown)), WINDOW)
}

/// The same with all that has arrived.
fn answered(markdown: &str) -> Page {
    let mut page = asked(markdown);
    page.wait();
    page
}

/// The text element that gives a reason.
fn reason_of(page: &Page) -> Option<ElementInfo> {
    let mut elements = page.rt.elements().into_iter();
    elements.find(|e| {
        let text = e.text.as_deref();
        text.is_some_and(|text| text.contains(COMMON))
    })
}

/// Checks that the reason is as wide as the place it has, and stands between the code and the next text.
fn stays_in_its_place(page: &Page, code: &str) {
    let reason = reason_of(page).expect("a reason");
    let [left, top, width, height] = reason.rect;
    let [wide, high] = reason.text_size.expect("a text");
    assert!(wide <= width + 0.5 && high <= height + 0.5, "{reason:?}");
    let [code_left, code_top, code_width, code_height] = text_rect(&page.rt, code);
    assert!(left < code_left && left + width > code_left + code_width);
    assert!(top > code_top + code_height);
    assert!(text_rect(&page.rt, "After.")[1] >= top + height);
}

#[test]
fn each_failure_has_its_reason() {
    let localizer = Localizer::for_locale(Some("en-US"));
    for (failure, expected) in [
        (Failure::Type("kanban".to_owned()), REASON),
        (Failure::TooLarge, "This diagram is too large to draw."),
        (Failure::Line(2), "Line 2 of this diagram cannot be read."),
        (Failure::Other, "This diagram cannot be drawn."),
    ] {
        assert!(expected.contains(COMMON));
        assert_eq!(reason(&failure, &localizer), expected);
    }
}

#[test]
fn a_diagram_that_fails_stays_code_and_says_why() {
    let mut page = answered(BETWEEN);
    assert!(has_text(&page.rt, CODE) && has_text(&page.rt, REASON));
    assert_eq!(page.figures().len(), 0);
    stays_in_its_place(&page, CODE);
    assert_eq!(page.copy_all(), COPIED);
}

#[test]
fn a_diagram_that_is_worked_out_gives_no_reason() {
    let page = asked(BETWEEN);
    assert!(has_text(&page.rt, CODE));
    assert!(reason_of(&page).is_none());
}

#[test]
fn a_reason_is_indented_like_the_code() {
    let lefts = |markdown: &str| {
        let page = answered(markdown);
        [CODE, REASON].map(|content| left(&page.rt, content))
    };
    let alone = lefts(BETWEEN);
    let indented = lefts(IN_AN_ITEM);
    for (alone, indented) in alone.into_iter().zip(indented) {
        assert!(is_near(indented, alone + INDENT), "{alone} {indented}");
    }
}

#[test]
fn a_reason_above_the_view_does_not_move_the_text() {
    let code = "kanban\n  Todo\n".repeat(8);
    let mut page = asked(&format!("```mermaid\n{code}```\n\n{}", long_document(80)));
    page.rt.wheel(500.0, 400.0, -400.0);
    settle(&mut page.rt);
    let seen = "Paragraph 8 with some words.";
    let before = text_rect(&page.rt, seen);
    page.wait();
    let reason = reason_of(&page).expect("a reason");
    assert!(reason.rect[1] + reason.rect[3] < 0.0, "the reason is above");
    assert!(is_near(text_rect(&page.rt, seen)[1], before[1]));
}

#[test]
fn a_selection_stays_when_a_diagram_fails() {
    for markdown in [BETWEEN, &format!("```mermaid\n{CODE}\n```\n"), IN_AN_ITEM] {
        let mut page = asked(markdown);
        let before = page.select_all();
        page.wait();
        assert!(has_text(&page.rt, REASON));
        assert_eq!(page.rt.selected_text(), Some(before));
    }
}

#[test]
fn a_selection_stays_when_a_drawing_gives_way_to_its_code() {
    let list = "- One.\n\n  ```mermaid\n  graph LR\n  A-->B\n  ```\n\nAfter.\n";
    for markdown in [super::BETWEEN, FENCE, list] {
        let mut page = answered(markdown);
        assert_ne!(page.figures().len(), 0);
        let before = page.select_all();
        page.rt.update(|s, _| s.diagrams.fail());
        settle(&mut page.rt);
        assert!(has_text(&page.rt, "This diagram cannot be drawn."));
        assert_eq!(page.figures().len(), 0);
        assert_eq!(page.rt.selected_text(), Some(before));
    }
}

#[test]
fn a_drag_over_a_reason_copies_only_the_code() {
    for (last, expected) in [(REASON, "Before.\nkanban\n  Todo"), ("After.", COPIED)] {
        let mut page = answered(BETWEEN);
        let first = text_rect(&page.rt, "Before.");
        let last = text_rect(&page.rt, last);
        let start = (first[0] + 1.0, centre(first).1);
        let end = (last[0] + last[2] + 5.0, centre(last).1);
        drag(&mut page.rt, start, end);
        assert_eq!(page.rt.selected_text().as_deref(), Some(expected));
    }
}

#[test]
fn a_long_type_stays_in_its_place() {
    let code = "W".repeat(900);
    let markdown = format!("- ```mermaid\n  {code}\n  ```\n\nAfter.\n");
    let mut page = window(english(state_of(&markdown)), (360.0, 9_000.0));
    page.wait();
    for steps in [0, 20] {
        page.zoom_to(steps);
        stays_in_its_place(&page, &code);
    }
    let text = reason_of(&page).and_then(|e| e.text).expect("a reason");
    assert_eq!(text.matches('W').count(), 40);
}

#[test]
fn a_type_cannot_break_the_line_or_turn_it_around() {
    for (code, shown) in [
        ("kan\u{202e}ban\u{2067}", "kan\u{fffd}ban\u{fffd}"),
        ("kan\u{7}ban", "kan\u{fffd}ban"),
        ("kan\u{2028}ban", "kan"),
        ("\u{200b}graph", "\u{fffd}graph"),
        ("كانبان", "كانبان"),
    ] {
        let page = answered(&format!("```mermaid\n{code}\n```\n\nAfter.\n"));
        let expected = format!("Nagira cannot draw this type of diagram: {shown}.");
        let reason = reason_of(&page).and_then(|e| e.text);
        assert_eq!(reason.as_deref(), Some(expected.as_str()));
        stays_in_its_place(&page, code);
    }
}

#[test]
fn a_screen_reader_hears_the_reason() {
    let page = answered(BETWEEN);
    let tree = page.rt.accessibility_tree();
    let heard = |content: &str| {
        let nodes = tree.nodes.iter().map(|(_, node)| node);
        let texts = nodes.filter(|n| [n.label(), n.value()].contains(&Some(content)));
        texts.count()
    };
    assert_ne!(heard(REASON), 0);
    assert_ne!(heard(CODE), 0);
}

#[test]
fn a_reason_is_in_the_language_of_the_app() {
    let mut page = answered(BETWEEN);
    page.rt.update(|s, _| {
        s.localizer = Arc::new(Localizer::for_locale(Some("es-ES")));
    });
    settle(&mut page.rt);
    let spanish = "Nagira no puede dibujar este tipo de diagrama: kanban.";
    assert!(has_text(&page.rt, spanish));
}
