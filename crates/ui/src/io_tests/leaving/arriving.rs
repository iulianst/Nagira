//! What arrives while text is being composed, or while no document is shown.

use rune::Ime;

use super::*;
use crate::edit_tests::{editing, hit, typed};

/// `a.md` in Source Edit with a `1` typed behind its text, and file work waiting until the test runs it.
fn typing(path: &Path) -> Runtime<State> {
    let mut rt = editing(path, Some(1));
    io::hold(&mut rt.state);
    hit(&mut rt, typed("1"));
    rt
}

fn compose(rt: &mut Runtime<State>) {
    settle(rt);
    rt.ime(Ime::Preedit("日".into(), Some((3, 3)), Vec::new()));
    settle(rt);
    assert!(rt.state.is_composing());
}

#[test]
fn text_being_composed_stays_when_the_watcher_tells_of_the_older_text_during_a_reload() {
    let (a, _) = two_files("composed-reload");
    let mut rt = typing(&a);
    changed_outside(&mut rt, &a, "theirs");
    reply(&mut rt, Answer::Reload);
    compose(&mut rt);
    fs::write(&a, "a").expect("write");
    rt.update(|s, tx| is_told(s, tx, &a));
    settle(&mut rt);
    run_all_jobs(&mut rt);
    settle(&mut rt);
    assert_eq!(text_of(&rt), "a1日");
}

#[test]
fn a_quit_that_asks_about_composed_text_is_not_replaced_by_a_file_that_waits() {
    let (a, b) = two_files("composed-quit");
    let mut rt = typing(&a);
    save(&mut rt);
    let dropped = b.clone();
    rt.update(move |s, tx| drop_open(s, &[dropped], tx));
    ask_to_quit(&mut rt);
    compose(&mut rt);
    // The end of the save and the name of the file come together.
    run_jobs(&mut rt);
    settle(&mut rt);
    assert_eq!(text_of(&rt), "a1日");
    assert_eq!(rt.state.dialog, Some(unsaved(Next::Quit)));
    reply(&mut rt, Answer::Cancel);
    assert_eq!(rt.state.dialog, Some(unsaved(Next::Open(b))));
}

#[test]
fn a_neighbour_is_shown_when_the_file_that_is_looked_up_for_an_empty_page_is_closed() {
    let (a, b) = two_files("empty-looked-up");
    let c = b.with_file_name("c.md");
    fs::write(&c, "c").expect("write");
    let c = open_files::resolve(&c);
    let mut rt = held(&a);
    rt.state.join(b.clone());
    rt.state.join(c.clone());
    leave(&mut rt, Next::Open(b.clone()));
    leave(&mut rt, Next::Close(a));
    let dropped = c.clone();
    rt.update(move |s, tx| drop_open(s, &[dropped], tx));
    leave(&mut rt, Next::Close(c.clone()));
    run_all_jobs(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(b.as_path()));
    assert_eq!(rt.state.index_of(&c), None);
}

#[test]
fn another_file_is_shown_when_the_last_of_the_list_is_the_one_that_cannot_be_read() {
    let (a, b) = two_files("last-unreadable");
    let c = b.with_file_name("c.md");
    fs::write(&c, [0xff]).expect("write");
    let c = open_files::resolve(&c);
    let mut rt = held(&a);
    rt.state.join(b.clone());
    rt.state.join(c.clone());
    leave(&mut rt, Next::Open(c));
    leave(&mut rt, Next::Close(a));
    run_all_jobs(&mut rt);
    assert!(matches!(rt.state.dialog, Some(Dialog::Error(_))));
    assert_eq!(rt.state.shown_path(), Some(b.as_path()));
}

#[test]
fn a_file_closed_while_a_question_is_about_it_does_not_come_back() {
    for is_changed in [false, true] {
        let (a, b) = two_files("closed-asked");
        let mut rt = held(&a);
        rt.state.join(b.clone());
        append(&mut rt, "1");
        leave(&mut rt, Next::Open(b.clone()));
        if is_changed {
            changed_outside(&mut rt, &a, "theirs");
        }
        // From a menu of the list that was open before the question came.
        leave(&mut rt, Next::Close(b.clone()));
        let expected = if is_changed { Ok(None) } else { Err(None) };
        assert_eq!(asked_change(&rt.state), expected);
        if is_changed {
            reply(&mut rt, Answer::Overwrite);
        } else {
            save(&mut rt);
        }
        run_all_jobs(&mut rt);
        assert_eq!(rt.state.shown_path(), Some(a.as_path()));
        assert_eq!(rt.state.index_of(&b), None);
        assert_eq!(text_of(&rt), "a1");
    }
}

#[test]
fn what_waits_goes_on_also_when_the_watcher_tells_nothing_new() {
    for is_quit in [false, true] {
        let (a, b) = two_files("nothing-new");
        let mut rt = held(&a);
        append(&mut rt, "1");
        let next = if is_quit { Next::Quit } else { Next::Open(b) };
        leave(&mut rt, next.clone());
        changed_outside(&mut rt, &a, "theirs");
        changed_outside(&mut rt, &a, "a");
        let changed = Ok(Some(next.clone()));
        assert_eq!(asked_change(&rt.state), changed);
        reply(&mut rt, Answer::Reload);
        append(&mut rt, "2");
        rt.update(|s, tx| is_told(s, tx, &a));
        run_all_jobs(&mut rt);
        assert_eq!(rt.state.dialog, Some(unsaved(next)));
        assert_eq!(text_of(&rt), "a12");
    }
}

#[test]
fn overwrite_asks_again_when_a_file_that_is_no_text_has_changed() {
    let (a, _) = two_files("no-text");
    let mut rt = held(&a);
    append(&mut rt, "1");
    fs::write(&a, b"\xff1").expect("write");
    save(&mut rt);
    run_all_jobs(&mut rt);
    let changed = Ok(None);
    assert_eq!(asked_change(&rt.state), changed);
    fs::write(&a, b"\xff2").expect("write");
    reply(&mut rt, Answer::Overwrite);
    run_all_jobs(&mut rt);
    assert_eq!(fs::read(&a).expect("reads"), b"\xff2");
    assert_eq!(asked_change(&rt.state), changed);
    reply(&mut rt, Answer::Overwrite);
    run_all_jobs(&mut rt);
    assert_eq!(fs::read(&a).expect("reads"), b"a1");
}

#[test]
fn an_overwrite_that_fails_does_not_take_back_a_later_reload() {
    let (a, _) = two_files("failed-late");
    let mut rt = held(&a);
    append(&mut rt, "1");
    changed_outside(&mut rt, &a, "theirs");
    reply(&mut rt, Answer::Overwrite);
    // The watcher tells once more while the text is being written.
    rt.update(|s, tx| is_told(s, tx, &a));
    let changed = Ok(None);
    assert_eq!(asked_change(&rt.state), changed);
    reply(&mut rt, Answer::Reload);
    let written = io::end_one_held(&rt.state);
    let Some(io::Done::Saved {
        path,
        number,
        overwrite,
        ..
    }) = written
    else {
        panic!("a save: {written:?}");
    };
    fs::write(&a, "theirs").expect("write");
    let failed = nagira_core::CoreError::Write {
        path: a.clone(),
        source: std::io::Error::other("full"),
    };
    let outcome = io::Saved::Failed(failed);
    let end = io::Done::Saved {
        path,
        number,
        overwrite,
        outcome,
    };
    arrive(&mut rt, Some(end));
    run_all_jobs(&mut rt);
    assert_eq!(text_of(&rt), "theirs");
    assert!(matches!(&rt.state.dialog, Some(Dialog::Error(shown)) if shown.then.is_none()));
}

#[test]
fn a_save_that_finds_another_text_does_not_take_back_a_later_reload() {
    let (a, _) = two_files("found-late");
    let mut rt = held(&a);
    append(&mut rt, "1");
    save(&mut rt);
    changed_outside(&mut rt, &a, "theirs");
    let found = io::end_one_held(&rt.state);
    reply(&mut rt, Answer::Reload);
    arrive(&mut rt, found);
    assert_eq!(rt.state.dialog, None);
    run_all_jobs(&mut rt);
    assert_eq!(text_of(&rt), "theirs");
    assert_eq!(rt.state.dialog, None);
}

#[test]
fn a_file_that_waits_opens_when_the_shown_one_is_closed_twice() {
    let (a, b) = two_files("closed-twice");
    let mut rt = held(&a);
    append(&mut rt, "1");
    changed_outside(&mut rt, &a, "theirs");
    let dropped = b.clone();
    rt.update(move |s, tx| drop_open(s, &[dropped], tx));
    run_jobs(&mut rt);
    leave(&mut rt, Next::Close(a.clone()));
    reply(&mut rt, Answer::Save);
    run_jobs(&mut rt);
    assert_eq!(asked_change(&rt.state), Ok(Some(Next::Close(a.clone()))));
    reply(&mut rt, Answer::Reload);
    // The file is back at what the page has, so nothing is unsaved any more.
    rt.update(|s, _| s.doc.as_mut().expect("a document").undo());
    changed_outside(&mut rt, &a, "a");
    assert_eq!(rt.state.shown_path(), Some(a.as_path()), "it is read again");
    leave(&mut rt, Next::Close(a));
    run_all_jobs(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(b.as_path()));
    assert!(rt.state.request.is_empty());
}

#[test]
fn what_arrives_behind_a_change_waits_with_it_for_composed_text() {
    let (a, _) = two_files("composed-behind");
    let mut rt = typing(&a);
    let looks = ["theirs", "a"].map(|text| {
        fs::write(&a, text).expect("write");
        io::look(&a)
    });
    compose(&mut rt);
    rt.state.done.lock().expect("the inbox").extend(looks);
    rt.update(|s, tx| {
        crate::poll(s, 0.0, tx);
        assert_eq!(s.done.lock().expect("the inbox").len(), 2);
        assert_eq!(s.dialog, None);
    });
    settle(&mut rt);
    assert_eq!(text_of(&rt), "a1日");
    assert_eq!(asked_change(&rt.state), Ok(None));
    let doc = rt.state.doc.as_ref().expect("a document");
    assert_eq!(doc.other(), None, "the file was back at last");
}
