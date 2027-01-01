//! Headless tests of the line at the top of code, in Edit mode.

use rune::a11y::Action;
use rune::clipboard::MemoryClipboard;
use rune::{Cursor, Ime, Key, PopupEntry, Runtime};

use super::super::keys::tests::{press, press_with, shift};
use super::super::mouse::tests::selected;
use super::super::selected::Selected;
use super::super::tests::{
    assert_focused, click_at, field_rect, open, page, put_caret, shown, state, text,
};
use super::*;
use crate::mode::Mode;
use crate::tests::helpers::{answered, centre, drag, env, primary, settle, text_rect};
use crate::view::code_head::tests::{Head, check_places, heads, kinds, tags};
use crate::{State, poll, view};

/// More lines than a piece has.
const LINES: usize = 300;

/// A page with code of several pieces, with a caret at `|`, and that code.
fn cut() -> (String, String) {
    let code: Vec<String> = (0..LINES).map(|line| format!("let a{line};")).collect();
    let code = code.join("\n");
    (format!("On|e\n\n```rust\n{code}\n```\n\nEnd.\n"), code)
}

pub(in crate::page) fn with_clipboard(rt: &mut Runtime<State>) -> MemoryClipboard {
    let board = rune::clipboard::memory();
    board.set_text("old");
    rt.use_clipboard(&board);
    board
}

/// The text on the clipboard.
pub(in crate::page) fn on(board: &MemoryClipboard) -> String {
    let content = board.content().expect("a text");
    content.text().to_owned()
}

/// The middle of the tag of the first block with one.
fn tag(rt: &Runtime<State>) -> (f32, f32) {
    let head = heads(rt).into_iter().find_map(|head| head.tag);
    centre(head.expect("a tag").1)
}

fn icon(rt: &Runtime<State>) -> (f32, f32) {
    centre(heads(rt)[0].copy)
}

/// Between the tag and the icon of the first block.
fn beside(rt: &Runtime<State>) -> (f32, f32) {
    let (x, y) = icon(rt);
    (x - 60.0, y)
}

fn click(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    click_at(rt, x, y);
}

fn heads_in(mode: Mode, markdown: &str, caret: u32) -> Vec<Head> {
    let mut s = state(markdown, caret);
    s.mode = mode;
    if mode == Mode::Read {
        s.page = None;
    }
    // Edit mode has no line for a formula before it is known that it cannot be drawn.
    if cfg!(feature = "math") && markdown.contains("```math") {
        return heads(&answered(s, 9000.0));
    }
    let mut rt = Runtime::new(s, view, (900.0, 9000.0), env());
    settle(&mut rt);
    heads(&rt)
}

#[test]
fn both_modes_have_the_same_line() {
    // Edit mode never shows a diagram as code.
    let is_code = |(markdown, _): &(String, Option<String>)| !markdown.contains("mermaid");
    for (markdown, tag) in kinds().into_iter().filter(is_code) {
        // The caret is outside of the code. Only text after it can follow front matter.
        let (markdown, caret) = if markdown.starts_with("---") {
            let markdown = format!("{markdown}\nEnd.\n");
            let end = markdown.len() as u32 - 1;
            (markdown, end)
        } else {
            (format!("One.\n\n{markdown}"), 0)
        };
        let mut edit = heads_in(Mode::Edit, &markdown, caret);
        assert_eq!(edit.len(), 1, "{markdown:?}");
        let shown = edit[0].tag.as_ref().map(|(shown, _)| shown);
        assert_eq!(shown, tag.as_ref(), "{markdown:?}");
        check_places(&edit[0], 1.0, &markdown);
        let read = heads_in(Mode::Read, &markdown, caret);
        if markdown.contains("<div>") {
            // Edit mode shows the empty line at the end of HTML too.
            edit[0].card[3] = read[0].card[3];
        }
        assert_eq!(edit, read, "{markdown:?}");
    }
}

#[test]
fn a_block_of_several_pieces_has_one_line() {
    let markdown = cut().0.replace('|', "");
    let mut edit = heads_in(Mode::Edit, &markdown, 0);
    let read = heads_in(Mode::Read, &markdown, 0);
    assert_eq!((edit.len(), read.len()), (1, 1));
    // The card of the first piece ends with it.
    assert!(edit[0].card[3] < read[0].card[3]);
    edit[0].card[3] = read[0].card[3];
    assert_eq!(edit, read);
}

#[test]
fn a_click_on_the_icon_copies_all_pieces() {
    let (markdown, code) = cut();
    let mut rt = open(&markdown);
    rt.poll = Some(poll);
    let board = with_clipboard(&mut rt);
    assert!(page(&rt).split.pieces.len() > 4, "the code is cut");
    let selected = Selected {
        anchor: 0,
        caret: 2,
    };
    rt.update(move |s, _| {
        s.on_page(|page, doc| page.select(doc.text(), selected));
    });
    settle(&mut rt);
    let point = icon(&rt);
    click(&mut rt, point);
    assert_eq!(on(&board), code);
    assert_eq!(page(&rt).ends(), selected);
    assert_focused(&rt, "after the copy");
    let id = page(&rt).ids[1];
    assert!(rt.state.is_copied(CodeAt::Block(id)));
    let end = rt.clock() + 2.1;
    while rt.clock() < end {
        rt.frame(0.016);
    }
    assert!(!rt.state.is_copied(CodeAt::Block(id)));
    assert_eq!(text(&rt), markdown.replace('|', ""));
}

/// After an edit, the ids can be those of other blocks.
#[test]
fn an_edit_ends_the_check_mark_and_the_tint() {
    type Edit = fn(&mut Runtime<State>);
    let code = "\n\n  ```rust\n  a\n  ```\n\n  ```js\n  b\n  ```\n";
    let edits: [(&str, usize, Edit); 4] = [
        ("- x|", 1, |rt| press(rt, Key::Enter)),
        ("- |x", 0, |rt| rt.paste("\n\n```c\nd\n```\n\n".to_owned())),
        ("- x|", 0, |rt| press(rt, Key::Text("y".into()))),
        // The caret goes back to the second block, and takes its id along.
        ("- x|", 0, |rt| rt.key(primary('z'))),
    ];
    for (item, of, edit) in edits {
        let mut rt = open(&format!("{item}{code}"));
        let _board = with_clipboard(&mut rt);
        let last = text(&rt).find("b\n").expect("the second block") as u32;
        let caret = page(&rt).caret();
        put_caret(&mut rt, last);
        press(&mut rt, Key::Text("z".into()));
        put_caret(&mut rt, caret);
        let point = centre(heads(&rt)[of].copy);
        click(&mut rt, point);
        let marks = |rt: &Runtime<State>| {
            let mut ids = page(rt).ids.iter();
            let is_marked = ids.any(|id| rt.state.is_copied(CodeAt::Block(*id)));
            (is_marked, page(rt).mouse.icon.is_some())
        };
        assert_eq!(marks(&rt), (true, true));
        edit(&mut rt);
        settle(&mut rt);
        assert_eq!(marks(&rt), (false, false), "{:?}", shown(&rt));
    }
}

#[test]
fn the_icon_copies_the_code_without_what_is_around_it() {
    for (markdown, code) in [
        (
            "One|\r\n\r\n> ```rust\r\n> a\r\n>   b\r\n> ```\r\n",
            "a\n  b",
        ),
        ("One|\n\n- x\n\n  ```\n  a\n\n  ```\n", "a\n"),
        ("One|\n\n    a\n\n      b\n", "a\n\n  b"),
        ("---\r\na: 1\r\nb: 2\r\n---\r\n\r\nEnd|", "a: 1\nb: 2"),
        ("One|\n\n<div>\n a\n</div>\n", "<div>\n a\n</div>"),
        ("One|\n\n```\n\0\n```\n", "\u{fffd}"),
        ("One|\n\n```rust\n```\n", "old"),
        ("One|\n\n```rust", "old"),
    ] {
        let mut rt = open(markdown);
        let board = with_clipboard(&mut rt);
        let point = icon(&rt);
        click(&mut rt, point);
        assert_eq!(on(&board), code, "{markdown:?}");
        assert_eq!(shown(&rt), markdown);
    }
}

#[test]
fn a_copy_takes_composed_text_along() {
    let mut rt = open("```rust\nlet |a;\n```\n");
    let board = with_clipboard(&mut rt);
    rt.ime(Ime::Preedit("日本".into(), Some((6, 6)), Vec::new()));
    settle(&mut rt);
    let point = icon(&rt);
    click(&mut rt, point);
    assert_eq!(on(&board), "let 日本a;");
    assert_eq!(shown(&rt), "```rust\nlet 日本|a;\n```\n");
    assert_focused(&rt, "after the copy");
}

#[test]
fn the_hand_is_over_the_tag_and_the_icon() {
    let mut rt = open("On|e\n\n```rust\nlet a;\n```\n");
    let code = centre(text_rect(&rt, "let a;"));
    let key = format!("copy-{}", page(&rt).ids[1]);
    let filled = |rt: &Runtime<State>| {
        let elements = rt.elements();
        let icon = elements.iter().find(|e| e.key.as_deref() == Some(&key));
        icon.expect("the icon").fill.a > 0.0
    };
    for (point, cursor, has_tint) in [
        (tag(&rt), Cursor::Pointer, false),
        (icon(&rt), Cursor::Pointer, true),
        (beside(&rt), Cursor::Text, false),
        (icon(&rt), Cursor::Pointer, true),
        (code, Cursor::Text, false),
        (icon(&rt), Cursor::Pointer, true),
    ] {
        rt.pointer_move(point.0, point.1);
        settle(&mut rt);
        assert_eq!(page(&rt).mouse.cursor, cursor, "at {point:?}");
        assert_eq!(filled(&rt), has_tint, "at {point:?}");
    }
    rt.pointer_leave();
    settle(&mut rt);
    assert!(!filled(&rt));
}

#[test]
fn a_scroll_takes_the_hand_and_the_tint_from_the_icon() {
    let below = "Text.\n\n".repeat(100);
    let mut rt = open(&format!("On|e\n\n```\na\n```\n\n{below}"));
    let id = page(&rt).ids[1];
    let mouse = |rt: &Runtime<State>| (page(rt).mouse.cursor, page(rt).mouse.icon);
    let (x, y) = icon(&rt);
    rt.pointer_move(x, y);
    settle(&mut rt);
    assert_eq!(mouse(&rt), (Cursor::Pointer, Some(id)));
    rt.wheel(x, y, -60.0);
    settle(&mut rt);
    assert!(icon(&rt).1 < y - 30.0, "the page scrolled");
    assert_eq!(mouse(&rt), (Cursor::Text, None));
    rt.wheel(x, y, 60.0);
    settle(&mut rt);
    assert_eq!(mouse(&rt), (Cursor::Pointer, Some(id)));
    // Without the mouse on the page, a scroll asks for nothing.
    rt.pointer_leave();
    settle(&mut rt);
    rt.update(|_, tx| tx.scroll_by_f64("doc", None, Some(1.0)));
    settle(&mut rt);
    assert_eq!(mouse(&rt).1, None);
}

#[test]
fn a_click_beside_the_tag_goes_to_the_code() {
    for (markdown, after) in [
        (
            "On|e\n\n```rust\nlet a;\n```",
            "One\n\n```rust\n|let a;\n```",
        ),
        ("On|e\n\n    let a;", "One\n\n    |let a;"),
        (
            "On|e\r\n\r\n> ```\r\n> a\r\n> ```",
            "One\r\n\r\n> ```\r\n> |a\r\n> ```",
        ),
        ("On|e\n\n```rust\n```", "One\n\n```rust\n|```"),
        ("On|e\n\n```rust", "One\n\n```rust|"),
        ("```ru|st\n```", "```rust\n|```"),
    ] {
        let mut rt = open(markdown);
        let point = beside(&rt);
        let point = if markdown.starts_with("```") {
            // The space of the code, which has no field now.
            (point.0, point.1 + 26.0)
        } else {
            point
        };
        click(&mut rt, point);
        assert_eq!(shown(&rt), after);
        assert_focused(&rt, markdown);
    }
}

#[test]
fn a_click_on_the_tag_puts_the_caret_behind_the_name() {
    for (markdown, after) in [
        ("On|e\n\n```rust\na\n```", "One\n\n```rust|\na\n```"),
        (
            "On|e\n\n``` rust {1,3}\na\n```",
            "One\n\n``` rust| {1,3}\na\n```",
        ),
        ("On|e\n\n```\na\n```", "One\n\n```|\na\n```"),
        ("On|e\n\n``` {1,3}\na\n```", "One\n\n```| {1,3}\na\n```"),
        ("On|e\r\n\r\n- ~~~js\r\n  a", "One\r\n\r\n- ~~~js|\r\n  a"),
        ("On|e\n\n```rust", "One\n\n```rust|"),
        ("```rust\na|\n```", "```rust|\na\n```"),
    ] {
        for is_pressed_by_reader in [false, true] {
            let mut rt = open(markdown);
            if is_pressed_by_reader {
                let piece = usize::from(markdown.starts_with("On"));
                let key = format!("tag-{}", page(&rt).ids[piece]);
                assert!(rt.accessibility_action(&key, Action::Click, None));
                settle(&mut rt);
            } else {
                let point = tag(&rt);
                click(&mut rt, point);
            }
            assert_eq!(shown(&rt), after);
            assert!(matches!(page(&rt).active.place, Where::Language(_)));
            assert_focused(&rt, markdown);
        }
    }
}

#[test]
fn a_screen_reader_presses_the_icon() {
    let mut rt = open("On|e\n\n```rust\nlet a;\n```\n");
    let board = with_clipboard(&mut rt);
    let key = format!("copy-{}", page(&rt).ids[1]);
    assert!(rt.accessibility_action(&key, Action::Click, None));
    settle(&mut rt);
    assert_eq!(on(&board), "let a;");
    assert_eq!(shown(&rt), "On|e\n\n```rust\nlet a;\n```\n");
}

/// Composes a text, and presses the icon or the tag of the last block with a line, as a screen reader does.
fn press_while_composing(markdown: &str, composed: &str, part: &str) -> (Runtime<State>, String) {
    press_in(open(markdown), composed, part)
}

fn press_in(mut rt: Runtime<State>, composed: &str, part: &str) -> (Runtime<State>, String) {
    let board = with_clipboard(&mut rt);
    let keys = page(&rt).ids.iter().rev().map(|id| format!("{part}-{id}"));
    let key = keys
        .into_iter()
        .find(|key| rt.find(key).is_some())
        .expect(part);
    let end = composed.len();
    rt.ime(Ime::Preedit(composed.into(), Some((end, end)), Vec::new()));
    settle(&mut rt);
    assert!(rt.accessibility_action(&key, Action::Click, None));
    settle(&mut rt);
    (rt, on(&board))
}

/// The press writes the text first, as a click does.
#[test]
fn a_screen_reader_copies_code_while_text_is_composed() {
    for (markdown, composed, code, after) in [
        (
            "|\n\n```rust\na\n```\n",
            "日",
            "a",
            "日|\n\n```rust\na\n```\n",
        ),
        // The text gives the item an indent, and the code has less of it then.
        (
            "- a\n\n- |\n\n      b\n",
            "日",
            "b",
            "- a\n\n- 日|\n\n      b\n",
        ),
        // It makes a fence that has all below it.
        (
            "``|\n\nb\n\n```js\na\n```\n",
            "`",
            "old",
            "```|\n\nb\n\n```js\na\n```\n",
        ),
        (
            "|\r\n\r\n<div>\r\nb",
            "日",
            "<div>\nb",
            "日|\r\n\r\n<div>\r\nb",
        ),
        // It makes a paragraph of the HTML.
        ("<b|c>\n", "日", "old", "<b日|c>\n"),
    ] {
        let (rt, copied) = press_while_composing(markdown, composed, "copy");
        assert_eq!(copied, code, "{markdown:?}");
        assert_eq!(shown(&rt), after);
        assert!(!rt.state.is_composing());
    }
    // An item without text gets the text, though the caret is in the code below it.
    let mut rt = open("- b|\n  ```js\n  a");
    press(&mut rt, Key::Backspace);
    let (rt, copied) = press_in(rt, "日", "copy");
    assert_eq!(copied, "a");
    assert_eq!(shown(&rt), "- 日|\n  ```js\n  a");
    // Right above the code is an empty fence, whose text would start on the same line.
    let (rt, copied) = press_in(open("1. ```\n>     |a\n"), "日", "copy");
    assert_eq!(copied, "日a");
    assert_eq!(shown(&rt), "1. ```\n>     日|a\n");
    // Over what is selected from the start of the code on.
    for (markdown, code, after) in [
        ("```js\n|abc\n```\n", "日c", "```js\n日|c\n```\n"),
        ("    |abc\n", "日c", "    日|c\n"),
    ] {
        let mut rt = open(markdown);
        for _ in 0..2 {
            press_with(&mut rt, Key::Right, shift());
        }
        let (rt, copied) = press_in(rt, "日", "copy");
        assert_eq!((&*copied, &*shown(&rt)), (code, after));
    }
    // In the code itself.
    let (rt, copied) = press_while_composing("```c\r\na|\r\n```\r\n", "日", "copy");
    assert_eq!(copied, "a日");
    assert_eq!(shown(&rt), "```c\r\na日|\r\n```\r\n");
}

/// The text goes on with the code above, though the caret is in a row below it.
#[test]
fn a_screen_reader_copies_what_is_composed_on_a_new_line() {
    for (markdown, code) in [
        ("<div>\na|\n", "<div>\na\n日"),
        ("> <div>\r\n> a|", "<div>\na\n日"),
        ("    a|\n", "a\n日"),
        ("- b\n\n      a|\n\nc\n", "a\n日"),
    ] {
        let mut rt = open(markdown);
        press(&mut rt, Key::Enter);
        let (rt, copied) = press_in(rt, "日", "copy");
        assert_eq!(copied, code, "{markdown:?}");
        assert!(!rt.state.is_composing());
    }
}

/// HTML can end before the last line of its field, and before the new line below it. It is copied without the text then.
#[test]
fn a_screen_reader_copies_html_that_ends_above_what_is_composed() {
    for (markdown, code, after) in [
        ("<!-- a -->\n|", "<!-- a -->", "<!-- a -->\n日|"),
        // The text is code of its own there.
        ("<!-- a -->\n    |", "<!-- a -->", "<!-- a -->\n    日|"),
        (
            "> <pre>\r\n> a</pre>\r\n> |",
            "<pre>\na</pre>",
            "> <pre>\r\n> a</pre>\r\n> 日|",
        ),
    ] {
        let (rt, copied) = press_while_composing(markdown, "日", "copy");
        assert_eq!(copied, code, "{markdown:?}");
        assert_eq!(shown(&rt), after);
    }
    let mut rt = open("<!-- a -->|\n");
    press(&mut rt, Key::Enter);
    let (rt, copied) = press_in(rt, "日", "copy");
    assert_eq!(copied, "<!-- a -->");
    assert_eq!(shown(&rt), "<!-- a -->\n日|\n");
}

#[test]
fn a_screen_reader_copies_code_while_its_closing_fence_is_composed() {
    let (rt, copied) = press_while_composing("```js\na\n``|\n", "`", "copy");
    assert_eq!(copied, "a");
    assert_eq!(shown(&rt), "```js\na\n```|\n");
    // More on that line makes it code again.
    let (rt, copied) = press_in(rt, "日", "copy");
    assert_eq!(copied, "a\n```日");
    assert_eq!(shown(&rt), "```js\na\n```日|\n");
}

/// The composed text gets a block of its own above the code, and that takes the id of the code.
#[test]
fn a_screen_reader_opens_the_tag_while_text_is_composed() {
    for (markdown, after) in [
        ("|\n\n```rust\na\n```\n", "日\n\n```[rust|\na\n```\n"),
        ("|\r\n\r\n- ```js\r\n  a", "日\r\n\r\n- ```[js|\r\n  a"),
        ("```c\na|\n```\n", "```[c|\na日\n```\n"),
    ] {
        let (rt, _) = press_while_composing(markdown, "日", "tag");
        assert_eq!(selected(&rt), after);
        assert_focused(&rt, after);
    }
    // The new fence has the pressed one in its code.
    let (rt, _) = press_while_composing("``|\n\n```js\na\n```\n", "`", "tag");
    assert_eq!(shown(&rt), "```|\n\n```js\na\n```\n");
}

#[test]
fn a_drag_from_the_line_selects_nothing() {
    let markdown = "One\n\n```rust\nlet a;\n```\n\nEnd|\n";
    let ends = |rt: &Runtime<State>| {
        let above = text_rect(rt, "One");
        let below = text_rect(rt, "End");
        [
            (above[0], above[1] + 5.0),
            (below[0] + 20.0, below[1] + 5.0),
        ]
    };
    for to in [0, 1] {
        let mut rt = open(markdown);
        let (from, to) = (icon(&rt), ends(&rt)[to]);
        drag(&mut rt, from, to);
        settle(&mut rt);
        assert_eq!(page(&rt).ends().range().len(), 0);
        assert_eq!(shown(&rt), markdown);
        assert_focused(&rt, "after the drag");
        let (from, to) = (tag(&rt), to);
        drag(&mut rt, from, to);
        settle(&mut rt);
        // Only the name, as after a click.
        assert_eq!(page(&rt).ends().range().len(), 4);
        assert_eq!(shown(&rt), "One\n\n```rust|\nlet a;\n```\n\nEnd\n");
        assert_focused(&rt, "after the drag");
    }
}

#[test]
fn a_drag_to_the_line_ends_at_the_start_of_the_code() {
    let markdown = "O|ne\n\n```rust\nlet a;\n```\n";
    for of in [tag, icon, beside] {
        let mut rt = open(markdown);
        let from = text_rect(&rt, "One");
        let to = of(&rt);
        drag(&mut rt, (from[0], from[1] + 5.0), to);
        settle(&mut rt);
        let selected = page(&rt).ends().range();
        assert_eq!((selected.start, selected.end), (0, 13));
    }
}

#[test]
fn the_field_of_the_tag_is_in_the_line() {
    let long = "a".repeat(300);
    for info in ["rust", "", "rust {1,3}", &long] {
        for code in ["let a;\n", ""] {
            let markdown = format!("On|e\n\n```{info}\n{code}```\n\nEnd.\n");
            let mut rt = open(&markdown);
            let places = |rt: &Runtime<State>| {
                let head = heads(rt).remove(0);
                (head.copy, head.card, text_rect(rt, "End."))
            };
            let before = places(&rt);
            let code_top =
                |rt: &Runtime<State>| (!code.is_empty()).then(|| text_rect(rt, "let a;"));
            let code_before = code_top(&rt);
            let point = tag(&rt);
            click(&mut rt, point);
            assert_eq!(page(&rt).active.place, Where::Language(1));
            assert_eq!(tags(&rt), [None], "the field is in its place");
            assert_eq!(places(&rt), before, "{info:.20} {code:?}");
            assert_eq!(code_top(&rt), code_before);
            let field = field_rect(&rt, 1);
            let (copy, card) = (before.0, before.1);
            assert!((field[0] - card[0] - CODE_PAD_X).abs() < 0.01, "{field:?}");
            assert!(
                (field[0] + field[2] - copy[0]).abs() < 0.51,
                "{field:?} {copy:?}"
            );
            assert!(field[1] >= copy[1] && field[1] + field[3] <= copy[1] + copy[3]);
            // The caret behind a long name is in sight.
            let caret = rt.input_caret(&page(&rt).active_key()).expect("a caret");
            assert!(caret[0] >= field[0] && caret[0] <= field[0] + field[2] + 1.0);
        }
    }
}

#[test]
fn what_is_typed_after_a_click_goes_into_the_tag() {
    let mut rt = open("On|e\n\n```\na\n```\n");
    let point = tag(&rt);
    click(&mut rt, point);
    for letter in ["j", "s"] {
        press(&mut rt, Key::Text(letter.into()));
    }
    assert_eq!(shown(&rt), "One\n\n```js|\na\n```\n");
    put_caret(&mut rt, 0);
    assert_eq!(tags(&rt), [Some("js".to_owned())]);
}

#[test]
fn a_right_click_on_the_line_opens_the_menu() {
    for of in [tag, icon, beside] {
        let mut rt = open("On|e\n\n```rust\nlet a;\n```\n");
        with_clipboard(&mut rt);
        let (x, y) = of(&rt);
        rt.pointer_move(x, y);
        rt.secondary_down(x, y);
        rt.frame(0.016);
        rt.secondary_up(x, y);
        settle(&mut rt);
        let menu = rt.popup_menu().expect("the menu");
        let has_paste =
            |entry: &PopupEntry| matches!(entry, PopupEntry::Item(item) if item.id() == "paste");
        assert!(menu.entries().iter().any(has_paste));
        assert_eq!(shown(&rt), "One\n\n```rust\n|let a;\n```\n");
    }
}

#[test]
fn select_all_leaves_the_line_out() {
    let markdown = "On|e\n\n```\nlet a;\n```\n\nEnd.\n";
    let mut rt = open(markdown);
    let board = with_clipboard(&mut rt);
    rt.key(primary('a'));
    settle(&mut rt);
    assert_eq!(tags(&rt), [Some("<>".to_owned())]);
    rt.key(primary('c'));
    settle(&mut rt);
    assert_eq!(on(&board), "One\n\n```\nlet a;\n```\n\nEnd.");
}
