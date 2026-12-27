//! Clicks and keys that were meant for a question that has just gone by itself.

use rune::{Key, KeyEvent, Mods};

use super::*;
use crate::page::tests::page;
use crate::source::EDITOR_KEY;

const TEXT: &str = "[a](b.md) c\n\n- [ ] d\n";

/// `a.md` in `mode`, where a question about a change has just gone, since a save has written all edits.
fn asked(name: &str, mode: Mode) -> Runtime<State> {
    let docs = folder(name, &[("a.md", TEXT), ("b.md", "b")]);
    let a = docs.join("a.md");
    let mut rt = held(&a);
    type_at_the_end(&mut rt);
    rt.update(|s, tx| {
        set_mode(s, tx, mode);
        edits::save(s, tx);
    });
    settle(&mut rt);
    fs::write(&a, "theirs").expect("it writes");
    rt.update(|s, tx| io::arrive(s, tx, io::look(&a)));
    settle(&mut rt);
    assert!(matches!(
        rt.state.dialog,
        Some(Dialog::Prompt(Prompt::Changed(_)))
    ));
    fs::write(&a, TEXT).expect("it writes");
    rt.update(io::run_held);
    soon(&mut rt);
    assert_eq!(rt.state.dialog, None);
    assert!(!is_dirty(&rt));
    rt
}

/// Shows what has happened, in much less time than a double click has.
fn soon(rt: &mut Runtime<State>) {
    for _ in 0..3 {
        rt.frame(0.01);
    }
}

fn click_soon(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    soon(rt);
}

/// Presses a key as the app does, which hears each one before the element that has the focus.
fn press(rt: &mut Runtime<State>, key: Key) {
    let ev = KeyEvent {
        key,
        mods: Mods::default(),
    };
    let mut is_taken = false;
    rt.update(|s, tx| is_taken = crate::key(s, &ev, tx));
    if !is_taken {
        rt.key(ev);
    }
    soon(rt);
}

/// The time of a double click is over.
fn wait(rt: &mut Runtime<State>) {
    rt.frame(1.0);
}

fn is_link_followed(rt: &mut Runtime<State>) -> bool {
    run_jobs(rt);
    rt.state
        .shown_path()
        .is_some_and(|path| path.ends_with("b.md"))
}

fn task_box(rt: &Runtime<State>) -> (f32, f32) {
    let elements = rt.elements();
    let task = elements.iter().find(|e| e.role == "checkbox");
    centre(task.expect("a task box").rect)
}

#[test]
fn a_click_meant_for_a_question_that_went_away_does_nothing() {
    let mut rt = asked("click-read", Mode::Read);
    let edited = text_of(&rt).to_owned();
    let (link, task) = (place_of(&rt, "a"), task_box(&rt));
    click_soon(&mut rt, link);
    click_soon(&mut rt, task);
    assert!(!is_link_followed(&mut rt));
    assert_eq!(text_of(&rt), edited);
    wait(&mut rt);
    click_soon(&mut rt, task);
    assert_eq!(text_of(&rt), edited.replace("[ ]", "[x]"));
    rt.update(edits::save);
    run_jobs(&mut rt);
    wait(&mut rt);
    click_soon(&mut rt, link);
    assert!(is_link_followed(&mut rt));

    let mut rt = asked("click-edit", Mode::Edit);
    let caret = page(&rt).caret();
    let elements = rt.elements();
    let first = elements.iter().find(|e| e.focused).expect("the text");
    let start = (first.rect[0] + 3.0, first.rect[1] + 8.0);
    click_soon(&mut rt, start);
    assert_eq!(page(&rt).caret(), caret);
    wait(&mut rt);
    click_soon(&mut rt, start);
    assert_ne!(page(&rt).caret(), caret);
}

#[test]
fn a_key_meant_for_a_question_that_went_away_does_nothing() {
    let letter = |text: &str| Key::Text(text.to_owned());
    for key in [Key::Enter, letter(" ")] {
        let mut rt = asked("key-link", Mode::Read);
        for _ in 0..40 {
            if links_of(&rt).iter().any(|link| link.focused) {
                break;
            }
            rt.key(KeyEvent {
                key: Key::Tab,
                mods: Mods::default(),
            });
            rt.frame(0.01);
        }
        press(&mut rt, key.clone());
        assert!(!is_link_followed(&mut rt), "{key:?}");
        wait(&mut rt);
        press(&mut rt, key.clone());
        assert!(is_link_followed(&mut rt), "{key:?}");
    }
    for mode in [Mode::Edit, Mode::Source] {
        for key in [Key::Enter, letter(" "), letter("x")] {
            let mut rt = asked("key-text", mode);
            if mode == Mode::Source {
                rt.update(|_, tx| tx.focus(EDITOR_KEY, false));
                soon(&mut rt);
            }
            let edited = text_of(&rt).to_owned();
            press(&mut rt, key.clone());
            assert_eq!(text_of(&rt), edited, "{mode:?}, {key:?}");
            wait(&mut rt);
            press(&mut rt, key.clone());
            assert_ne!(text_of(&rt), edited, "{mode:?}, {key:?}");
        }
    }
}

#[test]
fn a_key_right_after_an_answer_types() {
    let docs = folder("key-answer", &[("a.md", TEXT), ("b.md", "b")]);
    let a = docs.join("a.md");
    let mut rt = held(&a);
    type_at_the_end(&mut rt);
    rt.update(|s, tx| set_mode(s, tx, Mode::Edit));
    settle(&mut rt);
    fs::write(&a, "theirs").expect("it writes");
    rt.update(|s, tx| io::arrive(s, tx, io::look(&a)));
    settle(&mut rt);
    rt.update(|s, tx| edits::answer(s, tx, Answer::Cancel));
    soon(&mut rt);
    let edited = text_of(&rt).to_owned();
    press(&mut rt, Key::Text("x".to_owned()));
    assert_ne!(text_of(&rt), edited);
}
