use std::fs;
use std::path::{Path, PathBuf};

use rune::a11y::{Action, ActionData};
use rune::rune_a11y::TextEdit;
use rune::{Ime, Key, KeyEvent, KeyPlatform, Mods, QuitResponse, Runtime};

use crate::dialog::{Dialog, Next, Prompt};
use crate::document::Document;
use crate::files::Loaded;
use crate::mode::Mode;
use crate::page::Where;
use crate::page::code::tests::{on, with_clipboard};
use crate::page::selected::Selected;
use crate::page::tests::{
    assert_focused, click_at, click_box, field_rect, open, open_at, page, put_caret, shown, text,
};
use crate::tests::helpers::{asked_change, env, primary, settle};
use crate::{State, edits, io, quit_request, show_mode, startup, view};

fn key(rt: &mut Runtime<State>, key: Key) {
    let mods = Mods::default();
    rt.key(KeyEvent { key, mods });
    settle(rt);
}

/// Types each character as a key, and checks that there is a field to type in after each.
fn types(rt: &mut Runtime<State>, new: &str) {
    for character in new.chars() {
        key(rt, Key::Text(character.to_string()));
        assert_focused(rt, new);
    }
}

fn typed(before: &str, new: &str, after: &str) {
    let mut rt = open(before);
    types(&mut rt, new);
    assert_eq!(shown(&rt), after, "{new:?} in {before:?}");
}

fn compose(rt: &mut Runtime<State>, text: &str) {
    let end = text.len();
    rt.ime(Ime::Preedit(text.into(), Some((end, end)), Vec::new()));
    settle(rt);
}

fn commit(rt: &mut Runtime<State>, text: &str) {
    rt.ime(Ime::Commit(text.into()));
    settle(rt);
}

/// Selects bytes of the text in the field with the caret.
fn select(rt: &mut Runtime<State>, from: usize, to: usize) {
    rt.update(move |s, _| {
        let page = s.page.as_mut().expect("the page");
        page.active.edit.set_selection(from, to);
    });
    settle(rt);
}

/// Selects as the mouse does, from one place in the document to another.
fn select_in_page(rt: &mut Runtime<State>, anchor: u32, caret: u32) {
    rt.update(move |s, _| {
        s.on_page(|page, doc| page.select(doc.text(), Selected { anchor, caret }));
    });
    settle(rt);
}

#[test]
fn typing_changes_only_its_bytes() {
    typed("# a|b\r\n\r\nc\n", "x", "# ax|b\r\n\r\nc\n");
    typed("- a\r\n  - b|\r\nc", "x", "- a\r\n  - bx|\r\nc");
    typed("> a\r\n> |b\r\n", "x", "> a\r\n> x|b\r\n");
    typed(
        "```\r\na|\r\n\r\nb\r\n```\r\n",
        "x",
        "```\r\nax|\r\n\r\nb\r\n```\r\n",
    );
    typed("one\r\ntw|o\nthree\rfour", "x", "one\r\ntwx|o\nthree\rfour");
    typed("a\n\n\n|\n\n\nb", "xy", "a\n\n\nxy|\n\n\nb");
}

#[test]
fn typing_at_the_end_of_a_line_of_code_with_crlf_is_kept() {
    for (before, after) in [
        (
            "```\r\na|b\r\ncd\r\n```\r\n",
            "```\r\nabx|\r\ncd\r\n```\r\n",
        ),
        ("    a|b\r\n    cd\r\n", "    abx|\r\n    cd\r\n"),
        ("<p>|a\r\nb\r\n", "<p>ax|\r\nb\r\n"),
        (
            "- ```\r\n  a\r\n|\r\n  b\r\n  ```",
            "- ```\r\n  a\r\n  x|\r\n  b\r\n  ```",
        ),
    ] {
        // On a Mac, End goes to the end of the whole text.
        let command = Mods {
            cmd: true,
            ..Mods::default()
        };
        for (platform, key, mods) in [
            (KeyPlatform::Windows, Key::End, Mods::default()),
            (KeyPlatform::Mac, Key::Right, command),
        ] {
            let mut rt = open(before);
            rt.set_key_platform(platform);
            rt.key(KeyEvent { key, mods });
            settle(&mut rt);
            types(&mut rt, "x");
            assert_eq!(shown(&rt), after, "{platform:?}");
        }
    }
    let mut rt = open("```\r\na\r\n|cd\r\n```");
    for (pressed, after) in [
        (Key::Left, "```\r\na|\r\ncd\r\n```"),
        (Key::Delete, "```\r\na|cd\r\n```"),
    ] {
        key(&mut rt, pressed);
        assert_eq!(shown(&rt), after);
    }
}

#[test]
fn a_bom_stays_through_typing_and_saving() {
    let (file, _) = files("bom", b"\xef\xbb\xbfa\r\n");
    let mut rt = editing(&file);
    types(&mut rt, "x");
    save(&mut rt);
    assert_eq!(fs::read(&file).expect("reads"), b"\xef\xbb\xbfxa\r\n");
}

#[test]
fn typing_markdown_formats_it() {
    typed("|", "**a**", "**a**|");
    typed("|", "**a** b", "**a** b|");
    typed("|", "***b***", "***b***|");
    typed("|", "# a", "# a|");
    typed("|", "- a", "- a|");
    typed("|", "1. a", "1. a|");
    typed("|", "> a", "> a|");
    typed("|", "---", "---|");
    typed("|", "![x](u) y", "![x](u) y|");
    typed("|", "```rust", "```rust|");
    typed("```\na\n|", "```", "```\na\n```|");
    typed("|", "`a` [b](c) d", "`a` [b](c) d|");
    typed("|", "a & b &amp; c", "a & b &amp; c|");
    let mut rt = open("|");
    types(&mut rt, "**a**");
    let field = &page(&rt).active.field;
    assert_eq!(field.hidden.len(), 2, "the marks are hidden");
}

#[test]
fn typing_next_to_hidden_marks_goes_where_the_caret_was() {
    typed("a **b**| c", "x", "a **bx|** c");
    typed("a |**b** c", "x", "a x|**b** c");
    typed("a [b](u)| c", "x", "a [b](u)x| c");
}

#[test]
fn a_space_after_bold_then_a_letter_stays_bold() {
    typed("**a|**", " ", "**a** |");
    typed("**a|**", " b", "**a b|**");
    let mut rt = open("**a|**");
    types(&mut rt, " ");
    key(&mut rt, Key::Left);
    key(&mut rt, Key::Right);
    types(&mut rt, "b");
    assert_eq!(shown(&rt), "**a** b|", "a move of the caret forgets it");
}

#[test]
fn text_below_a_block_without_a_field_is_a_paragraph() {
    for block in ["---", "![a](u)"] {
        let source = format!("{block}\n\nb\n");
        let mut rt = open_at(&source, 0);
        assert_eq!(page(&rt).active.place, Where::Below(0), "{block:?}");
        types(&mut rt, "xy");
        assert_eq!(shown(&rt), format!("{block}\n\nxy|\n\nb\n"));
    }
    let mut rt = open("|a\n\n---\n");
    click_at(&mut rt, 500.0, 1200.0);
    types(&mut rt, "x");
    assert_eq!(shown(&rt), "a\n\n---\n\nx|");
}

#[test]
fn keys_typed_while_a_block_changes_kind_are_not_lost() {
    let mut rt = open("|");
    for character in "1. ab # c".chars() {
        let mods = Mods::default();
        let key = Key::Text(character.to_string());
        rt.key(KeyEvent { key, mods });
    }
    settle(&mut rt);
    assert_eq!(shown(&rt), "1. ab # c|");
}

#[test]
fn deleting_takes_what_shows() {
    let deleted = |before: &str, pressed: Key, after: &str| {
        let mut rt = open(before);
        key(&mut rt, pressed);
        assert_eq!(shown(&rt), after, "in {before:?}");
        assert_focused(&rt, after);
    };
    deleted("ab|c", Key::Backspace, "a|c");
    deleted("a|bc", Key::Delete, "a|c");
    deleted("a **bc**|", Key::Backspace, "a **b|**");
    deleted("a &amp;| b", Key::Backspace, "a | b");
    deleted("a\\*|", Key::Backspace, "a|");
    deleted("a\r\nb|", Key::Backspace, "a|");
    deleted("a👍🏽|", Key::Backspace, "a|");
}

#[test]
fn a_letter_typed_over_itself_and_a_hidden_mark_stays() {
    let mut rt = open("|a`b`");
    select_in_page(&mut rt, 0, 2);
    types(&mut rt, "a");
    assert_eq!(shown(&rt), "a|`b`");
}

#[test]
fn cut_of_a_hidden_mark_takes_no_letter() {
    let mut rt = open("|*ab*");
    select_in_page(&mut rt, 4, 3);
    rt.key(primary('x'));
    settle(&mut rt);
    assert_eq!(text(&rt), "*ab*");
}

#[test]
fn a_composition_is_one_change() {
    for (before, after) in [
        ("a\r\n\r\n|b\r\n", "a\r\n\r\n日本|b\r\n"),
        ("a\n\n|\n\nb", "a\n\n日本|\n\nb"),
        ("|", "日本|"),
        ("**a|** b", "**a日本|** b"),
    ] {
        let mut rt = open(before);
        let source = text(&rt).to_owned();
        let revision = page(&rt).revision;
        compose(&mut rt, "に");
        compose(&mut rt, "にほ");
        assert_eq!(text(&rt), source, "nothing is written yet");
        assert_eq!(page(&rt).revision, revision);
        assert!(rt.state.is_composing());
        commit(&mut rt, "日本");
        assert_eq!(shown(&rt), after);
        assert_focused(&rt, after);
    }
}

#[test]
fn a_mode_change_commits_a_composition_first() {
    let mut rt = open("a|\n");
    compose(&mut rt, "に");
    rt.update(|s, tx| s.when_written(tx, |s, tx| show_mode(s, tx, Mode::Source)));
    settle(&mut rt);
    assert_eq!(rt.state.mode, Mode::Source);
    assert_eq!(text(&rt), "aに\n");
}

#[test]
fn a_click_elsewhere_lands_where_it_was_aimed() {
    let mut rt = open("a|\n\nword\n");
    compose(&mut rt, "にほ");
    let rect = field_rect(&rt, 1);
    click_at(&mut rt, rect[0] + 1.0, rect[1] + 5.0);
    assert_eq!(shown(&rt), "aにほ\n\n|word\n");
    assert_focused(&rt, "in the other block");
    types(&mut rt, "x");
    assert_eq!(shown(&rt), "aにほ\n\nx|word\n");
}

#[test]
fn a_zoom_during_a_composition_loses_nothing() {
    let mut rt = open("a|\n\nb");
    compose(&mut rt, "に");
    rt.update(|s, tx| crate::zoom::zoom(s, tx, 2.0));
    settle(&mut rt);
    assert_eq!(shown(&rt), "aに|\n\nb");
    assert_focused(&rt, "after the zoom");
    types(&mut rt, "x");
    assert_eq!(shown(&rt), "aにx|\n\nb");
}

#[test]
fn copy_gives_the_source() {
    for (source, piece, from, to, copied) in [
        ("**a** b", 0, 2, 3, "**a**"),
        ("**abc**", 0, 3, 4, "b"),
        ("**ab** c", 0, 3, 8, "**b** c"),
        ("a **bc**", 0, 0, 5, "a **b**"),
        ("[a](u) b", 0, 1, 2, "[a](u)"),
        ("***a***", 0, 3, 4, "***a***"),
        ("> a\n> b", 0, 0, 5, "a\nb"),
        ("a &amp; b", 0, 2, 7, "&amp;"),
        ("- ```\n  a\n  b\n  ```", 0, 0, 7, "a\nb"),
    ] {
        let mut rt = open(&format!("|{source}"));
        let board = rune::clipboard::memory();
        rt.use_clipboard(&board);
        let start = page(&rt).split.pieces[piece].content.start;
        put_caret(&mut rt, start);
        select(&mut rt, from, to);
        rt.key(primary('c'));
        settle(&mut rt);
        assert_eq!(board.text().as_deref().map(String::as_str), Some(copied));
        assert_eq!(text(&rt), source, "copying changes nothing");
    }
}

#[test]
fn cut_takes_what_it_copies() {
    let mut rt = open("|x **a** b");
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    select(&mut rt, 4, 5);
    rt.key(primary('x'));
    settle(&mut rt);
    assert_eq!(board.text().as_deref().map(String::as_str), Some("**a**"));
    assert!(!text(&rt).contains(['*', 'a']), "{:?}", shown(&rt));
}

#[test]
fn paste_takes_the_documents_line_breaks() {
    let mut rt = open("a|\r\n");
    rt.paste("x\ny");
    settle(&mut rt);
    assert_eq!(shown(&rt), "ax\r\ny|\r\n");
    let mut rt = open("> a|\r\n");
    rt.paste("x\n\ny");
    settle(&mut rt);
    assert_eq!(shown(&rt), "> ax\r\n>\r\n> y|\r\n");
    let mut rt = open("|abc");
    select(&mut rt, 1, 2);
    rt.paste("**x**");
    settle(&mut rt);
    assert_eq!(shown(&rt), "a**x**|c");
    assert_focused(&rt, "after pasting");
}

#[test]
fn text_dragged_in_a_field_stays() {
    let mut rt = open("|word and more words\n");
    select(&mut rt, 0, 4);
    let [x, y, ..] = field_rect(&rt, 0);
    crate::tests::helpers::drag(&mut rt, (x + 10.0, y + 9.0), (x + 90.0, y + 9.0));
    settle(&mut rt);
    assert_eq!(text(&rt), "word and more words\n");
}

#[test]
fn text_set_by_an_assistive_tool_is_one_change() {
    let mut rt = open("a\r\n\r\n**b|** c\r\n");
    let key = page(&rt).active_key();
    let data = Some(ActionData::Value("x".into()));
    assert!(rt.accessibility_action(&key, Action::ReplaceSelectedText, data));
    settle(&mut rt);
    assert_eq!(shown(&rt), "a\r\n\r\n**bx|** c\r\n");
}

/// Only what was asked for goes, and nothing else that is selected.
#[test]
fn a_tool_cuts_and_copies_a_part_while_blocks_are_selected() {
    for (markdown, edit, after, copied) in [
        (
            "one\n\ntw|o\n\nthree\n",
            TextEdit::Cut(0, 2),
            "one\n\no\n\nthree\n",
            "tw",
        ),
        (
            "abcdef|gh\n\nb\n",
            TextEdit::Cut(4, 5),
            "abcdfgh\n\nb\n",
            "e",
        ),
        (
            "one\n\ntw|o\n\nthree\n",
            TextEdit::Copy(0, 2),
            "one\n\ntwo\n\nthree\n",
            "tw",
        ),
    ] {
        let mut rt = open(markdown);
        let board = with_clipboard(&mut rt);
        while page(&rt).selected.is_none() {
            rt.key(primary('a'));
            settle(&mut rt);
        }
        let (key, data) = (page(&rt).active_key(), ActionData::Edit(edit));
        assert!(rt.accessibility_action(&key, Action::ReplaceSelectedText, Some(data)));
        settle(&mut rt);
        assert_eq!((text(&rt), &*on(&board)), (after, copied));
    }
}

/// The place counts, and what is selected in other blocks stays.
#[test]
fn a_tool_puts_text_at_a_place_while_blocks_are_selected() {
    for (edit, after) in [
        (TextEdit::Insert(1, "X".into()), "one\n\ntXwo\n\nthree\n"),
        (TextEdit::Delete(0, 2), "one\n\no\n\nthree\n"),
        // What stands in for the selection is not at a place.
        (TextEdit::Replace("X".into()), "X\n"),
    ] {
        let mut rt = open("one\n\ntw|o\n\nthree\n");
        while page(&rt).selected.is_none() {
            rt.key(primary('a'));
            settle(&mut rt);
        }
        let (key, data) = (page(&rt).active_key(), ActionData::Edit(edit));
        assert!(rt.accessibility_action(&key, Action::ReplaceSelectedText, Some(data)));
        settle(&mut rt);
        assert_eq!(text(&rt), after);
        rt.key(primary('z'));
        settle(&mut rt);
        assert_eq!(text(&rt), "one\n\ntwo\n\nthree\n");
    }
}

/// Two files in a folder of their own, the first with these bytes.
pub(in crate::page) fn files(name: &str, bytes: &[u8]) -> (PathBuf, PathBuf) {
    let dir = crate::tests::folder::test_folder(name);
    let (a, b) = (dir.join("a.md"), dir.join("b.md"));
    fs::write(&a, bytes).expect("writes");
    fs::write(&b, "other\n").expect("writes");
    (
        nagira_core::open_files::resolve(&a),
        nagira_core::open_files::resolve(&b),
    )
}

/// `file` in Edit mode, with the work of the file worker held back.
pub(in crate::page) fn editing(file: &Path) -> Runtime<State> {
    let mut s = startup(Some(file), None, None);
    s.mode = Mode::Edit;
    s.open_page();
    let mut rt = Runtime::new(s, view, (900.0, 700.0), env());
    io::hold(&mut rt.state);
    settle(&mut rt);
    rt
}

fn run_jobs(rt: &mut Runtime<State>) {
    for _ in 0..3 {
        rt.update(io::run_held);
        settle(rt);
    }
}

pub(in crate::page) fn save(rt: &mut Runtime<State>) {
    rt.key(primary('s'));
    rt.update(edits::save);
    settle(rt);
    run_jobs(rt);
}

/// `file` with `に` being composed at its start.
fn composing(file: &Path) -> Runtime<State> {
    let mut rt = editing(file);
    compose(&mut rt, "に");
    rt
}

#[test]
fn saving_commits_a_composition_first() {
    let (file, _) = files("save", b"a\n");
    let mut rt = composing(&file);
    save(&mut rt);
    assert_eq!(fs::read_to_string(&file).expect("reads"), "にa\n");
    assert_eq!(shown(&rt), "に|a\n");
    assert_focused(&rt, "after the save");
}

#[test]
fn opening_another_file_commits_a_composition_first() {
    let (file, other) = files("open", b"a\n");
    let mut rt = composing(&file);
    let next = Next::Open(other);
    let asked = Dialog::Prompt(Prompt::Unsaved(next.clone()));
    rt.update(move |s, tx| edits::leave_or_run(s, tx, next));
    settle(&mut rt);
    assert_eq!(text(&rt), "にa\n");
    assert_eq!(rt.state.dialog, Some(asked));
}

#[test]
fn closing_the_window_commits_a_composition_first() {
    let (file, _) = files("quit", b"a\n");
    let mut rt = composing(&file);
    let mut response = QuitResponse::Quit;
    rt.update(|s, tx| response = quit_request(s, tx));
    assert_eq!(response, QuitResponse::Defer);
    settle(&mut rt);
    assert_eq!(text(&rt), "にa\n");
    assert_eq!(
        rt.state.dialog,
        Some(Dialog::Prompt(Prompt::Unsaved(Next::Quit)))
    );
}

fn disk(rt: &mut Runtime<State>, file: &Path, text: &str) {
    let loaded = Loaded {
        text: text.to_owned(),
        has_bom: false,
        items: Vec::new(),
    };
    let done = io::look_with(file, loaded);
    rt.update(|s, tx| io::arrive(s, tx, done));
    settle(rt);
}

#[test]
fn a_reload_from_disk_keeps_the_caret_near() {
    let (file, _) = files("reload", b"one\n\ntwo\n");
    let mut rt = editing(&file);
    put_caret(&mut rt, 6);
    disk(&mut rt, &file, "one\n\ntwo\n\nthree\n");
    assert_eq!(shown(&rt), "one\n\nt|wo\n\nthree\n");
    assert_focused(&rt, "after the reload");
}

#[test]
fn a_change_on_disk_during_a_composition_loses_nothing() {
    let (file, _) = files("changed", b"a\n");
    let mut rt = composing(&file);
    disk(&mut rt, &file, "b\n");
    assert_eq!(text(&rt), "にa\n");
    assert_eq!(asked_change(&rt.state), Ok(None));
    assert!(rt.state.doc.as_ref().is_some_and(Document::is_dirty));
}

#[test]
fn text_below_an_image_in_an_item_stays_in_the_item() {
    for (source, after) in [
        ("- ![x](u)", "- ![x](u)\n\n  bc|"),
        ("- [ ] ![x](u)\n- d", "- [ ] ![x](u)\n\n  bc|\n\n- d"),
        ("1. ![x](u)\n", "1. ![x](u)\n\n   bc|\n"),
        ("> ![x](u)", "> ![x](u)\n>\n> bc|"),
    ] {
        let mut rt = open_at(source, source.find('!').expect("an image") as u32);
        assert_eq!(page(&rt).active.place, Where::Below(0), "{source:?}");
        types(&mut rt, "bc");
        assert_eq!(shown(&rt), after, "{source:?}");
    }
}

#[test]
fn checking_a_box_leaves_the_caret_below_a_block() {
    for (block, is_last) in [
        ("---", false),
        ("![a](u)", false),
        ("---", true),
        ("<p>", true),
    ] {
        let source = format!("- [ ] a\n\n{block}{}", if is_last { "" } else { "\n\nb" });
        let mut rt = open_at(&source, 9);
        if is_last {
            click_at(&mut rt, 500.0, 1200.0);
            assert_eq!(page(&rt).active.place, Where::End);
        }
        let place = page(&rt).active.place;
        click_box(&mut rt, 0);
        assert_eq!(page(&rt).active.place, place, "{block:?}");
        types(&mut rt, "x");
        let after = if is_last { "" } else { "\n\nb" };
        assert_eq!(shown(&rt), format!("- [x] a\n\n{block}\n\nx|{after}"));
    }
}

#[test]
fn enter_after_a_lone_carriage_return_works_again_and_again() {
    let mut rt = open("```\na\r|b\nc\nd\n```");
    key(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), "```\na\r\r\n|b\nc\nd\n```");
    key(&mut rt, Key::Enter);
    assert_eq!(shown(&rt), "```\na\r\r\n\n|b\nc\nd\n```");
}

#[test]
fn a_report_of_the_apps_own_save_leaves_a_composition() {
    let (file, other) = files("own", b"a\n");
    let mut rt = composing(&file);
    disk(&mut rt, &file, "a\n");
    assert!(rt.state.is_composing(), "the file has not changed");
    disk(&mut rt, &other, "c\n");
    assert!(rt.state.is_composing(), "another file has");
    fs::remove_file(&file).expect("it goes");
    rt.update(|s, tx| io::arrive(s, tx, io::look(&file)));
    settle(&mut rt);
    assert!(
        rt.state.is_composing(),
        "a file that is gone changes no text"
    );
    commit(&mut rt, "に");
    assert_eq!(text(&rt), "にa\n");
}

#[test]
fn an_image_is_deleted_whole() {
    let (back, forward) = (Key::Backspace, Key::Delete);
    for (source, caret, gone, after) in [
        ("a![d](y)b", 8, &back, "a|b"),
        ("a![d](y)b", 1, &forward, "a|b"),
        ("# a ![d](y) b", 11, &back, "# a | b"),
        ("a **c![d](y)** b", 14, &back, "a **c|** b"),
        ("a![d](y)![e](z)b", 15, &back, "a![d](y)|b"),
    ] {
        let mut rt = open_at(source, caret);
        key(&mut rt, gone.clone());
        assert_eq!(shown(&rt), after, "{gone:?} in {source:?}");
    }
    for gone in [back, forward] {
        let mut rt = open_at("a![d](y)b", 0);
        select(&mut rt, 1, 8);
        key(&mut rt, gone);
        assert_eq!(shown(&rt), "a|b");
    }
}

#[test]
fn text_typed_again_at_the_start_of_an_item_stays_there() {
    for (before, after) in [
        ("- a|\n  ===\n  b", "- x|\n\n  b"),
        ("- a|\n  ===\n  # b", "- x|\n\n  # b"),
        (
            "- a|\n  ===\n  ```\n  b\n  ```",
            "- x|\n\n  ```\n  b\n  ```",
        ),
        ("- a|\n  ```\n  b\n  ```", "- x|\n  ```\n  b\n  ```"),
        ("- a|\n  - b", "- x|\n  - b"),
        ("- a|\n  ***\n", "- x|\n  ***\n"),
        ("1. > **a|**\n   > # b", "1. > **x|**\n   > # b"),
        ("- a|\n- b", "- x|\n- b"),
        ("- > a|\n  >\n  > b", "- > x|\n  >\n  > b"),
        ("- > a|\n  > ===\n  >\n  > b", "- > x|\n  >\n  > b"),
        ("> ```\na|\n> ```", "> ```\n\nx|\n\n> ```"),
        ("-\n  a|", "-\n  x|"),
        ("-\n  a| ", "-\n  x|"),
        ("> -\n>   a|\n>\n>   b", "> -\n>   x|\n>\n>   b"),
        ("-\n  a|\n  ===\n  b", "-\n  x|\n\n  b"),
    ] {
        let mut rt = open(before);
        key(&mut rt, Key::Backspace);
        types(&mut rt, "x");
        assert_eq!(shown(&rt), after, "{before:?}");
    }
}

#[test]
fn text_below_html_that_is_open_goes_on_in_it() {
    for source in [
        "<!-- a\nb",
        "<pre>\nb\n",
        "<SCRIPT>\nb",
        "<?a",
        "<![CDATA[ a",
    ] {
        let mut rt = open_at(source, 0);
        click_at(&mut rt, 500.0, 1200.0);
        assert_eq!(page(&rt).active.place, Where::Piece(0), "{source:?}");
    }
    for source in ["<!-- a -->", "<pre>\nb</pre>\n", "<div>\nb", "<p", "<?a?>"] {
        let mut rt = open_at(source, 0);
        click_at(&mut rt, 500.0, 1200.0);
        types(&mut rt, "x");
        let source = source.trim_end();
        assert_eq!(shown(&rt), format!("{source}\n\nx|"));
    }
}

#[test]
fn text_below_long_or_nested_open_html_goes_where_it_can() {
    let long = format!("<pre>\n{}b", "a\n".repeat(80));
    let mut rt = open_at(&long, 0);
    rt.update(|s, _| {
        s.on_page(|page, doc| page.set_caret_at_end(doc.text()));
    });
    settle(&mut rt);
    types(&mut rt, "x");
    assert_eq!(shown(&rt), format!("{long}x|"));
    for source in ["> <!-- a", "- <pre>\n  a"] {
        for enter in [false, true] {
            let mut rt = open_at(source, 0);
            click_at(&mut rt, 500.0, 1200.0);
            assert_eq!(page(&rt).active.place, Where::End, "{source:?}");
            if enter {
                key(&mut rt, Key::Enter);
            }
            types(&mut rt, "x");
            assert_eq!(shown(&rt), format!("{source}\n\nx|"));
        }
    }
}
