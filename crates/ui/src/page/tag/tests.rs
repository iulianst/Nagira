//! Headless tests of the keys in the open tag of code, and of what they write.

use rune::{Ime, Key, Mods, PhysicalInput, Runtime};

use super::super::input::tests::{editing, files, save};
use super::super::keys::tests::{press, press_all, press_with, shift};
use super::super::mouse;
use super::super::selected::Selected;
use super::super::tests::{
    assert_focused, click_at, open, open_at, page, put_caret, rect_of, shown, text,
};
use super::super::{Page, Where};
use crate::State;
use crate::document::undo::Way;
use crate::files::Loaded;
use crate::mode::Mode;
use crate::tests::helpers::{centre, click, drag, primary, settle};
use nagira_core::ByteRange;
use nagira_core::history::StepKind;

/// Presses the keys, with `⎋` for Escape and the others as in `press_all`.
pub(super) fn keys(rt: &mut Runtime<State>, keys: &str) {
    for key in keys.chars() {
        match key {
            '⎋' => press(rt, Key::Escape),
            key => press_all(rt, &key.to_string()),
        }
    }
}

pub(super) fn hit(rt: &mut Runtime<State>, shortcut: char) {
    rt.key(primary(shortcut));
    settle(rt);
}

/// The middle of the closed tag of the code that starts with a piece.
fn tag(rt: &Runtime<State>, piece: usize) -> (f32, f32) {
    let key = format!("tag-{}", page(rt).ids[piece]);
    centre(rect_of(rt, &key))
}

/// Clicks the tag of the `of`th block of code with one.
pub(super) fn click_tag(rt: &mut Runtime<State>, of: usize) {
    let pieces = page(rt).split.pieces.iter().enumerate();
    let mut fences = pieces.filter(|(_, piece)| piece.language(text(rt)).is_some());
    let piece = fences.nth(of).expect("code with a tag").0;
    let (x, y) = tag(rt, piece);
    click_at(rt, x, y);
}

/// The page of `before`, after a click on its first tag.
pub(super) fn clicked(before: &str) -> Runtime<State> {
    let mut rt = open(before);
    click_tag(&mut rt, 0);
    rt
}

/// The text with `[` where the selection was started and `|` at the caret, if anything is selected.
pub(super) fn selected(rt: &Runtime<State>) -> String {
    mouse::tests::selected(rt).replace("|[", "|")
}

pub(super) fn select(rt: &mut Runtime<State>, anchor: usize, caret: usize) {
    let selected = Selected {
        anchor: anchor as u32,
        caret: caret as u32,
    };
    rt.update(move |s, _| {
        s.on_page(|page, doc| page.select_whole(doc.text(), selected));
    });
    settle(rt);
}

/// Selects all of the page, as the menu does.
pub(super) fn select_page(rt: &mut Runtime<State>) {
    rt.update(|s, _| {
        s.on_page(|page, doc| page.select_all(doc.text()));
    });
    settle(rt);
}

/// Deletes what is selected, as Cut in the menu does.
pub(super) fn cut(rt: &mut Runtime<State>) {
    rt.update(|s, _| {
        s.on_page(|page, doc| page.recorded(doc, StepKind::Cut, Page::delete_selected));
    });
    settle(rt);
}

/// Undoes all steps.
pub(super) fn undo_all(rt: &mut Runtime<State>) {
    for _ in 0..50 {
        let doc = rt.state.doc.as_ref().expect("the document");
        if doc.recent(Way::Undo, 1).is_empty() {
            return;
        }
        hit(rt, 'z');
    }
    panic!("no end of steps");
}

/// Clicks the tag, presses keys, and checks the document, the caret and the focus. All undone, the first text is there.
pub(super) fn goes(before: &str, pressed: &str, after: &str) {
    let mut rt = clicked(before);
    keys(&mut rt, pressed);
    assert_eq!(selected(&rt), after, "{pressed:?} in {before:?}");
    assert_focused(&rt, after);
    undo_all(&mut rt);
    assert_eq!(text(&rt), before.replacen('|', "", 1));
}

pub(super) const LINES: &str = "a|\n\n```rust {1,3}\nx\n```\n";

#[test]
fn typing_replaces_the_name_and_nothing_else() {
    goes(LINES, "js", "a\n\n```js| {1,3}\nx\n```\n");
    goes(LINES, "⌫", "a\n\n```| {1,3}\nx\n```\n");
    goes("a|\n\n```rust\nx\n```\n", "⌫⌫⌫", "a\n\n```|\nx\n```\n");
    goes("a|\n\n```\nx\n```\n", "js", "a\n\n```js|\nx\n```\n");
    goes(
        "a|\n\n``` {.rust #id}\nx\n```\n",
        "js",
        "a\n\n``` {.js| #id}\nx\n```\n",
    );
    goes(
        "a|\r\n\r\n- ```rust ignore\r\n  x\r\n  ```\r\n",
        "js",
        "a\r\n\r\n- ```js| ignore\r\n  x\r\n  ```\r\n",
    );
    let long = "é".repeat(300);
    goes(
        &format!("a|\n\n```{long} b\nx\n```\n"),
        "js",
        "a\n\n```js| b\nx\n```\n",
    );
}

#[test]
fn enter_and_tab_go_to_the_code() {
    for key in ["\n", "→"] {
        let js = |after: &str| format!("js{key}{after}");
        goes(LINES, &js(""), "a\n\n```js {1,3}\n|x\n```\n");
        // Also if the caret was elsewhere in it.
        goes("```rust\nab|c\n```\n", &js(""), "```js\n|abc\n```\n");
        // What is selected stays.
        goes("```rust\nab|c\n```\n", key, "```rust\n|abc\n```\n");
        goes(LINES, key, "a\n\n```rust {1,3}\n|x\n```\n");
        // Where there is no line of code, one comes.
        let y = format!("{key}y");
        goes("a|\n\n```rs", &y, "a\n\n```rs\ny|");
        goes("a|\n\n> ```rs\n> ```", &y, "a\n\n> ```rs\n> y|\n> ```");
        goes(
            "a|\n\n- ```rs\n  x\n  ```\n",
            &y,
            "a\n\n- ```rs\n  y|x\n  ```\n",
        );
    }
    let mut rt = clicked("```rust\nab|c\n```\n");
    press_with(&mut rt, Key::Enter, shift());
    assert_eq!(selected(&rt), "```rust\n|abc\n```\n");
}

#[test]
fn an_undo_of_enter_selects_the_name_again() {
    let mut rt = clicked("a|\n\n```rs {1}");
    press(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), "a\n\n```rs {1}\n|");
    hit(&mut rt, 'z');
    assert_eq!(selected(&rt), "a\n\n```[rs| {1}");
    hit(&mut rt, 'y');
    assert_eq!(shown(&rt), "a\n\n```rs {1}\n|");
}

#[test]
fn what_a_fence_cannot_have_is_not_taken() {
    goes("a|\n\n```\nx\n```\n", "a`b`", "a\n\n```ab|\nx\n```\n");
    goes("a|\n\n~~~\nx\n~~~\n", "~js~", "a\n\n~~~js~|\nx\n~~~\n");
    // The name stays selected.
    goes("a|\n\n~~~rs\nx\n~~~\n", "~", "a\n\n~~~[rs|\nx\n~~~\n");
    goes("a|\n\n~~~rs\nx\n~~~\n", "~js", "a\n\n~~~js|\nx\n~~~\n");
    goes("a|\n\n```rs\nx\n```\n", "`", "a\n\n```[rs|\nx\n```\n");
    goes("a|\n\n~~~\nx\n~~~\n", "a`b", "a\n\n~~~a`b|\nx\n~~~\n");
    goes(
        "a|\r\n\r\n> ~~~  rs  \r\n> x\r\n> ~~~\r\n",
        "~js~",
        "a\r\n\r\n> ~~~  ~js~|  \r\n> x\r\n> ~~~\r\n",
    );
    // A deletion can bring a tilde to the fence.
    let mut rt = clicked("a|\n\n~~~ ~x\ny\n~~~\n");
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Delete);
    assert_eq!(selected(&rt), "a\n\n~~~| ~x\ny\n~~~\n");
    press(&mut rt, Key::Text("b".into()));
    press(&mut rt, Key::Delete);
    assert_eq!(selected(&rt), "a\n\n~~~b|~x\ny\n~~~\n");
    press(&mut rt, Key::Backspace);
    assert_eq!(selected(&rt), "a\n\n~~~b|~x\ny\n~~~\n");
    // So can Cut in the menu, which does not go through the field.
    press_with(&mut rt, Key::Left, shift());
    cut(&mut rt);
    assert_eq!(selected(&rt), "a\n\n~~~|b[~x\ny\n~~~\n");
}

#[test]
fn all_in_the_field_is_selected() {
    let mut rt = clicked(LINES);
    hit(&mut rt, 'a');
    assert_eq!(selected(&rt), "a\n\n```[rust {1,3}|\nx\n```\n");
    keys(&mut rt, "c");
    assert_eq!(selected(&rt), "a\n\n```c|\nx\n```\n");
    press(&mut rt, Key::Escape);
    assert_eq!(selected(&rt), "a\n\n```rust {1,3}\n|x\n```\n");
}

#[test]
fn a_fence_just_typed_has_the_keys_of_its_line() {
    let types = |before: &str, pressed: &str| {
        let mut rt = open(before);
        keys(&mut rt, pressed);
        rt
    };
    let mut rt = types("|", "```rs⎋");
    assert_eq!(selected(&rt), "```|");
    keys(&mut rt, "c\nx");
    assert_eq!(selected(&rt), "```c\nx|\n```");

    let mut rt = types("|rust\nx", "```⎋");
    assert_eq!(selected(&rt), "```|rust\nx");
    keys(&mut rt, "z⎋");
    assert_eq!(selected(&rt), "```rust|\nx");

    // With one more mark or one less it is another fence.
    let rt = types("|rust\nx", "````js⎋");
    assert_eq!(selected(&rt), "````rust|\nx");
    let mut rt = types("|", "````rs");
    press(&mut rt, Key::Home);
    keys(&mut rt, "⌫⎋");
    assert_eq!(selected(&rt), "```|rs");

    let mut rt = types("a\n\n|", "```rs");
    hit(&mut rt, 'a');
    assert_eq!(page(&rt).ends().range(), ByteRange::new(0, 8));
    keys(&mut rt, "⎋");
    assert_eq!(selected(&rt), "a\n\n```rs|");

    // Backspace takes the fence apart.
    let rt = types("|", "```⌫");
    assert_eq!(selected(&rt), "``|");
    // An undo of the line break brings the same fence back.
    let mut rt = types("|", "```rs\n");
    hit(&mut rt, 'z');
    keys(&mut rt, "⎋");
    assert_eq!(selected(&rt), "```|");
}

#[test]
fn a_fence_right_above_another_block_can_be_the_last_line_of_its_own() {
    for (above, below) in [
        ("a\n\n> ```", "\nb"),
        ("a\n\n> ```", "\r\nb"),
        ("a\n\n- ```", "\n- b"),
        ("a\n\n1.  ```", "\n   ```"),
        ("a\n\n> - ```", "\n> b"),
    ] {
        let source = format!("{above}rs{below}");
        let mut rt = open_at(&source, 0);
        click_tag(&mut rt, 0);
        keys(&mut rt, "js⎋");
        assert_eq!(selected(&rt), format!("{above}rs|{below}"));
        press(&mut rt, Key::Home);
        keys(&mut rt, "⌫");
        let shorter = above.strip_suffix('`').expect("a fence");
        assert_eq!(selected(&rt), format!("{shorter}|rs{below}"));
        // A page that opens left of what follows the fence.
        let rt = open_at(&source, above.len() as u32 - 1);
        assert_eq!(selected(&rt), format!("{above}|rs{below}"));
    }
}

#[test]
fn what_opens_a_tag() {
    let named = "a\n\n```[rust| {1,3}\nx\n```\n";
    assert_eq!(selected(&clicked(LINES)), named);
    // The other presses of a double or triple click are in the field, where the name can be several words.
    for (line, after) in [
        ("rust {1,3}", "[rust| {1,3}"),
        ("c++", "[c++|"),
        ("objective-c", "[objective-c|"),
        (" {1,3}", "| {1,3}"),
    ] {
        let source = |line: &str| format!("a\n\n```{line}\nx\n```\n");
        let mut rt = open_at(&source(line), 0);
        let (x, y) = tag(&rt, 1);
        for _ in 0..3 {
            click_at(&mut rt, x, y);
            assert_eq!(selected(&rt), source(after));
        }
        assert_focused(&rt, line);
        // A later click is one in the field.
        rt.frame(2.0);
        click_at(&mut rt, x, y);
        assert!(page(&rt).ends().range().is_empty());
        assert!(matches!(page(&rt).active.place, Where::Language(_)));
    }
    // A key can close the tag between two clicks that follow each other.
    let mut rt = open(LINES);
    rt.double_click_interval = 60.0;
    click_tag(&mut rt, 0);
    keys(&mut rt, "\n");
    click_tag(&mut rt, 0);
    assert_eq!(selected(&rt), named);
    let mut rt = open(LINES);
    rt.physical_input(PhysicalInput::Modifiers(shift()));
    click_tag(&mut rt, 0);
    assert_eq!(selected(&rt), named);

    let mut rt = open("|");
    rt.paste("a\n\n```rs");
    settle(&mut rt);
    assert_eq!(selected(&rt), "a\n\n```rs|");
    let mut rt = open("> ```rs\n\n|");
    press(&mut rt, Key::Backspace);
    assert_eq!(selected(&rt), "> ```rs|\n\n");

    let mut rt = clicked(LINES);
    keys(&mut rt, "js");
    put_caret(&mut rt, 0);
    hit(&mut rt, 'z');
    assert_eq!(selected(&rt), named);
}

#[test]
fn the_other_keys_move_in_the_field_and_out_of_it() {
    let after = |key: Key| {
        let mut rt = clicked(LINES);
        press(&mut rt, key);
        selected(&rt)
    };
    let with = |line: &str| format!("a\n\n```{line}\nx\n```\n");
    assert_eq!(after(Key::Home), with("|rust {1,3}"));
    assert_eq!(after(Key::End), with("rust {1,3}|"));
    assert_eq!(after(Key::Left), with("|rust {1,3}"));
    assert_eq!(after(Key::Right), with("rust| {1,3}"));
    for (keys, out) in [
        ([Key::End, Key::Right], "a\n\n```rust {1,3}\n|x\n```\n"),
        ([Key::Home, Key::Left], "a|\n\n```rust {1,3}\nx\n```\n"),
        ([Key::Home, Key::Up], "a|\n\n```rust {1,3}\nx\n```\n"),
        ([Key::Home, Key::Down], "a\n\n```rust {1,3}\n|x\n```\n"),
    ] {
        let mut rt = clicked(LINES);
        for key in keys {
            press(&mut rt, key);
        }
        assert_eq!(selected(&rt), out);
    }
    let mut rt = clicked(LINES);
    press_with(&mut rt, Key::Right, shift());
    assert_eq!(selected(&rt), with("[rust |{1,3}"));
    // These do nothing.
    press_with(&mut rt, Key::Tab, shift());
    assert_eq!(selected(&rt), with("[rust |{1,3}"));
    press(&mut rt, Key::Home);
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    for mods in [Mods::default(), shift(), ctrl] {
        press_with(&mut rt, Key::Backspace, mods);
        assert_eq!(selected(&rt), with("|rust {1,3}"));
    }
    press(&mut rt, Key::End);
    press(&mut rt, Key::Delete);
    assert_eq!(selected(&rt), with("rust {1,3}|"));
    // The last line of a block has the caret nowhere else, and Backspace there is as in text.
    let mut rt = clicked("a|\n\n```rs");
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Backspace);
    assert_eq!(selected(&rt), "a\n\n``|rs");
}

#[test]
fn nothing_is_selected_past_the_tag_at_the_top_of_the_page() {
    let mut rt = open_at("```rs {1}\nx\n```\n", 0);
    click_tag(&mut rt, 0);
    press(&mut rt, Key::Home);
    for key in [Key::Left, Key::Up, Key::Home] {
        press_with(&mut rt, key.clone(), shift());
        assert_eq!(selected(&rt), "```|rs {1}\nx\n```\n", "{key:?}");
    }
    press(&mut rt, Key::End);
    for key in [Key::Home, Key::Left, Key::Up] {
        press_with(&mut rt, key.clone(), shift());
        assert_eq!(selected(&rt), "```|rs {1}[\nx\n```\n", "{key:?}");
    }
    // A fence without a line for code has the caret at once.
    let mut rt = open_at("> ```\n```\n```c", 5);
    press_with(&mut rt, Key::Left, shift());
    keys(&mut rt, "a");
    assert_eq!(text(&rt), "> ```a\n```\n```c");
}

#[test]
fn a_drag_selects_in_the_field() {
    let mut rt = clicked(LINES);
    let key = page(&rt).active_key();
    let [x, y, _, height] = rect_of(&rt, &key);
    let y = y + height / 2.0;
    drag(&mut rt, (x + 1.0, y), (x + 200.0, y));
    settle(&mut rt);
    assert_eq!(selected(&rt), "a\n\n```[rust {1,3}|\nx\n```\n");
    keys(&mut rt, "js\n");
    assert_eq!(selected(&rt), "a\n\n```js\n|x\n```\n");
}

#[test]
fn an_item_above_code_has_the_keys() {
    let emptied = || {
        let mut rt = open("- z|\n  ```rust\n  c\n");
        press(&mut rt, Key::Backspace);
        rt
    };
    let mut rt = emptied();
    keys(&mut rt, "`x");
    assert_eq!(selected(&rt), "- `x|\n  ```rust\n  c\n");
    let mut rt = emptied();
    press(&mut rt, Key::Enter);
    assert!(text(&rt).contains("```rust\n"));
    assert!(!matches!(page(&rt).active.place, Where::Piece(_)));
    let mut rt = emptied();
    hit(&mut rt, 'a');
    assert!(page(&rt).selected.is_some());
    // From there, an arrow opens the tag.
    let mut rt = emptied();
    press(&mut rt, Key::Right);
    keys(&mut rt, "`b⎋");
    assert_eq!(selected(&rt), "- \n  ```rust\n  |c\n");
}

#[test]
fn where_a_page_opens() {
    let rust = "```rust\nx\n```";
    for (source, caret, after) in [
        (rust, 0, "```rust\n|x\n```"),
        (rust, 2, "```rust\n|x\n```"),
        (rust, 3, "```|rust\nx\n```"),
        (rust, 7, "```rust|\nx\n```"),
        ("-\n  ```\n  x", 0, "-\n  ```\n  |x"),
        ("> ```\r\n> x", 0, "> ```\r\n> |x"),
        ("```rs", 0, "```|rs"),
        ("\n\n```rs\nx", 0, "|\n\n```rs\nx"),
    ] {
        let rt = open_at(source, caret);
        assert_eq!(shown(&rt), after, "{source:?} at {caret}");
    }
    // What is selected stays.
    let mut rt = open_at("ab", 0);
    rt.update(|s, _| {
        let doc = s.doc.as_mut().expect("the document");
        *doc = crate::document::Document::from_text(rust, false);
        doc.set_selection(0, 9);
        s.open_page();
    });
    settle(&mut rt);
    assert_eq!(page(&rt).ends().range().end, 9);
    assert!(!page(&rt).ends().range().is_empty());
}

#[test]
fn a_reload_and_an_undo_of_source_edit_open_no_tag() {
    let mut rt = open("|abc\n");
    rt.update(|s, _| {
        s.reload_shown(Loaded {
            text: "```rust\nx\n```\n".into(),
            has_bom: false,
            items: Vec::new(),
        });
    });
    settle(&mut rt);
    assert_eq!(shown(&rt), "```rust\n|x\n```\n");

    let mut rt = open("|```rust\nx\n```\n");
    rt.update(|s, tx| crate::show_mode(s, tx, Mode::Source));
    settle(&mut rt);
    rt.update(|s, _| {
        let doc = s.doc.as_mut().expect("the document");
        doc.set_caret(0);
        doc.edit.insert("b");
        doc.record(StepKind::Typing);
    });
    rt.update(|s, tx| crate::show_mode(s, tx, Mode::Edit));
    settle(&mut rt);
    hit(&mut rt, 'z');
    assert_eq!(shown(&rt), "```rust\n|x\n```\n");
}

#[test]
fn a_selection_up_to_an_empty_block_leaves_it() {
    let mut rt = open_at("```rust\nx\n```\n\n```\n```\n", 0);
    assert_eq!(page(&rt).caret(), 8);
    select(&mut rt, 8, 15);
    press(&mut rt, Key::Delete);
    assert!(text(&rt).ends_with("```\n```\n"), "{:?}", text(&rt));
}

pub(super) fn paste(rt: &mut Runtime<State>, pasted: &str) {
    rt.paste(pasted);
    settle(rt);
}

#[test]
fn a_paste_of_lines_gives_its_first() {
    for ending in ["\n", "\r\n", "\r"] {
        let mut rt = clicked(LINES);
        paste(&mut rt, &format!("js{ending}x"));
        assert_eq!(selected(&rt), "a\n\n```js| {1,3}\nx\n```\n");
        let mut rt = clicked(LINES);
        paste(&mut rt, &format!("{ending}x"));
        assert_eq!(selected(&rt), "a\n\n```[rust| {1,3}\nx\n```\n");
    }
    let mut rt = open("|");
    keys(&mut rt, "```");
    paste(&mut rt, "js\nx");
    assert_eq!(selected(&rt), "```js\nx|");
}

#[test]
fn a_selection_that_leaves_the_tag_has_the_keys_of_text() {
    let across = || {
        let mut rt = clicked("a|\n\n```rust\nx\n```\n\nb\n");
        keys(&mut rt, "js");
        for _ in 0..3 {
            press_with(&mut rt, Key::Down, shift());
        }
        assert!(page(&rt).selected.is_some());
        rt
    };
    let mut rt = across();
    let before = text(&rt).to_owned();
    press(&mut rt, Key::Escape);
    assert_eq!(text(&rt), before, "it only ends the selection");
    assert!(page(&rt).ends().range().is_empty());
    let mut rt = across();
    hit(&mut rt, 'a');
    assert_eq!(page(&rt).ends().range().start, 0);
    let mut rt = across();
    press(&mut rt, Key::Tab);
    assert_eq!(text(&rt), before);
    let mut rt = across();
    press(&mut rt, Key::Enter);
    assert_ne!(text(&rt), before);
    // All that is pasted over it is written.
    let mut rt = across();
    paste(&mut rt, "c\nd");
    assert!(text(&rt).contains('d'), "{:?}", text(&rt));
}

#[test]
fn an_input_method_in_the_tag() {
    let compose = |rt: &mut Runtime<State>, text: &str, is_done: bool| {
        let end = text.len();
        rt.ime(Ime::Preedit(text.into(), Some((end, end)), Vec::new()));
        settle(rt);
        if is_done {
            rt.ime(Ime::Commit(text.into()));
            settle(rt);
        }
    };
    let mut rt = clicked(LINES);
    compose(&mut rt, "日本", true);
    assert_eq!(selected(&rt), "a\n\n```日本| {1,3}\nx\n```\n");
    compose(&mut rt, "`", true);
    assert_eq!(selected(&rt), "a\n\n```日本| {1,3}\nx\n```\n");
    compose(&mut rt, "js", false);
    press(&mut rt, Key::Escape);
    assert!(matches!(page(&rt).active.place, Where::Language(_)));
    assert!(text(&rt).contains("```日本 {1,3}\n"));
}

#[test]
fn saving_and_other_modes_keep_what_was_typed() {
    let (file, _) = files("tag", b"a\n\n```rust {1}\nx\n```\n");
    let mut rt = editing(&file);
    click_tag(&mut rt, 0);
    keys(&mut rt, "js");
    save(&mut rt);
    let saved = std::fs::read_to_string(&file).expect("the file reads");
    assert_eq!(saved, "a\n\n```js {1}\nx\n```\n");
    assert_eq!(selected(&rt), "a\n\n```js| {1}\nx\n```\n");
    for mode in [Mode::Source, Mode::Read] {
        let mut rt = clicked(LINES);
        keys(&mut rt, "js");
        rt.update(move |s, tx| crate::show_mode(s, tx, mode));
        settle(&mut rt);
        assert_eq!(text(&rt), "a\n\n```js {1,3}\nx\n```\n");
    }
    // The undo button is outside of the page.
    let mut rt = clicked(LINES);
    keys(&mut rt, "js");
    click(&mut rt, "undo");
    settle(&mut rt);
    assert_eq!(selected(&rt), "a\n\n```[rust| {1,3}\nx\n```\n");
}

#[test]
fn escape_brings_the_name_back_below_a_formula() {
    for before in [
        "|$x$\n```rs\ncode\n```\n",
        "|$x$\r\n```rs\r\ncode\r\n```\r\n",
    ] {
        let mut rt = clicked(before);
        rt.key(crate::edit_tests::typed("z"));
        settle(&mut rt);
        assert_ne!(text(&rt), before.replace('|', ""));
        press(&mut rt, Key::Escape);
        assert_eq!(text(&rt), before.replace('|', ""));
    }
}
