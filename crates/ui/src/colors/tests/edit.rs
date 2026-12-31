//! Headless tests of the colors of code in Edit mode.

use std::collections::BTreeMap;

use nagira_markdown::Piece;
use rune::tok::TextStyle;
use rune::{Ime, Key, KeyEvent, Mods, PaintCluster, PaintTextRun};

use super::time::{Slow, blocks};
use super::*;
use crate::commands::Command;
use crate::edit_tests::typed;
use crate::page::tests::{open_at, page, state};
use crate::style::code_font;

/// A line of code with a keyword, a string and a comment.
const LINE: &str = "let a = \"b\"; // c";

fn color(kind: CodeKind) -> Color {
    code_color(kind, &theme(false))
}

/// Types `text` letter by letter.
fn type_in(rt: &mut Runtime<State>, text: &str) {
    for letter in text.chars() {
        rt.key(typed(letter.encode_utf8(&mut [0; 4])));
    }
}

fn press(rt: &mut Runtime<State>, key: Key) {
    let mods = Mods::default();
    rt.key(KeyEvent { key, mods });
}

/// Where `part` starts in `markdown`.
fn place(markdown: &str, part: &str) -> u32 {
    markdown.find(part).expect("it is there") as u32
}

/// The lines of code from top to bottom, each as its parts that have a color of their own. Blanks do not show, and tags
/// are left out.
fn code_lines(rt: &mut Runtime<State>) -> Vec<Vec<(String, Color)>> {
    let snapshot = rt.frame_snapshot(0.0).snapshot;
    let elements = rt.elements();
    let is_tag = |run: &PaintTextRun| {
        let parent = run.element_index.and_then(|at| elements[at].parent);
        let key = parent.and_then(|parent| elements[parent].key.as_deref());
        key.is_some_and(|key| key.starts_with("tag-"))
    };
    let mut lines: BTreeMap<i32, Vec<(String, Color)>> = BTreeMap::new();
    for command in &snapshot.commands {
        let PaintCommand::Text(run) = command else {
            continue;
        };
        let text = &run.display[run.bytes.clone()];
        if run.style.family != code_font(1.0).family || text.trim().is_empty() || is_tag(run) {
            continue;
        }
        let line = lines.entry(run.baseline_origin[1] as i32).or_default();
        match line.last_mut() {
            Some((last, color)) if *color == run.color => last.push_str(text),
            _ => line.push((text.to_owned(), run.color)),
        }
    }
    let trimmed = |(text, color): (String, Color)| (text.trim().to_owned(), color);
    let lines = lines.into_values();
    lines
        .map(|line| line.into_iter().map(trimmed).collect())
        .collect()
}

#[test]
fn a_key_has_its_colors_in_its_frame() {
    let markdown = format!("```rust\n{LINE}\nfn f() {{}}\n```\n");
    let mut rt = open_at(&markdown, place(&markdown, "let"));
    assert_eq!(ink(&mut rt, "let"), color(CodeKind::Keyword));
    type_in(&mut rt, "//");
    let commented = format!("//{LINE}");
    assert_eq!(ink(&mut rt, &commented), color(CodeKind::Comment));
    assert_eq!(ink(&mut rt, "fn"), color(CodeKind::Keyword));
    rt.key(primary('z'));
    assert_eq!(ink(&mut rt, "let"), color(CodeKind::Keyword));
    type_in(&mut rt, "/*");
    assert_eq!(ink(&mut rt, "fn f() {}"), color(CodeKind::Comment));
}

#[test]
fn the_language_can_be_typed() {
    let markdown = format!("```rust\n{LINE}\n```\n");
    let mut rt = open_at(&markdown, place(&markdown, "\n"));
    assert_eq!(ink(&mut rt, "let"), color(CodeKind::Keyword));
    type_in(&mut rt, "x");
    assert_eq!(ink(&mut rt, LINE), theme(false).text);
    press(&mut rt, Key::Backspace);
    assert_eq!(ink(&mut rt, "let"), color(CodeKind::Keyword));
}

/// The lines of code of `markdown` in both modes, in a window that shows all of them.
fn in_both_modes(markdown: &str) -> [Vec<Vec<(String, Color)>>; 2] {
    [state_of(markdown), state(markdown, 0)].map(|state| {
        let mut rt = Runtime::new(state, view, (900.0, 3000.0), env());
        settle(&mut rt);
        code_lines(&mut rt)
    })
}

#[test]
fn a_cut_block_has_the_colors_of_read_mode() {
    let long = format!("/*\n{}*/\nlet b = 1;\n", "a\n".repeat(100));
    let plain = format!("Text.\n\n```rust\n{long}```\n");
    let quoted = format!("Text.\n\n> ```rust\n> {}```\n", long.replace('\n', "\n> "));
    let item = format!("Text.\n\n- ```rust\n  {}```\n", long.replace('\n', "\n  "));
    let windows = quoted.replace('\n', "\r\n");
    for markdown in [plain, quoted, item, windows] {
        let [read, edit] = in_both_modes(&markdown);
        assert_eq!(read.len(), 103, "{markdown:.40}");
        assert_eq!(read[50], [("a".to_owned(), color(CodeKind::Comment))]);
        let keyword = ("let".to_owned(), color(CodeKind::Keyword));
        assert_eq!(read[102][0], keyword);
        assert_eq!(edit, read, "{markdown:.40}");
    }
}

#[test]
fn front_matter_and_html_have_colors() {
    let mut rt = open_at("---\r\na: 1\r\n---", 5);
    assert_eq!(ink(&mut rt, "a"), color(CodeKind::Function));
    let mut rt = open_at("<a b=\"c\">", 0);
    assert_eq!(ink(&mut rt, "a"), color(CodeKind::Keyword));
}

#[test]
fn diagrams_and_formulas_have_the_colors_of_code() {
    // The code of a diagram shows only while its language is typed.
    let mut rt = open_at(&DIAGRAM.replacen("mermaid", "", 1), 0);
    rt.update(|s, tx| Command::Language.run(s, tx));
    rt.frame(0.1);
    type_in(&mut rt, "mermaid");
    assert_eq!(ink(&mut rt, "graph"), color(CodeKind::Keyword));
    let formula = state(FORMULA, 0);
    // Without its engine it is code from the start.
    let mut rt = if cfg!(feature = "math") {
        answered(formula, 500.0)
    } else {
        polled(formula)
    };
    assert_eq!(ink(&mut rt, "\\frac"), color(CodeKind::Function));
}

#[test]
fn colors_stay_around_a_composed_text() {
    let markdown = format!("```rust\n{LINE}\n```\n");
    let mut rt = open_at(&markdown, place(&markdown, "let"));
    let before = reads(&rt);
    rt.ime(Ime::Preedit("xy".into(), Some((2, 2)), Vec::new()));
    assert_eq!(ink(&mut rt, "xy"), theme(false).text);
    assert_eq!(ink(&mut rt, "let"), color(CodeKind::Keyword));
    assert_eq!(ink(&mut rt, "// c"), color(CodeKind::Comment));
    assert_eq!(reads(&rt), before);
    rt.ime(Ime::Commit("//".into()));
    let commented = format!("//{LINE}");
    assert_eq!(ink(&mut rt, &commented), color(CodeKind::Comment));
}

/// All letters that are drawn, each with its style, and where each of them is. The tags have the letters of
/// [`COLORED`].
fn letters(rt: &mut Runtime<State>) -> (Vec<(String, TextStyle)>, Vec<[f32; 2]>) {
    let snapshot = rt.frame_snapshot(0.0).snapshot;
    let runs = snapshot
        .commands
        .iter()
        .filter_map(|command| match command {
            PaintCommand::Text(run) => Some(run),
            _ => None,
        });
    let of_run = |run: &PaintTextRun| {
        let [left, y] = run.baseline_origin;
        let letter = |cluster: &PaintCluster| {
            let shown = run.display.replace(NO_COLORS, COLORED);
            let text = shown[cluster.bytes.clone()].to_owned();
            ((text, run.style), [left + cluster.x, y])
        };
        run.clusters.iter().map(letter).collect::<Vec<_>>()
    };
    runs.flat_map(of_run).unzip()
}

/// The code of the test that nothing moves, in a block of `info`, plain or in a quote.
fn moving(info: &str, is_quoted: bool) -> String {
    let words = "word ".repeat(40);
    let code = format!("```{info}\n{MIXED}{words}\n```\n");
    if is_quoted {
        let lines = code.trim_end().replace('\n', "\n> ");
        format!("Text.\n\n> {lines}\n\nEnd.\n")
    } else {
        format!("Text.\n\n{code}\nEnd.\n")
    }
}

#[test]
fn nothing_moves_in_edit_mode() {
    let of_language = |info, is_quoted, caret: &str| {
        let markdown = moving(info, is_quoted);
        let mut rt = open_at(&markdown, place(&markdown, caret));
        let board = rune::clipboard::memory();
        rt.use_clipboard(&board);
        let drawn = (shape(&rt), letters(&mut rt));
        rt.key(primary('a'));
        settle(&mut rt);
        rt.key(primary('c'));
        settle(&mut rt);
        let copied = board.content().expect("a copy").text().to_owned();
        (drawn, copied, reads(&rt))
    };
    for (is_quoted, caret) in [(false, "a ="), (false, "End"), (true, "a ="), (true, "End")] {
        let ((shape, (letters, places)), copied, read) = of_language(COLORED, is_quoted, caret);
        let ((plain_shape, (plain_letters, plain_places)), plain_copied, plain_read) =
            of_language(NO_COLORS, is_quoted, caret);
        assert_eq!((read, plain_read), (1, 0));
        assert_eq!(shape, plain_shape, "{is_quoted} {caret}");
        assert_eq!(letters, plain_letters, "{is_quoted} {caret}");
        for (at, plain_at) in places.iter().zip(&plain_places) {
            let apart = (at[0] - plain_at[0]).abs() + (at[1] - plain_at[1]).abs();
            assert!(apart < 0.01, "{at:?} is not {plain_at:?}");
        }
        assert!(copied.contains("```rust"));
        assert_eq!(copied, plain_copied.replace("rusx", "rust"));
    }
}

/// Whether the code of the piece with the caret is kept as Rust.
fn has_caret_kept(slow: &Slow) -> bool {
    let rust = Language::of_info("rust").expect("a language");
    let page = page(&slow.rt);
    let is_above = |piece: &Piece| piece.range.start <= page.caret();
    let piece = page.split.pieces.iter().rposition(is_above);
    let piece = piece.expect("the caret is in a block");
    let text = slow.rt.state.doc.as_ref().expect("the document").text();
    let code = Code::of_piece(text, &page.split.pieces, piece).expect("code");
    let kept = slow.rt.state.colors.kept.borrow();
    kept.get(&rust)
        .is_some_and(|of_language| of_language.contains_key(code.text()))
}

/// Runs the frame after a key, which has to read the block with the caret, and one more at most.
fn assert_comes_first(slow: &mut Slow, what: &str) {
    slow.rt.frame(FRAME);
    let reads = slow.reads();
    assert!((1..=2).contains(&reads), "{reads} blocks after {what}");
    assert!(has_caret_kept(slow), "{what}");
}

#[test]
fn a_key_comes_before_the_blocks_that_are_left() {
    let markdown = blocks(40);
    let mut slow = Slow::new(state(&markdown, place(&markdown, " = 0;\nlet a3_1")));
    assert_eq!(slow.reads(), 1);
    assert!(has_caret_kept(&slow));
    for letter in ["x", "y", "z"] {
        type_in(&mut slow.rt, letter);
        assert_comes_first(&mut slow, letter);
    }
    slow.rt.key(primary('z'));
    assert_comes_first(&mut slow, "an undo");
    assert!(slow.plain() > 0);
    slow.rest();
}

#[test]
fn a_language_comes_before_the_blocks_that_are_left() {
    let markdown = blocks(40);
    let fence = place(&markdown, "rust\nlet a3_0");
    let mut markdown = markdown;
    markdown.replace_range(fence as usize..fence as usize + "rust".len(), "r");
    let mut slow = Slow::new(state(&markdown, fence + 1));
    assert_eq!(slow.reads(), 1);
    assert!(!has_caret_kept(&slow));
    type_in(&mut slow.rt, "s");
    assert_comes_first(&mut slow, "the language");
    assert!(slow.plain() > 0);
    slow.rest();
}

#[test]
fn the_page_comes_to_rest_with_the_caret_away() {
    let markdown = blocks(60);
    let mut slow = Slow::new(state(&markdown, place(&markdown, "let a0_0")));
    slow.jump(0.5);
    assert!(slow.plain() > 0);
    slow.rest();
    // Each update asks for the block with the caret, whose row is not built.
    slow.rt.update(|_, _| {});
    slow.rt.frame(FRAME);
    slow.rest();
}

#[test]
fn each_frame_reads_one_more_block_in_edit_mode() {
    let mut slow = Slow::new(state(&blocks(200), 0));
    let plain = slow.plain();
    assert!(plain > 1, "{plain}");
    let frames = slow.rest();
    assert!((1..=plain).contains(&frames), "{frames} for {plain}");
    for _ in 0..30 {
        slow.rt.wheel(400.0, 400.0, -600.0);
        slow.rt.frame(FRAME);
    }
    assert!(slow.plain() > 0);
    slow.rest();
    slow.jump(1.0);
    assert!(slow.plain() > 0);
    slow.rest();
    slow.rt.key(primary('a'));
    slow.rt.frame(FRAME);
    slow.rest();
}

#[test]
fn a_block_is_looked_through_once_for_all_its_fields() {
    let block = format!("```rust\n{}```\n\n", "let a = 1;\n".repeat(1000));
    let markdown = block.repeat(2);
    let mut rt = open_at(&markdown, place(&markdown, "let"));
    rt.poll = Some(poll);
    rt.frame(FRAME);
    let mut looks = |change: &dyn Fn(&mut Runtime<State>)| {
        rt.state.colors.looks.set(0);
        change(&mut rt);
        rt.frame(FRAME);
        rt.state.colors.looks.get()
    };
    // The rows are built twice in the frame of a key: before its text is in the document, and after.
    let key = looks(&|rt| type_in(rt, "x"));
    assert!((1..=2).contains(&key), "{key}");
    let update = looks(&|rt| rt.update(|_, _| {}));
    assert_eq!(update, 1);
    // The end of the page has fields of the second block, and the caret is in the first.
    let jump = looks(&|rt| rt.update(|s, tx| tx.scroll_to_y("doc", s.scroll_max_y)));
    assert!((1..=3).contains(&jump), "{jump}");
}
