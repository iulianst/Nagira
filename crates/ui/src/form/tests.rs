use rune::{Key, KeyEvent, Mods, Runtime};

use super::*;
use crate::dialog::{Next, Prompt};
use crate::edit_tests::{enter, hit, typed};
use crate::files::Loaded;
use crate::page::tests::{assert_focused, open, open_at, shown, text};
use crate::tests::helpers::{click, has_text, primary, settle};

fn key(rt: &mut Runtime<State>, key: Key, shift: bool) {
    let mods = Mods {
        shift,
        ..Mods::default()
    };
    hit(rt, KeyEvent { key, mods });
    settle(rt);
}

fn write(rt: &mut Runtime<State>, text: &str) {
    for letter in text.chars() {
        hit(rt, typed(&letter.to_string()));
    }
    settle(rt);
}

/// The page of `text` with the form of `command`.
fn open_form(text: &str, command: Command) -> Runtime<State> {
    let mut rt = open(text);
    rt.update(move |s: &mut State, tx| command.run(s, tx));
    settle(&mut rt);
    rt
}

fn form(rt: &Runtime<State>) -> &Form {
    match &rt.state.dialog {
        Some(Dialog::Form(form)) => form,
        other => panic!("no form but {other:?}"),
    }
}

fn values(rt: &Runtime<State>) -> Vec<&str> {
    let fields = form(rt).fields.iter();
    fields.map(|input| input.edit.text.as_ref()).collect()
}

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements()
        .iter()
        .find(|e| e.focused)?
        .key
        .as_deref()
        .map(str::to_owned)
}

#[test]
fn a_word_becomes_a_link() {
    let mut rt = open_form("one tw|o\n", Command::Link);
    assert_eq!(values(&rt), ["two", ""]);
    assert_eq!(focused(&rt).as_deref(), Some("form-field-1"));
    write(&mut rt, "a.b");
    hit(&mut rt, enter());
    settle(&mut rt);
    assert_eq!(rt.state.dialog, None);
    assert_eq!(shown(&rt), "one [two|](a.b)\n");
    assert_focused(&rt, "after the form");
    hit(&mut rt, primary('z'));
    settle(&mut rt);
    assert_eq!(shown(&rt), "one tw|o\n");
}

#[test]
fn a_link_is_put_in_where_there_is_no_word() {
    for (before, after) in [
        ("a |\n", "a [x|](u)\n"),
        ("|", "[x|](u)"),
        ("a\n\n|\n\nb\n", "a\n\n[x|](u)\n\nb\n"),
        ("```\na\n```\n\n|", "```\na\n```\n\n[x|](u)"),
    ] {
        let mut rt = open_form(before, Command::Link);
        assert_eq!(focused(&rt).as_deref(), Some("form-field-0"));
        write(&mut rt, "x");
        key(&mut rt, Key::Tab, false);
        write(&mut rt, "u");
        click(&mut rt, "form-apply");
        settle(&mut rt);
        assert_eq!(shown(&rt), after, "{before:?}");
    }
}

#[test]
fn a_link_after_enter_and_below_a_table() {
    let mut rt = open("a|\n");
    key(&mut rt, Key::Enter, false);
    rt.update(|s: &mut State, tx| Command::Link.run(s, tx));
    settle(&mut rt);
    write(&mut rt, "x");
    key(&mut rt, Key::Tab, false);
    write(&mut rt, "u");
    key(&mut rt, Key::Enter, false);
    assert_eq!(shown(&rt), "a\n\n[x|](u)\n");

    let table = "| a |\n|---|\n";
    let mut rt = open_at(table, table.len() as u32);
    rt.update(|s: &mut State, tx| Command::Link.run(s, tx));
    settle(&mut rt);
    write(&mut rt, "x");
    key(&mut rt, Key::Tab, false);
    write(&mut rt, "u");
    key(&mut rt, Key::Enter, false);
    assert_eq!(shown(&rt), format!("{table}\n[x|](u)"));
}

#[test]
fn an_empty_address_takes_the_link_off() {
    let mut rt = open_form("[on|e](u \"t\") two\n", Command::Link);
    assert_eq!(values(&rt), ["one", "u"]);
    key(&mut rt, Key::Backspace, false);
    key(&mut rt, Key::Enter, false);
    assert_eq!(shown(&rt), "one| two\n");
}

#[test]
fn a_form_left_as_it_is_changes_nothing() {
    let source = "[on|e](u) two\n";
    let mut rt = open_form(source, Command::Link);
    key(&mut rt, Key::Enter, false);
    assert_eq!(rt.state.dialog, None);
    assert_eq!(shown(&rt), source);

    let mut rt = open_form("on|e\n", Command::Link);
    key(&mut rt, Key::Enter, false);
    assert_eq!(rt.state.dialog, None);
    assert_eq!(shown(&rt), "on|e\n");
}

#[test]
fn what_markdown_cannot_write_keeps_the_form_open() {
    let mut rt = open_form("on|e\n", Command::Link);
    write(&mut rt, "u");
    key(&mut rt, Key::Tab, true);
    write(&mut rt, "a]");
    key(&mut rt, Key::Enter, false);
    assert!(form(&rt).is_refused);
    assert!(has_text(&rt, "Markdown cannot write this text here."));
    assert_eq!(text(&rt), "one\n");
    write(&mut rt, "b");
    assert!(!form(&rt).is_refused);
}

#[test]
fn the_address_of_a_definition_cannot_be_changed() {
    let mut rt = open_form("[on|e][a]\n\n[a]: u\n", Command::Link);
    assert_eq!(values(&rt), ["one", "u"]);
    assert_eq!(focused(&rt).as_deref(), Some("form-field-0"));
    assert!(has_text(
        &rt,
        "A definition in the document sets this address."
    ));
    key(&mut rt, Key::Tab, false);
    write(&mut rt, "x");
    assert_eq!(values(&rt), ["one", "u"]);
}

#[test]
fn the_keys_of_the_document_do_nothing_under_a_form() {
    let mut rt = open("on|e\n");
    hit(&mut rt, typed("x"));
    rt.update(|s: &mut State, tx| Command::Link.run(s, tx));
    settle(&mut rt);
    write(&mut rt, "u");
    hit(&mut rt, primary('z'));
    settle(&mut rt);
    assert_eq!(text(&rt), "onxe\n");
    for _ in 0..5 {
        key(&mut rt, Key::Tab, false);
        let focused = focused(&rt).unwrap_or_default();
        assert!(focused.starts_with("form-"), "{focused}");
    }
    key(&mut rt, Key::Escape, false);
    assert_eq!(rt.state.dialog, None);
    assert_eq!(text(&rt), "onxe\n");
    assert_focused(&rt, "after Escape");
}

#[test]
fn a_reload_closes_the_form() {
    let loaded = |text: &str| Loaded {
        text: text.to_owned(),
        has_bom: false,
        items: Vec::new(),
    };
    let mut rt = open_form("one tw|o three\n", Command::Link);
    write(&mut rt, "a.b");
    rt.update(move |s, _| s.reload_shown(loaded("one changed three\n")));
    settle(&mut rt);
    assert_eq!(rt.state.dialog, None);
    assert_focused(&rt, "after the reload");
    assert_eq!(text(&rt), "one changed three\n");
}

#[test]
fn a_form_does_not_take_the_place_of_a_prompt() {
    let mut rt = open("on|e\n");
    let prompt = Dialog::Prompt(Prompt::Unsaved(Next::Quit));
    rt.state.dialog = Some(prompt.clone());
    rt.update(|s: &mut State, tx| Command::Link.run(s, tx));
    settle(&mut rt);
    assert_eq!(rt.state.dialog, Some(prompt));
}

/// An address that was broken over two lines, as in a mail, is one again. In a text the break is a space.
#[test]
fn a_pasted_address_has_no_line_breaks() {
    for (pasted, address) in [
        ("http://a.b/c\nd", "http://a.b/cd"),
        ("http://a.b/c\r\nd\r\n", "http://a.b/cd"),
        ("http://a.b/c", "http://a.b/c"),
    ] {
        let mut rt = open_form("one tw|o\n", Command::Link);
        rt.paste(pasted);
        settle(&mut rt);
        assert_eq!(values(&rt), ["two", address], "{pasted:?}");
        hit(&mut rt, enter());
        settle(&mut rt);
        assert_eq!(text(&rt), format!("one [two]({address})\n"));
    }
    let mut rt = open_form("|", Command::Link);
    rt.paste("a\nb");
    settle(&mut rt);
    assert_eq!(values(&rt), ["a b", ""]);
}
