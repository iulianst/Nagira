//! Headless tests of the diagrams on the page of Edit mode.

use rune::{Key, KeyEvent, Mods};

use super::*;
use crate::commands::Command;
use crate::tests::helpers::{centre, drag};

const AROUND: &str = "a\n\n```mermaid\ngraph LR\nA[One]-->B[Two]\n```\n\nb\n";

/// The page of Edit mode, in which nothing has arrived yet.
fn edited(markdown: &str, size: (f32, f32)) -> Page {
    let mut s = State {
        mode: Mode::Edit,
        ..State::default()
    };
    s.localizer = Arc::new(Localizer::for_locale(Some("en-US")));
    s.show_loaded(loaded(markdown));
    window(s, size)
}

fn press(page: &mut Page, key: Key) {
    page.rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    settle(&mut page.rt);
}

fn text_of(page: &Page) -> &str {
    page.rt.state.doc.as_ref().expect("a document").text()
}

/// Where the text of a box is in its figure, and the size of the figure.
fn in_figure(page: &Page) -> [f32; 6] {
    let [x, y, width, height] = page.figures()[0];
    let one = text_rect(&page.rt, "One");
    [one[0] - x, one[1] - y, one[2], one[3], width, height]
}

/// What of a diagram may not be seen.
fn assert_no_code(page: &Page, what: &str) {
    for e in page.rt.elements() {
        let text = e.text.as_deref().unwrap_or_default();
        for code in ["```", "-->", "graph LR", "mermaid"] {
            assert!(!text.contains(code), "{code:?} shows {what}: {text:?}");
        }
    }
}

#[test]
fn a_diagram_is_a_picture_in_edit_mode() {
    let quoted = "> a\n>\n> ```mermaid\n> graph LR\n> A[One]-->B[Two]\n> ```\n";
    let item = "- a\n\n  ```mermaid\n  graph LR\n  A[One]-->B[Two]\n  ```\n";
    for (markdown, depth) in [(AROUND, 0.0), (quoted, 1.0), (item, 1.0)] {
        for steps in [0, 20] {
            let mut read = drawn(markdown);
            read.zoom_to(steps);
            let mut page = edited(markdown, WINDOW);
            page.wait();
            page.zoom_to(steps);
            assert_no_code(&page, "once it is drawn");
            let mut expected = in_figure(&read);
            expected[0] += depth * INDENT + DRAWING_PAD;
            expected[4] += depth * INDENT;
            expected[1] += DRAWING_PAD;
            expected[5] += 2.0 * DRAWING_PAD;
            let found = in_figure(&page);
            for (found, expected) in found.into_iter().zip(expected) {
                assert!(
                    is_near(found, expected),
                    "{found} {expected} in {markdown:?}"
                );
            }
        }
    }
}

#[test]
fn a_diagram_wider_than_the_page_leaves_its_room_free() {
    let steps = STEPS.replace("\n```\n", " --> E[Fifth step] --> F[Sixth step]\n```\n");
    let mut page = edited(&format!("a\n\n{steps}"), WINDOW);
    page.wait();
    let figure = page.figures()[0];
    let code = &page.rt.state.diagrams.codes()[0];
    let look = look_of(&theme(false), figure[2]);
    let Shown::Picture(picture) = page.rt.state.diagrams.get(code, look) else {
        panic!("it is drawn");
    };
    let scale = drawn_scale(picture.size[0], 1.0, figure[2] - 2.0 * DRAWING_PAD);
    assert!(scale < 1.0 && scale > LEAST_SHARE, "{scale}");
    let height = picture.size[1] * scale + 2.0 * DRAWING_PAD;
    assert!(is_near(figure[3], height), "{figure:?} {height}");
}

#[test]
fn a_very_wide_diagram_scrolls_with_a_key_of_its_own() {
    let messages = (0..20).map(|i| format!("Person{i}->>Person{}: Hello\n", i + 1));
    let code: String = messages.collect();
    let block = format!("```mermaid\nsequenceDiagram\n{code}```\n\n");
    let mut page = edited(&block.repeat(2), (900.0, 9_000.0));
    page.wait();
    let keys: Vec<_> = page
        .rt
        .elements()
        .into_iter()
        .filter_map(|e| e.key)
        .filter(|key| key.starts_with("diagram-scroll-"))
        .collect();
    assert_eq!(keys.len(), 2);
    assert_ne!(keys[0], keys[1]);
}

#[test]
fn the_caret_does_not_scroll_a_wide_diagram_back() {
    let messages = (0..20).map(|i| format!("Person{i}->>Person{}: Hello\n", i + 1));
    let code: String = messages.collect();
    let block = format!("```mermaid\nsequenceDiagram\n{code}```");
    let mut page = edited(&format!("a\n\n{block}\n\nb\n"), WINDOW);
    page.wait();
    let [x, y, width, _] = page.figures()[0];
    let point = (x + width / 2.0, y + 100.0);
    let start = text_rect(&page.rt, "Person5");
    page.rt.wheel_xy(point.0, point.1, -160.0, 0.0);
    settle(&mut page.rt);
    let scrolled = text_rect(&page.rt, "Person5");
    assert!(is_near(scrolled[0], start[0] - 160.0), "{scrolled:?}");
    // With the caret it is laid out at its size on the screen, with a little more room at its sides.
    let assert_stays = |page: &Page, what: &str| {
        let now = text_rect(&page.rt, "Person5");
        let (now, was) = (centre(now), centre(scrolled));
        assert!(is_near(now.0, was.0) && is_near(now.1, was.1), "{what}");
    };
    // Onto it, past it, and back.
    for key in [Key::Down, Key::Down, Key::Up, Key::Up] {
        press(&mut page, key.clone());
        assert_stays(&page, &format!("{key:?}"));
    }
    drag(&mut page.rt, point, point);
    assert_stays(&page, "a click");
}

#[test]
fn no_code_shows_before_the_picture() {
    // It waits, and then it is there.
    let mut page = edited(AROUND, WINDOW);
    assert!(page.rt.state.diagrams.is_asking());
    assert_no_code(&page, "while it is drawn");
    assert!(is_near(page.figures()[0][3], WAITING_HEIGHT));
    page.wait();
    assert_no_code(&page, "once it is drawn");
    // One that is let go to save memory keeps its room.
    let before = page.figures()[0];
    page.rt.update(|s, _| s.diagrams.let_go());
    page.rt.frame(1.0 / 120.0);
    assert_eq!(page.figures()[0], before);
    assert_no_code(&page, "while it is drawn again");
    page.wait();
    // It fails.
    page.rt.update(|s, _| s.diagrams.fail());
    settle(&mut page.rt);
    assert_no_code(&page, "when it has failed");
    assert!(has_text(&page.rt, "This diagram cannot be drawn."));
    // No thread has started, as in the frame before the first drawing is asked for.
    let mut s = State {
        mode: Mode::Edit,
        ..State::default()
    };
    s.show_loaded(loaded(AROUND));
    let mut rt = Runtime::new(s, view, WINDOW, env());
    settle(&mut rt);
    assert!(!has_text(&rt, CODE));
}

#[test]
fn a_diagram_that_cannot_be_drawn_says_why() {
    for (code, reason) in [
        ("kanban\n  Todo", "type of diagram: kanban."),
        ("graph LR\n%%\n((", "of this diagram cannot be read."),
        ("graph LR", "Empty flowchart"),
        ("%% a note", "Empty diagram"),
        (&"x".repeat(2_000), "This diagram is too large to draw."),
    ] {
        let mut page = edited(&format!("a\n\n```mermaid\n{code}\n```\n"), WINDOW);
        page.wait();
        let elements = page.rt.elements();
        let texts: Vec<_> = elements.iter().filter_map(|e| e.text.as_deref()).collect();
        assert!(
            texts.iter().any(|text| text.ends_with(reason)),
            "{reason:?} in {texts:?}"
        );
        assert!(!has_text(&page.rt, code), "{code:.40}");
    }
}

#[test]
fn two_diagrams_with_the_same_code() {
    let markdown = format!("{AROUND}\n{AROUND}");
    let mut page = edited(&markdown, WINDOW);
    page.wait();
    assert_eq!(page.figures().len(), 2);
    assert_eq!(page.rt.state.diagrams.codes().len(), 1);
}

#[test]
fn codes_of_the_page_are_kept() {
    // Its first line has the caret, and each letter makes another diagram of the one in its language.
    let mut page = edited("```mermaid\ngraph LR\nA\n```\n\nb\n", WINDOW);
    page.wait();
    for number in 0..1_000_u32 {
        page.rt.update(move |s: &mut State, _| {
            s.on_page(|page, doc| {
                let start = doc.text().find("\nA").expect("the box") + 2;
                let end = doc.text().find("\n```\n").expect("the fence");
                let made = nagira_core::Replacement {
                    range: nagira_core::ByteRange::new(start as u32, end as u32),
                    text: number.to_string(),
                };
                let (made, caret) = doc.replace_at(made, start as u32).expect("a place");
                page.update(doc.text(), &made, caret);
            });
        });
        page.rt.frame(1.0 / 120.0);
        let count = page.rt.state.diagrams.codes().len();
        assert!(count <= 17, "{count} after {number}");
    }
    page.wait();
    let codes = page.rt.state.diagrams.codes();
    assert!(codes.contains(&"graph LR\nA999".to_owned()), "{codes:?}");
    assert!(has_text(&page.rt, "A999"));
}

#[test]
fn opening_the_page_lets_the_others_go() {
    let mut page = edited(AROUND, WINDOW);
    page.wait();
    page.rt
        .update(|s, _| s.show_loaded(loaded("```mermaid\ngraph LR\nC\n```\n")));
    settle(&mut page.rt);
    assert_eq!(page.rt.state.diagrams.codes(), ["graph LR\nC"]);
}

#[test]
fn mermaid_typed_into_the_language() {
    let source = "```\ngraph LR\nA[One]-->B[Two]\n```\n\nb\n";
    let mut page = edited(source, WINDOW);
    page.rt.update(|s, tx| Command::Language.run(s, tx));
    settle(&mut page.rt);
    for letter in "mermaid".chars() {
        press(&mut page, Key::Text(letter.to_string()));
        assert!(has_text(&page.rt, CODE), "after {letter:?}");
    }
    assert!(text_of(&page).starts_with("```mermaid\ngraph"));
    press(&mut page, Key::Text("x".to_owned()));
    assert!(has_text(&page.rt, CODE));
    press(&mut page, Key::Down);
    assert!(has_text(&page.rt, CODE), "`mermaidx` stays code");
    page.rt.update(|s, tx| Command::Language.run(s, tx));
    settle(&mut page.rt);
    press(&mut page, Key::End);
    press(&mut page, Key::Backspace);
    assert!(text_of(&page).starts_with("```mermaid\ngraph"));
    assert!(has_text(&page.rt, CODE));
    press(&mut page, Key::Down);
    page.wait();
    assert!(!has_text(&page.rt, CODE) && has_text(&page.rt, "One"));
}

#[test]
fn moving_onto_it_moves_nothing() {
    let mut page = edited(AROUND, WINDOW);
    page.wait();
    let before = [text_rect(&page.rt, "One"), text_rect(&page.rt, "b")];
    press(&mut page, Key::Down);
    assert_eq!(
        [text_rect(&page.rt, "One"), text_rect(&page.rt, "b")],
        before
    );
    // The keys of the frame go to an element that says what it is.
    let tree = page.rt.accessibility_tree();
    let mut nodes = tree.nodes.iter().map(|(_, node)| node);
    let node = nodes.find(|node| node.label() == Some("Flowchart, 2 boxes, 1 arrow"));
    let node = node.expect("the diagram");
    assert_eq!(node.description(), Some("Enter edits it."));
    press(&mut page, Key::Down);
    assert_eq!(
        [text_rect(&page.rt, "One"), text_rect(&page.rt, "b")],
        before
    );
}

#[test]
fn no_code_shows_at_any_caret() {
    for name in ["flowcharts.md", "diagrams.md"] {
        let path = fixture().with_file_name(name);
        let markdown = fs::read_to_string(path).expect("the document");
        let count = nagira_markdown::split(&markdown).pieces.len();
        let mut page = edited(&markdown, WINDOW);
        page.wait();
        let is_code = |line: &&str| line.contains("-->") || line.contains("```");
        assert!(markdown.lines().any(|line| is_code(&line)));
        let mut last = u32::MAX;
        for _ in 0..count * 20 {
            for e in page.rt.elements() {
                let text = e.text.as_deref().unwrap_or_default();
                assert!(!text.lines().any(|line| is_code(&line)), "{name}: {text:?}");
            }
            let caret = page.rt.state.page.as_ref().expect("a page").caret();
            if caret == last {
                break;
            }
            last = caret;
            press(&mut page, Key::Down);
        }
        assert!(last as usize + 200 > markdown.len(), "{name}: at {last}");
        assert_eq!(text_of(&page), markdown);
    }
}

/// Clicks the only button that leads to Source Edit.
fn click_source(page: &mut Page) {
    let elements = page.rt.elements();
    let is_button = |key: &str| key.starts_with("source-");
    let mut buttons = elements
        .iter()
        .filter(|e| e.key.as_deref().is_some_and(is_button));
    let rect = buttons.next().expect("a button").rect;
    assert!(buttons.next().is_none());
    // Beside its text is the diagram, and not the button.
    let label = text_rect(&page.rt, "Show in Source Edit");
    assert!(is_near(rect[2], label[2]), "{rect:?} {label:?}");
    let (x, y) = centre(rect);
    page.rt.pointer_move(x, y);
    settle(&mut page.rt);
    assert_eq!(page.rt.cursor(), rune::Cursor::Pointer);
    page.rt.pointer_down(x, y);
    page.rt.pointer_up(x, y);
    settle(&mut page.rt);
}

/// The text with `|` at the caret of Source Edit.
fn source_caret(page: &Page) -> String {
    assert_eq!(page.rt.state.mode, Mode::Source);
    let doc = page.rt.state.doc.as_ref().expect("a document");
    let mut text = doc.text().to_owned();
    let (start, end) = doc.edit.range();
    assert_eq!(start, end);
    text.insert(end, '|');
    text
}

#[test]
fn the_reason_has_a_button() {
    for (markdown, expected) in [
        (
            "a\n\n```mermaid\ngraph LR\n%%\n((\n```\n",
            "a\n\n```mermaid\ngraph LR\n%%\n|((\n```\n",
        ),
        (
            "> a\r\n>\r\n> ```mermaid\r\n> graph LR\r\n> %%\r\n>  ((\r\n> ```\r\n",
            "> a\r\n>\r\n> ```mermaid\r\n> graph LR\r\n> %%\r\n> | ((\r\n> ```\r\n",
        ),
        (
            "- a\n\n  ```mermaid\n  kanban\n    Todo\n  ```\n",
            "- a\n\n  ```mermaid\n  |kanban\n    Todo\n  ```\n",
        ),
    ] {
        let mut page = edited(markdown, WINDOW);
        page.wait();
        click_source(&mut page);
        assert_eq!(source_caret(&page), expected);
        // The keyboard is there too.
        press(&mut page, Key::Text("x".to_owned()));
        assert_eq!(text_of(&page), expected.replace('|', "x"));
    }
    // The line is the one that Read mode names.
    let page = edited("a\n\n```mermaid\ngraph LR\n%%\n((\n```\n", WINDOW);
    let mut page = page;
    page.wait();
    assert!(has_text(&page.rt, "Line 3 of this diagram cannot be read."));
}

#[test]
fn a_diagram_that_is_drawn_has_no_button() {
    let mut page = edited(AROUND, WINDOW);
    page.wait();
    let mut elements = page.rt.elements().into_iter();
    assert!(!elements.any(|e| e.key.is_some_and(|key| key.starts_with("source-"))));
}

#[test]
fn the_menu_goes_to_the_line_of_the_reason() {
    for (code, expected) in [
        ("graph LR\n%%\n((", "graph LR\n%%\n|(("),
        ("graph LR\nA", "|graph LR\nA"),
        ("kanban\n  Todo", "|kanban\n  Todo"),
    ] {
        let mut page = edited(&format!("a\n\n```mermaid\n{code}\n```\n"), WINDOW);
        page.wait();
        // Whether it has text is asked before the menu opens.
        page.rt.use_clipboard(&rune::clipboard::memory());
        press(&mut page, Key::Down);
        press(&mut page, Key::ContextMenu);
        assert!(page.rt.popup_menu().is_some(), "{code:?}");
        page.rt
            .resolve_popup(Some("show-in-source"))
            .expect("an item");
        settle(&mut page.rt);
        assert_eq!(
            source_caret(&page),
            format!("a\n\n```mermaid\n{expected}\n```\n")
        );
    }
}

/// Clicks at a point of the text in Source Edit.
fn click_text(page: &mut Page, (x, y): (f32, f32)) {
    page.rt.pointer_down(x, y);
    page.rt.pointer_up(x, y);
    settle(&mut page.rt);
}

#[test]
fn the_rest_of_a_double_click_leaves_the_caret() {
    let markdown = format!(
        "```mermaid\ngraph LR\n%%\n((\n```\n{}",
        "\nword\n".repeat(20)
    );
    let expected = markdown.replace("((", "|((");
    let below = (400.0, 400.0);
    for by_menu in [false, true] {
        let mut page = edited(&markdown, WINDOW);
        page.wait();
        // The caret blinks for longer than a double click takes.
        page.rt.double_click_interval = 5.0;
        if by_menu {
            page.rt.use_clipboard(&rune::clipboard::memory());
            press(&mut page, Key::ContextMenu);
            page.rt
                .resolve_popup(Some("show-in-source"))
                .expect("an item");
            settle(&mut page.rt);
        } else {
            click_source(&mut page);
        }
        click_text(&mut page, below);
        assert_eq!(source_caret(&page), expected, "by the menu: {by_menu}");
        // A click after that is one of its own.
        page.rt.advance_wall_time(Duration::from_secs(6));
        page.rt.frame(6.0);
        click_text(&mut page, below);
        assert_ne!(source_caret(&page), expected, "by the menu: {by_menu}");
    }
}

#[test]
fn a_double_click_on_the_button_selects_nothing() {
    let mut page = edited("a\n\n```mermaid\ngraph LR\n((\n```\n", WINDOW);
    page.wait();
    // Later than the time of a double click after the start.
    page.rt.double_click_interval = 5.0;
    page.rt.frame(6.0);
    let (x, y) = centre(text_rect(&page.rt, "Show in Source Edit"));
    click_source(&mut page);
    page.rt.pointer_down(x, y);
    page.rt.pointer_up(x, y);
    settle(&mut page.rt);
    assert_eq!(source_caret(&page), "a\n\n```mermaid\ngraph LR\n|((\n```\n");
}
