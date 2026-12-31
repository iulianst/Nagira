use std::fs;
use std::path::Path;

use rune::{Key, KeyEvent, Mods, Runtime};

use super::*;
use crate::edit_tests::scratch_file;
use crate::edits::leave_or_run;
use crate::tests::helpers::{asked_change, centre, env, opened, settle};
use crate::view;

/// The app with `file` open and one unsaved letter at the end of it.
fn edited(file: &Path) -> Runtime<State> {
    let mut rt = Runtime::new(opened(file), view, (900.0, 700.0), env());
    settle(&mut rt);
    rt.update(|s, _| {
        let doc = s.doc.as_mut().expect("a document");
        doc.set_caret(doc.text().len());
        doc.paste("!");
    });
    rt
}

fn ask(rt: &mut Runtime<State>, next: Next) {
    rt.update(move |s, tx| leave_or_run(s, tx, next));
    settle(rt);
    assert!(matches!(rt.state.dialog, Some(Dialog::Prompt(_))));
}

fn place_of(rt: &Runtime<State>, key: &str) -> (f32, f32) {
    let elements = rt.elements();
    let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
    centre(found.unwrap_or_else(|| panic!("no {key}")).rect)
}

fn click(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.1);
    rt.frame(0.1);
}

#[test]
fn a_double_click_on_save_overwrites_nothing() {
    let file = scratch_file("dialog-save", b"a");
    let mut rt = edited(&file);
    fs::write(&file, "theirs").expect("it writes");
    ask(&mut rt, Next::Quit);
    let save = place_of(&rt, "prompt-Save");
    click(&mut rt, save);
    let is_about_the_change = |rt: &Runtime<State>| asked_change(&rt.state) == Ok(Some(Next::Quit));
    assert!(is_about_the_change(&rt));
    click(&mut rt, save);
    assert!(is_about_the_change(&rt));
    assert_eq!(fs::read(&file).expect("it reads"), b"theirs");
    // A click of its own answers it.
    rt.frame(1.0);
    let overwrite = place_of(&rt, "prompt-Overwrite");
    click(&mut rt, overwrite);
    assert_eq!(fs::read(&file).expect("it reads"), b"a!");
}

#[test]
fn a_double_click_that_closes_a_prompt_presses_nothing_below() {
    // Links are all over the page.
    let text = format!("[{}](https://a.b)\n", "w".repeat(90)).repeat(40);
    let file = scratch_file("dialog-below", text.as_bytes());
    for is_button in [true, false] {
        let mut rt = edited(&file);
        ask(&mut rt, Next::Quit);
        let (x, y) = place_of(&rt, "prompt-Cancel");
        let at = if is_button { (x, y) } else { (x, y + 100.0) };
        click(&mut rt, at);
        assert_eq!(rt.state.dialog, None);
        click(&mut rt, at);
        assert!(rt.take_url_requests().is_empty(), "{is_button}");
        // A click of its own opens the link.
        rt.frame(1.0);
        click(&mut rt, at);
        assert_eq!(rt.take_url_requests(), ["https://a.b"], "{is_button}");
        assert_eq!(fs::read(&file).expect("it reads"), text.as_bytes());
    }
}

#[test]
fn a_key_answers_a_prompt_right_after_a_click() {
    let file = scratch_file("dialog-key", b"[a](https://a.b)");
    for (key, is_saved) in [(Key::Text(" ".to_owned()), true), (Key::Escape, false)] {
        fs::write(&file, "[a](https://a.b)").expect("it writes");
        let mut rt = edited(&file);
        let link = rt.elements().into_iter().find(|e| e.role == "link");
        click(&mut rt, centre(link.expect("the link").rect));
        rt.update(|s, tx| leave_or_run(s, tx, Next::Close(s.shown_path().expect("a file").into())));
        rt.frame(0.01);
        if is_saved {
            rt.update(|_, tx| tx.focus("prompt-Save", true));
            rt.frame(0.01);
        }
        let mods = Mods::default();
        rt.key(KeyEvent { key, mods });
        rt.frame(0.01);
        assert_eq!(rt.state.dialog, None);
        assert_eq!(fs::read(&file).expect("it reads").ends_with(b"!"), is_saved);
    }
}

/// Clicks beside the dialog before what changed is drawn.
fn click_beside(rt: &mut Runtime<State>) {
    rt.pointer_move(5.0, 5.0);
    rt.pointer_down(5.0, 5.0);
    rt.pointer_up(5.0, 5.0);
    rt.frame(0.0);
}

#[test]
fn a_click_beside_a_question_that_was_replaced_answers_nothing() {
    let file = scratch_file("dialog-replaced", b"a");
    let mut rt = edited(&file);
    ask(&mut rt, Next::Open(file.with_file_name("other.md")));
    rt.update(|s, tx| leave_or_run(s, tx, Next::Quit));
    click_beside(&mut rt);
    let asked = Some(Dialog::Prompt(Prompt::Unsaved(Next::Quit)));
    assert_eq!(rt.state.dialog, asked);
    rt.frame(1.0);
    click_beside(&mut rt);
    assert_eq!(rt.state.dialog, None);
}

#[test]
fn a_click_beside_a_message_closes_no_other_that_came_since() {
    let file = scratch_file("dialog-message", b"a");
    let mut rt = Runtime::new(opened(&file), view, (900.0, 700.0), env());
    rt.update(|s, _| s.report(Message::OpenFailed, &"first"));
    settle(&mut rt);
    rt.update(|s, _| s.report(Message::SaveFailed, &"second"));
    click_beside(&mut rt);
    let is_second =
        matches!(&rt.state.dialog, Some(Dialog::Error(shown)) if shown.detail == "second");
    assert!(is_second, "{:?}", rt.state.dialog);
}

#[test]
fn a_question_about_a_newer_change_has_a_text_of_its_own() {
    let question = |is_again| {
        Prompt::Changed(Changed {
            next: None,
            version: Seen::Other(None).into(),
            is_again,
        })
        .question(&Localizer::for_locale(None), "a.md")
    };
    assert_ne!(question(false), question(true));
    assert!(question(true).contains("again"), "{}", question(true));
}
