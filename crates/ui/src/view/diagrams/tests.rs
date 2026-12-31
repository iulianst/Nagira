//! Headless tests of the diagrams on the page of Read mode.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use nagira_i18n::Localizer;
use nagira_markdown::parse;
use rune::a11y::Role as Heard;
use rune::{Runtime, Waker};

use super::*;
use crate::changes::poll;
use crate::files::{Loaded, close_file};
use crate::mode::Mode;
use crate::picker::picked;
use crate::style::theme;
use crate::tests::helpers::{
    centre, config_folder, drag, env, fixture, has_text, long_document, opened, primary, settle,
    state_of, text_rect,
};
use crate::{State, is_settled, show_mode, view};

mod reasons;

const FENCE: &str = "```mermaid\ngraph LR\nA[One]-->B[Two]\n```\n";
const CODE: &str = "graph LR\nA[One]-->B[Two]";

/// Four steps, side by side on a wide page and one below the other on a narrow one.
const STEPS: &str = "```mermaid\nflowchart LR\n\
                     A[First step] --> B[Second step] --> C[Third step] --> D[Fourth step]\n```\n";
const STEP_NAMES: [&str; 4] = ["First step", "Second step", "Third step", "Fourth step"];

/// A document that copies as [`COPIED`].
const BETWEEN: &str = "Before.\n\n```mermaid\ngraph LR\nA-->B\n```\n\nAfter.\n";
const COPIED: &str = "Before.\ngraph LR\nA-->B\nAfter.";

/// Wide enough for the layout of a wide page, beside the file panel.
const WINDOW: (f32, f32) = (900.0, 700.0);

/// The width of the text in a window as wide as [`WINDOW`].
const TEXT: f32 = 598.0;

/// How long a test waits for a drawing.
const LONG: Duration = Duration::from_secs(20);

/// A window, and what tells that a diagram has ended.
struct Page {
    rt: Runtime<State>,
    wakes: mpsc::Receiver<()>,
}

/// A window with `s`, in which nothing has arrived yet.
fn window(mut s: State, size: (f32, f32)) -> Page {
    let (woken, wakes) = mpsc::channel();
    let wake: Waker = Arc::new(move || {
        // A test that does not look any more has dropped the other end.
        let _ = woken.send(());
    });
    s.diagrams.start(wake);
    let mut rt = Runtime::new(s, view, size, env());
    settle(&mut rt);
    Page { rt, wakes }
}

fn shown(markdown: &str) -> Page {
    window(state_of(markdown), WINDOW)
}

/// The page of `markdown` with all its diagrams in view drawn.
fn drawn(markdown: &str) -> Page {
    let mut shown = shown(markdown);
    shown.wait();
    shown
}

impl Page {
    /// Takes the next drawing, without a frame.
    fn take_next(&mut self) {
        self.wakes.recv_timeout(LONG).expect("a diagram ends");
        self.rt.update(|s, tx| {
            poll(s, 0.0, tx);
        });
    }

    /// Lets all that the page asks for arrive.
    fn wait(&mut self) {
        while self.rt.state.diagrams.is_asking() {
            self.take_next();
            settle(&mut self.rt);
        }
    }

    fn zoom_to(&mut self, steps: i32) {
        self.rt.update(|s, _| s.font_steps = steps);
        settle(&mut self.rt);
    }

    fn show(&mut self, mode: Mode) {
        self.rt.update(|s, tx| show_mode(s, tx, mode));
        settle(&mut self.rt);
    }

    fn figures(&self) -> Vec<[f32; 4]> {
        let elements = self.rt.elements().into_iter();
        let figures = elements.filter(|e| e.role == "figure");
        figures.map(|e| e.rect).collect()
    }

    fn lets_go(&mut self) {
        self.rt.update(|s, _| s.diagrams.let_go());
        settle(&mut self.rt);
    }

    /// Selects all, and gives what is selected then.
    fn select_all(&mut self) -> String {
        self.rt.key(primary('a'));
        self.rt.frame(0.1);
        self.rt.selected_text().expect("a selection")
    }

    /// The text that Select All and Copy put on an empty clipboard.
    fn copy_all(&mut self) -> String {
        self.copy_all_with_html().0
    }

    /// The text and the HTML that Select All and Copy put on an empty clipboard. Rune gives no
    /// HTML for a selection that goes over rows that are not built.
    fn copy_all_with_html(&mut self) -> (String, String) {
        let board = rune::clipboard::memory();
        self.rt.use_clipboard(&board);
        self.rt.key(primary('a'));
        self.rt.frame(0.1);
        self.rt.key(primary('c'));
        self.rt.frame(0.1);
        let text = board.content().expect("a copy").text().to_owned();
        let html = board.read_format("text/html").unwrap_or_default();
        (text, String::from_utf8(html).expect("UTF-8"))
    }

    /// Checks that no diagram, worker or thread of a document is left.
    fn has_let_all_go(&self) {
        assert!(!self.rt.state.diagrams.has_entries());
        self.rt.state.diagrams.wait_until_idle();
    }
}

/// Whether [`CODE`] can be seen. A drawing has it as a text that is not seen.
fn shows_code(rt: &Runtime<State>) -> bool {
    let mut elements = rt.elements().into_iter();
    elements.any(|e| e.text.as_deref() == Some(CODE) && e.text_color.is_some_and(|c| c.a > 0.0))
}

/// The left end of the text that shows `content`.
fn left(rt: &Runtime<State>, content: &str) -> f32 {
    text_rect(rt, content)[0]
}

fn is_near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.5
}

/// `content` as a document that is no file.
fn loaded(content: &str) -> Loaded {
    Loaded {
        items: nagira_render::items(&parse(content)),
        has_bom: false,
        text: content.to_owned(),
    }
}

/// A file with `content` in a folder unique to `name`.
fn file(name: &str, content: &str) -> PathBuf {
    let folder = config_folder(&format!("diagrams-{name}"));
    fs::create_dir_all(&folder).expect("a folder");
    let path = folder.join("doc.md");
    fs::write(&path, content).expect("a document");
    path
}

#[test]
fn a_drawn_diagram_has_no_line() {
    let lines = |page: &Page| crate::view::code_head::tests::tags(&page.rt);
    let mut page = shown(BETWEEN);
    assert_eq!(lines(&page), [Some("mermaid".to_owned())]);
    page.wait();
    assert_eq!(page.figures().len(), 1);
    assert_eq!(lines(&page), []);
    let buttons =
        |e: &rune::ElementInfo| e.key.as_deref().is_some_and(|key| key.starts_with("copy-"));
    assert!(!page.rt.elements().iter().any(buttons));
}

#[test]
fn a_drawing_fits_the_page_or_keeps_most_of_its_size() {
    for (width, scale, room, expected) in [
        (100.0, 1.0, 752.0, 1.0),
        (100.0, 2.0, 752.0, 2.0),
        (1504.0, 1.0, 752.0, 0.6),
        (3000.0, 1.0, 752.0, 0.6),
        (1000.0, 1.0, 752.0, 0.752),
        (752.0, 1.5, 752.0, 1.0),
    ] {
        let found = drawn_scale(width, scale, room);
        assert!((found - expected).abs() < 0.001, "{width}: {found}");
    }
}

#[test]
fn a_diagram_shows_its_code_until_it_is_drawn() {
    let mut page = shown(FENCE);
    assert!(shows_code(&page.rt) && !has_text(&page.rt, "One"));
    page.wait();
    assert!(has_text(&page.rt, "One") && has_text(&page.rt, "Two"));
    assert!(!shows_code(&page.rt));
}

#[test]
fn a_diagram_grows_with_the_zoom() {
    let mut page = drawn(FENCE);
    let apart = |page: &Page| left(&page.rt, "Two") - left(&page.rt, "One");
    let before = apart(&page);
    page.zoom_to(10);
    let share = apart(&page) / before;
    assert!((share - 1.5).abs() < 0.015, "{share}");
    assert!(!page.rt.state.diagrams.is_asking());
}

#[test]
fn a_wide_diagram_scrolls_in_its_place() {
    let messages = (0..20).map(|i| format!("Person{i}->>Person{}: Hello\n", i + 1));
    let code: String = messages.collect();
    let markdown = format!(
        "```mermaid\nsequenceDiagram\n{code}```\n\n{}",
        long_document(60)
    );
    let mut page = drawn(&markdown);
    let find = |page: &Page| {
        let elements = page.rt.elements().into_iter();
        let mut scrolls = elements.filter(|e| e.key.as_deref() == Some("diagram-scroll"));
        scrolls.next().expect("a place that scrolls").rect
    };
    let place = find(&page);
    assert!(is_near(place[2], TEXT), "{place:?}");
    let (x, y) = (place[0] + 200.0, place[1] + 100.0);
    let before = text_rect(&page.rt, "Person0");
    page.rt.pointer_move(x, y);
    page.rt.wheel_xy(x, y, -60.0, 0.0);
    settle(&mut page.rt);
    let sideways = text_rect(&page.rt, "Person0");
    assert!(is_near(sideways[0], before[0] - 60.0), "{sideways:?}");
    assert!(is_near(sideways[1], before[1]), "{sideways:?}");

    // Another gesture.
    page.rt.frame(1.0);
    page.rt.wheel(x, y, -60.0);
    settle(&mut page.rt);
    let down = text_rect(&page.rt, "Person0");
    assert!(is_near(down[0], sideways[0]), "{down:?}");
    assert!(is_near(down[1], sideways[1] - 60.0), "{down:?}");
    assert!(is_near(find(&page)[1], place[1] - 60.0));
    assert!(!page.rt.frame(1.0 / 120.0), "the page is still");
}

#[test]
fn a_narrow_page_has_a_layout_of_its_own() {
    for (width, axis) in [(900.0, 0), (380.0, 1)] {
        let mut s = state_of(STEPS);
        s.panel_open = false;
        let mut page = window(s, (width, 700.0));
        page.wait();
        let places = STEP_NAMES.map(|step| text_rect(&page.rt, step));
        for pair in places.windows(2) {
            let end = pair[0][axis] + pair[0][axis + 2];
            assert!(pair[1][axis] >= end, "{width}: {places:?}");
        }
    }
}

#[test]
fn diagrams_in_a_list_and_a_quote_are_indented() {
    let indented = |mark: &str, next: &str, letter: &str| {
        let lines = ["```mermaid", "graph LR", letter, "```"];
        let lines = lines.map(|line| format!("{next}{line}\n")).concat();
        format!("{mark}{}\n", &lines[mark.len()..])
    };
    let markdown = [
        indented("", "", "A"),
        indented("- ", "  ", "B"),
        indented("> ", "> ", "C"),
    ]
    .concat();
    let mut page = shown(&markdown);
    let codes = ["A", "B", "C"].map(|letter| left(&page.rt, &format!("graph LR\n{letter}")));
    page.wait();
    let labels = ["A", "B", "C"].map(|letter| left(&page.rt, letter));
    for lefts in [codes, labels] {
        assert!(is_near(lefts[1], lefts[0] + INDENT), "{lefts:?}");
        assert!(is_near(lefts[2], lefts[0] + INDENT), "{lefts:?}");
    }
}

#[test]
fn another_theme_draws_again() {
    let mut page = drawn(FENCE);
    // The engine writes a color with 8 bits for each part.
    let is_drawn = |page: &Page, dark: bool| {
        let mut elements = page.rt.elements().into_iter();
        let label = elements.find(|e| e.text.as_deref() == Some("One"));
        let color = label.and_then(|e| e.text_color).expect("the drawing");
        let ink = theme(dark).text;
        let apart = [color.r - ink.r, color.g - ink.g, color.b - ink.b];
        apart.iter().all(|part| part.abs() < 0.01)
    };
    assert!(is_drawn(&page, false));
    page.rt.set_system_dark(true);
    for _ in 0..60 {
        page.rt.frame(1.0 / 120.0);
        assert!(!shows_code(&page.rt));
        assert!(is_drawn(&page, false), "the old drawing");
    }
    page.take_next();
    page.rt.frame(1.0 / 120.0);
    assert!(!shows_code(&page.rt));
    assert!(is_drawn(&page, true), "at once");
}

#[test]
fn the_same_diagram_twice_is_drawn_once() {
    let markdown = format!("{FENCE}\n- ```mermaid\n  graph LR\n  A[One]-->B[Two]\n  ```\n");
    let mut page = window(state_of(&markdown), (WINDOW.0 - TEXT + 490.0, 700.0));
    page.wait();
    let revision = page.rt.state.diagrams.revision;
    let sizes: Vec<f32> = page.figures().iter().map(|rect| rect[3]).collect();
    assert!(sizes.len() == 2 && is_near(sizes[0], sizes[1]), "{sizes:?}");
    assert!(!page.rt.frame(1.0 / 120.0), "the page is still");
    page.rt.state.diagrams.wait_until_idle();
    assert!(page.wakes.try_recv().is_err(), "nothing else was drawn");
    assert_eq!(page.rt.state.diagrams.revision, revision);
}

#[test]
fn another_drawing_takes_its_place_at_once() {
    let mut page = drawn(&format!("{STEPS}\nBelow.\n"));
    let places = |page: &Page| {
        let [first, .., last] = STEP_NAMES;
        [first, last, "Below."].map(|content| text_rect(&page.rt, content))
    };
    // Not so narrow that the old drawing scrolls. Then it would make way as a whole, and nothing could glide.
    page.rt.set_viewport((WINDOW.0 - TEXT + 470.0, 700.0), 1.0);
    settle(&mut page.rt);
    let old = places(&page);
    page.take_next();
    page.rt.frame(1.0 / 120.0);
    let first = places(&page);
    assert_ne!(first, old);
    settle(&mut page.rt);
    assert_eq!(first, places(&page));
}

#[test]
fn a_drawing_that_was_let_go_keeps_its_room() {
    let mut page = drawn(BETWEEN);
    for steps in [0, 10] {
        page.zoom_to(steps);
        let before = (page.figures(), text_rect(&page.rt, "After."));
        page.lets_go();
        assert!(!has_text(&page.rt, "A"));
        assert_eq!(before, (page.figures(), text_rect(&page.rt, "After.")));
        assert_eq!(page.copy_all(), COPIED);
        page.wait();
        assert!(has_text(&page.rt, "A"));
        assert_eq!(before, (page.figures(), text_rect(&page.rt, "After.")));
    }
}

#[test]
fn a_document_without_diagrams_starts_nothing() {
    let mut page = shown(&long_document(1_000));
    page.rt.wheel(500.0, 400.0, -1_000_000.0);
    settle(&mut page.rt);
    assert!(has_text(&page.rt, "Paragraph 999 with some words."));
    assert!(!page.rt.state.diagrams.has_entries());
    assert!(!page.rt.state.diagrams.has_worker());

    let mut page = shown(&format!("{}{FENCE}", long_document(1_000)));
    assert!(!page.rt.state.diagrams.has_entries());
    assert!(!page.rt.state.diagrams.has_worker());
    page.rt.wheel(500.0, 400.0, -1_000_000.0);
    settle(&mut page.rt);
    assert!(page.rt.state.diagrams.is_asking());
}

#[test]
fn a_document_without_diagrams_takes_all_away() {
    let two = format!("{FENCE}\n{BETWEEN}");
    let path = file("away", &two);
    let open = || {
        let mut page = window(opened(&path), WINDOW);
        page.wait();
        assert!(has_text(&page.rt, "One") && has_text(&page.rt, "A"));
        page
    };
    let mut page = open();
    page.rt.drop_files(vec![fixture()], Some((400.0, 300.0)));
    settle(&mut page.rt);
    assert_eq!(page.rt.state.shown_path(), Some(fixture().as_path()));
    page.has_let_all_go();

    let mut page = open();
    page.rt.update(|s, tx| close_file(s, tx, 0));
    settle(&mut page.rt);
    page.has_let_all_go();

    let mut page = window(State::preview(&two, None), (360.0, 700.0));
    page.wait();
    assert!(has_text(&page.rt, "One"));
    page.rt.update(|s, tx| {
        let number = s.request.look_up();
        picked(s, tx, number, "b.md".to_owned(), Ok(loaded("text")));
    });
    settle(&mut page.rt);
    page.has_let_all_go();
}

#[test]
fn a_diagram_above_the_view_does_not_move_the_text() {
    let markdown = format!(
        "```mermaid\ngraph TD\nA-->B-->C-->D\n```\n\n{}",
        long_document(80)
    );
    let mut page = shown(&markdown);
    page.rt.wheel(500.0, 400.0, -300.0);
    settle(&mut page.rt);
    let seen = "Paragraph 8 with some words.";
    let before = text_rect(&page.rt, seen);
    page.take_next();
    page.rt.frame(1.0 / 120.0);
    assert!(is_near(text_rect(&page.rt, seen)[1], before[1]));
    settle(&mut page.rt);
    assert!(is_near(text_rect(&page.rt, seen)[1], before[1]));
    assert!(page.figures()[0][1] < 0.0, "the drawing is above");
}

#[test]
fn edit_mode_and_source_edit_show_the_code() {
    for mode in [Mode::Edit, Mode::Source] {
        let mut s = State::default();
        s.show_loaded(loaded(FENCE));
        let mut page = window(s, WINDOW);
        page.wait();
        for mode in [mode, Mode::Read] {
            page.show(mode);
            let is_read = mode == Mode::Read;
            assert_eq!(has_text(&page.rt, "One"), is_read, "{mode:?}");
            assert!(!page.rt.state.diagrams.is_asking());
            let doc = page.rt.state.doc.as_ref().expect("a document");
            assert_eq!(doc.text(), FENCE);
        }

        let mut s = State {
            mode,
            ..State::default()
        };
        s.show_loaded(loaded(FENCE));
        let page = window(s, WINDOW);
        let shows_code = page.rt.elements().iter().any(|e| {
            let text = e.text.as_deref();
            text.is_some_and(|text| text.contains(CODE))
        });
        assert!(shows_code, "{mode:?}");
        assert!(!page.rt.state.diagrams.has_worker(), "{mode:?}");
    }
}

#[test]
fn select_all_copies_the_code_of_a_diagram() {
    let list = "- One.\n\n  ```mermaid\n  graph LR\n  A-->B\n  ```\n- ```mermaid\n  graph TD\n  A\n  ```\n";
    let formulas = format!("A $x^2$.\n\n{FENCE}\n$$\ny\n$$\n");
    let several = format!("{FENCE}{BETWEEN}{STEPS}");
    for markdown in [BETWEEN, FENCE, &several, list, &formulas] {
        let mut page = shown(markdown);
        let before = page.copy_all_with_html();
        if markdown == BETWEEN {
            assert_eq!(before.0, COPIED);
            assert!(before.1.contains("<pre>"));
        }
        page.wait();
        assert_ne!(page.figures().len(), 0);
        assert_eq!(page.copy_all_with_html(), before);
    }
}

#[test]
fn a_selection_stays_when_a_drawing_arrives() {
    let list = "- One.\n\n  ```mermaid\n  graph LR\n  A-->B\n  ```\n\nAfter.\n";
    for markdown in [BETWEEN, FENCE, list] {
        let mut page = shown(markdown);
        let before = page.select_all();
        page.wait();
        assert_ne!(page.figures().len(), 0);
        assert_eq!(page.rt.selected_text(), Some(before));
    }
}

#[test]
fn a_selection_asks_for_no_diagram_out_of_view() {
    let far = long_document(500);
    let mut page = shown(&format!("{far}{FENCE}\n{far}"));
    page.rt.key(primary('a'));
    settle(&mut page.rt);
    page.rt.wheel(500.0, 400.0, -60.0);
    settle(&mut page.rt);
    assert!(!page.rt.state.diagrams.has_entries());
    assert!(page.copy_all().contains(CODE));
}

#[test]
fn a_drag_over_a_diagram_copies_its_code() {
    let mut page = drawn(BETWEEN);
    assert!(has_text(&page.rt, "A"));
    let first = text_rect(&page.rt, "Before.");
    let last = text_rect(&page.rt, "After.");
    let start = (first[0] + 1.0, centre(first).1);
    let end = (last[0] + last[2] + 5.0, centre(last).1);
    drag(&mut page.rt, start, end);
    assert_eq!(page.rt.selected_text().as_deref(), Some(COPIED));
}

#[test]
fn code_with_many_lines_is_copied_as_a_whole() {
    // Together, the unseen lines would be higher than the drawing.
    let code = format!("graph LR\n{}A-->B", "\n".repeat(10_000));
    let markdown = format!("Before.\n\n```mermaid\n{code}\n```\n\nAfter.\n");
    for scale in [1.0, 1.25, 2.0, 3.0] {
        let mut page = drawn(&markdown);
        page.rt.set_viewport(WINDOW, scale);
        settle(&mut page.rt);
        let first = text_rect(&page.rt, "Before.");
        let drawing = page.figures()[0];
        let start = (first[0] + 1.0, centre(first).1);
        let end = (drawing[0] + 100.0, drawing[1] + 1.0);
        drag(&mut page.rt, start, end);
        let found = page.rt.selected_text().expect("a selection");
        assert!(found == format!("Before.\n{code}"), "{scale}");
        let found = page.copy_all();
        assert!(found == format!("Before.\n{code}\nAfter."), "{scale}");
    }
}

#[test]
fn a_label_cannot_be_selected() {
    let mut page = drawn(BETWEEN);
    let (x, y) = centre(text_rect(&page.rt, "A"));
    for _ in 0..2 {
        page.rt.pointer_move(x, y);
        page.rt.pointer_down(x, y);
        page.rt.pointer_up(x, y);
        page.rt.frame(0.02);
    }
    settle(&mut page.rt);
    assert_eq!(
        page.rt.selected_text().filter(|text| !text.is_empty()),
        None
    );
}

#[test]
fn a_screen_reader_hears_one_figure() {
    let mut s = state_of(FENCE);
    s.localizer = Arc::new(Localizer::for_locale(Some("en-US")));
    let mut page = window(s, WINDOW);
    page.wait();
    let tree = page.rt.accessibility_tree();
    let nodes = || tree.nodes.iter().map(|(_, node)| node);
    let figures: Vec<_> = nodes().filter(|n| n.role() == Heard::Figure).collect();
    assert_eq!(figures.len(), 1);
    assert_eq!(figures[0].label(), Some("Diagram"));
    assert_eq!(figures[0].description(), Some(CODE));
    let is_label = |text: Option<&str>| text.is_some_and(|text| ["One", "Two"].contains(&text));
    assert!(!nodes().any(|n| is_label(n.label()) || is_label(n.value())));
}

#[test]
fn a_diagram_that_is_drawn_is_settled() {
    let mut page = shown(FENCE);
    assert!(!is_settled(&page.rt.state));
    page.wait();
    assert!(is_settled(&page.rt.state));
}
