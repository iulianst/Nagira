//! Headless tests of the colors of code in Read mode.

mod edit;
mod time;

use std::path::PathBuf;
use std::sync::mpsc;

use nagira_i18n::Message;
use nagira_markdown::parse;
use nagira_render::{COLORED_BYTES, CodeKind};
use rune::{Color, PaintCommand, Runtime};

use super::*;
use crate::document::Document;
use crate::files::{Loaded, close_file};
use crate::mode::Mode;
use crate::style::theme;
use crate::tests::helpers::{copying_runtime, env, has_text, primary, settle, state_of};
use crate::{State, poll, set_mode, view};

/// How long a frame takes, in seconds.
const FRAME: f64 = 0.016;

/// How many frames the rows of a page have faded out in, and more.
const FADED: usize = 40;

/// How many blocks the long documents have.
const MANY: usize = 300;

/// How long a test waits for a diagram or a formula.
const LONG: Duration = Duration::from_secs(20);

/// A diagram with a second line that cannot be read.
const DIAGRAM: &str = "```mermaid\ngraph LR\n???\n```\n";

/// A formula without its end.
const FORMULA: &str = "```math\n\\frac{a}{\n```\n";

fn runtime(markdown: &str) -> Runtime<State> {
    let mut rt = Runtime::new(state_of(markdown), view, (900.0, 1400.0), env());
    settle(&mut rt);
    rt
}

/// The same with the `poll` of the app. Without it nothing that is kept is dropped.
fn polled(state: State) -> Runtime<State> {
    let mut rt = Runtime::new(state, view, (900.0, 500.0), env());
    rt.poll = Some(poll);
    settle(&mut rt);
    rt
}

fn frames(rt: &mut Runtime<State>, count: usize) {
    for _ in 0..count {
        rt.frame(FRAME);
    }
}

/// The color of the first run of letters that is `text`, without blanks around it.
fn ink(rt: &mut Runtime<State>, text: &str) -> Color {
    let snapshot = rt.frame_snapshot(0.0).snapshot;
    let of_run = |command: &PaintCommand| match command {
        PaintCommand::Text(run) if run.display[run.bytes.clone()].trim() == text => Some(run.color),
        _ => None,
    };
    let found = snapshot.commands.iter().find_map(of_run);
    found.unwrap_or_else(|| panic!("no run is {text:?}"))
}

/// How many blocks are kept.
fn kept(rt: &Runtime<State>) -> usize {
    let kept = rt.state.colors.kept.borrow();
    kept.values().map(HashMap::len).sum()
}

fn is_kept(rt: &Runtime<State>, code: &str) -> bool {
    let kept = rt.state.colors.kept.borrow();
    kept.values()
        .any(|of_language| of_language.contains_key(code))
}

fn reads(rt: &Runtime<State>) -> usize {
    rt.state.colors.reads.get()
}

/// A language with colors, and one as long without.
const COLORED: &str = "rust";
const NO_COLORS: &str = "rusx";

/// The role, place, text and text size of all elements, and the tree for screen readers. The tag of a block says its
/// language, and [`NO_COLORS`] is there as [`COLORED`].
fn shape(rt: &Runtime<State>) -> (Vec<impl PartialEq + std::fmt::Debug + use<>>, String) {
    let elements = rt.elements().into_iter();
    let same = |text: String| text.replace(NO_COLORS, COLORED);
    let shapes = elements.map(|e| (e.role, e.rect, e.text.map(same), e.text_size));
    (shapes.collect(), same(rt.a11y_json()))
}

/// Different blocks of code.
fn many_blocks() -> String {
    let block = |i| format!("```rust\nlet a{i} = {i};\n```\n\n");
    (0..MANY).map(block).collect::<Vec<_>>().concat()
}

/// The code of the blocks of [`many_blocks`] that are built.
fn built(rt: &Runtime<State>) -> Vec<String> {
    let texts = rt.elements().into_iter().filter_map(|e| e.text);
    texts.filter(|text| text.starts_with("let a")).collect()
}

#[test]
fn code_has_its_colors() {
    let t = theme(false);
    let code = "```rust\nlet a = \"b\"; // c\n```";
    let quoted = "> ```rust\n> let a = \"b\"; // c\n> ```";
    let item = "- ```rust\n  let a = \"b\"; // c\n  ```";
    for markdown in [code, quoted, item] {
        let mut rt = runtime(markdown);
        assert_eq!(ink(&mut rt, "let"), code_color(CodeKind::Keyword, &t));
        assert_eq!(ink(&mut rt, "\"b\""), code_color(CodeKind::String, &t));
        assert_eq!(ink(&mut rt, "// c"), code_color(CodeKind::Comment, &t));
        assert_eq!(ink(&mut rt, "a ="), t.text);
    }
    let mut rt = runtime("---\r\nab: 1\r\ncd: \"e\"\r\n---\r\n");
    assert_eq!(ink(&mut rt, "cd"), code_color(CodeKind::Function, &t));
    assert_eq!(ink(&mut rt, "\"e\""), code_color(CodeKind::String, &t));
}

/// The page of `markdown`, which is one diagram or formula, once it is known what comes of it.
fn answered(markdown: &str) -> Runtime<State> {
    let (woken, wakes) = mpsc::channel();
    let wake: Waker = Arc::new(move || {
        // The test waits for the first only.
        let _ = woken.send(());
    });
    let mut state = state_of(markdown);
    state.diagrams.start(wake.clone());
    state.formulas.start(wake);
    let mut rt = polled(state);
    wakes.recv_timeout(LONG).expect("the work ends");
    settle(&mut rt);
    rt
}

#[test]
fn a_diagram_that_is_not_drawn_has_the_colors_of_code() {
    let keyword = code_color(CodeKind::Keyword, &theme(false));
    // It waits as long as the app has not started.
    let mut rt = runtime(DIAGRAM);
    assert_eq!(ink(&mut rt, "graph"), keyword);
    let mut rt = answered(DIAGRAM);
    let localizer = &rt.state.localizer;
    let why = localizer.text_with(Message::DiagramLine, &[("line", "2")]);
    assert!(has_text(&rt, &why));
    assert_eq!(ink(&mut rt, "graph"), keyword);
}

#[test]
fn a_formula_that_cannot_be_drawn_has_the_colors_of_code() {
    let function = code_color(CodeKind::Function, &theme(false));
    // It waits as long as the app has not started.
    let mut rt = runtime(FORMULA);
    assert_eq!(ink(&mut rt, "\\frac"), function);
    // A build that draws no formulas leaves it so.
    if cfg!(feature = "math") {
        let waiting = rt.instances().len();
        let mut rt = answered(FORMULA);
        assert!(rt.instances().len() > waiting, "no mark is drawn");
        assert_eq!(ink(&mut rt, "\\frac"), function);
    }
}

#[test]
fn code_without_a_language_is_plain() {
    let line = "for a in 1 { \"b\" }";
    let fenced = ["foo", "text", "console", ""].map(|info| format!("```{info}\n{line}\n```"));
    let indented = format!("    {line}");
    for markdown in fenced.iter().chain([&indented]) {
        let mut rt = runtime(markdown);
        assert_eq!(ink(&mut rt, line), theme(false).text, "{markdown}");
        assert_eq!(reads(&rt), 0, "{markdown}");
        assert_eq!(rt.state.colors.kept.borrow().capacity(), 0, "{markdown}");
    }
}

/// How bright a color is, as WCAG has it. The parts of a color of Rune are linear already.
fn luminance(color: Color) -> f32 {
    0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b
}

fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
    a.max(b) / a.min(b)
}

#[test]
fn each_color_can_be_read_on_the_card() {
    let (light, dark) = (theme(false), theme(true));
    assert_eq!(light.card, Color::WHITE);
    assert!(contrast(dark.card, Color::srgb(0x1c_1d_20)) < 1.01);
    // The numbers of the spec.
    for (kind, on_light, on_dark) in [
        (CodeKind::Comment, 6.5, 6.3),
        (CodeKind::Keyword, 10.2, 6.5),
        (CodeKind::String, 6.5, 9.8),
        (CodeKind::Constant, 9.2, 7.3),
        (CodeKind::Function, 6.4, 8.7),
        (CodeKind::Type, 6.8, 10.6),
    ] {
        for (t, expected) in [(&light, on_light), (&dark, on_dark)] {
            let contrast = contrast(code_color(kind, t), t.card);
            assert!(contrast >= 4.5, "{kind:?}: {contrast}");
            assert!((contrast - expected).abs() < 0.1, "{kind:?}: {contrast}");
        }
    }
}

/// Code with letters of many scripts, an emoji and a tab. It ends in a comment.
const MIXED: &str = "let a = \"\u{627}\u{644} \u{5d0}\u{5d1} \u{4e2d}\u{6587} \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} e\u{301}\";\n\
    \u{628}/* fn */\u{62a}\n\tlet b = 1;\n// ";

#[test]
fn nothing_moves() {
    let of_language = |info| {
        let words = "word ".repeat(40);
        let markdown = format!("# A\n\n```{info}\n{MIXED}{words}\n```\n\n- b\n");
        let (mut rt, board) = copying_runtime(&markdown);
        let shape = shape(&rt);
        rt.key(primary('a'));
        rt.frame(0.1);
        rt.key(primary('c'));
        rt.frame(0.2);
        let copied = board.content().expect("a copy");
        let copied = (copied.text().to_owned(), copied.html().map(str::to_owned));
        (shape, copied, reads(&rt))
    };
    let (shape, copied, read) = of_language(COLORED);
    let (plain_shape, plain_copied, plain_read) = of_language(NO_COLORS);
    assert_eq!((read, plain_read), (1, 0));
    assert_eq!(shape, plain_shape);
    assert!(copied.1.is_some());
    assert_eq!(copied, plain_copied);
}

#[test]
fn a_theme_reads_nothing_again() {
    let mut rt = runtime("```rust\nlet a = 1;\n```");
    rt.set_system_dark(true);
    settle(&mut rt);
    let keyword = code_color(CodeKind::Keyword, &theme(true));
    assert_eq!(ink(&mut rt, "let"), keyword);
    assert_eq!(reads(&rt), 1);
}

#[test]
fn a_block_is_read_once() {
    let rust = "```rust\nlet a = 1;\n```\n\n".to_owned();
    let piece = "\\``` ";
    // The engine gives up on this one, so it has no colors.
    let slow = format!("```mdx\n{}\n```", piece.repeat(COLORED_BYTES / piece.len()));
    for markdown in [rust.repeat(2), rust, slow] {
        let mut rt = polled(state_of(&markdown));
        for _ in 0..10 {
            rt.update(|_, _| {});
            frames(&mut rt, 2);
        }
        assert_eq!((reads(&rt), kept(&rt)), (1, 1));
    }
}

#[test]
fn only_built_rows_keep_their_colors() {
    let mut rt = polled(state_of(&many_blocks()));
    for _ in 0..30 {
        rt.wheel(400.0, 400.0, -300.0);
        rt.frame(FRAME);
    }
    frames(&mut rt, 30);
    let built = built(&rt);
    assert!(!built.is_empty() && reads(&rt) > built.len());
    assert_eq!(kept(&rt), built.len());
    assert!(built.iter().all(|code| is_kept(&rt, code)));
}

/// The state of the app with a file open that has the text `markdown`.
fn opened(markdown: &str) -> State {
    let mut s = state_of(markdown);
    s.doc = Some(Document::from_text(markdown, false));
    s.active = Some(s.join(PathBuf::from("a.md")));
    s
}

/// What a file with the text `text` gives when it is read.
fn loaded(text: &str) -> Loaded {
    Loaded {
        text: text.to_owned(),
        has_bom: false,
        items: nagira_render::items(&parse(text)),
    }
}

/// The app with a file open that has a block of code.
fn opened_code() -> Runtime<State> {
    let rt = polled(opened("```rust\nlet a = 1;\n```\n"));
    assert_eq!(kept(&rt), 1);
    rt
}

fn assert_comes_to_nothing(mut rt: Runtime<State>) {
    frames(&mut rt, FADED);
    assert_eq!(kept(&rt), 0);
    assert_eq!(rt.next_wake(), None);
}

#[test]
fn nothing_is_kept_without_code() {
    let mut rt = opened_code();
    rt.update(|s, tx| set_mode(s, tx, Mode::Source));
    assert_comes_to_nothing(rt);

    let mut rt = opened_code();
    rt.update(|s, _| s.show_loaded(loaded("No code.\n")));
    assert_comes_to_nothing(rt);

    let mut rt = opened_code();
    rt.update(|s, tx| close_file(s, tx, 0));
    assert_comes_to_nothing(rt);
}

#[test]
fn rows_of_a_selection_are_not_built() {
    let mut rt = polled(state_of(&many_blocks()));
    rt.key(primary('a'));
    rt.frame(FRAME);
    rt.update(|s, tx| tx.scroll_to_y("doc", s.scroll_max_y / 2.0));
    frames(&mut rt, 30);
    assert!(reads(&rt) < 60, "{} blocks were read", reads(&rt));
    let built = built(&rt);
    assert!(!built.is_empty() && built.iter().all(|code| is_kept(&rt, code)));
    let ends = [0, MANY - 1].map(|i| format!("let a{i} = {i};"));
    let kept_ends = ends
        .iter()
        .filter(|end| !built.contains(end) && is_kept(&rt, end));
    assert_eq!(kept(&rt), built.len() + kept_ends.count());

    // Each update asks for the ends, whose rows are not built. While updates follow each other, they are read once.
    let mut update = || {
        rt.update(|_, _| {});
        frames(&mut rt, 1);
        reads(&rt)
    };
    let first = update();
    for _ in 0..5 {
        assert_eq!(update(), first);
    }
}

#[test]
fn a_copy_leaves_little_behind() {
    let (mut rt, board) = copying_runtime(&many_blocks());
    rt.poll = Some(poll);
    rt.key(primary('a'));
    settle(&mut rt);
    rt.key(primary('c'));
    // The copy is made in this frame, and the app asks for none after it.
    assert!(!rt.frame(FRAME));
    let copied = board.content().expect("a copy");
    assert!(copied.text().contains(&format!("let a{} =", MANY - 1)));
    let built = built(&rt);
    assert!(kept(&rt) <= built.len() + MOST_UNCHECKED, "{}", kept(&rt));
    assert!(built.iter().all(|code| is_kept(&rt, code)));
}
