//! Leaving a document with unsaved edits while files are read and written.

mod arriving;
mod random;
mod table;

use rune::{Key, KeyEvent, Mods};

use super::*;
use crate::links::open::follow;

/// The app with `a.md` edited, where the user chose to drop the edits for `b.md` or for what is on the disk, and nothing
/// has been read yet. A file `c.md` is there too.
fn dropping(name: &str, is_reload: bool) -> (Runtime<State>, PathBuf, PathBuf) {
    let (a, b) = two_files(name);
    let c = b.with_file_name("c.md");
    fs::write(&c, "c").expect("write");
    let c = open_files::resolve(&c);
    let mut rt = held(&a);
    append(&mut rt, "1");
    if is_reload {
        changed_outside(&mut rt, &a, "theirs");
        reply(&mut rt, Answer::Reload);
    } else {
        leave(&mut rt, Next::Open(b));
        reply(&mut rt, Answer::Discard);
    }
    (rt, a, c)
}

fn escape(rt: &mut Runtime<State>) {
    settle(rt);
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(0.01);
}

fn run_all_jobs(rt: &mut Runtime<State>) {
    for _ in 0..4 {
        run_jobs(rt);
    }
}

#[test]
fn a_question_about_edits_takes_back_an_earlier_permission_to_drop_them() {
    for is_reload in [false, true] {
        let (mut rt, a, c) = dropping("taken-back", is_reload);
        leave(&mut rt, Next::Open(c.clone()));
        run_all_jobs(&mut rt);
        assert_eq!(rt.state.dialog, Some(unsaved(Next::Open(c.clone()))));
        assert_eq!(text_of(&rt), "a1");
        assert_eq!(rt.state.shown_path(), Some(a.as_path()));
        reply(&mut rt, Answer::Discard);
        run_all_jobs(&mut rt);
        assert_eq!(rt.state.shown_path(), Some(c.as_path()));
    }
}

#[test]
fn an_answer_that_keeps_the_edits_takes_back_an_earlier_one() {
    for is_reload in [false, true] {
        for is_escape in [false, true] {
            let (mut rt, a, _) = dropping("kept", is_reload);
            ask_to_quit(&mut rt);
            assert_eq!(rt.state.dialog, Some(unsaved(Next::Quit)));
            if is_escape {
                escape(&mut rt);
            } else {
                reply(&mut rt, Answer::Cancel);
            }
            run_all_jobs(&mut rt);
            // The other file still opens, but not without asking again.
            let b = a.with_file_name("b.md");
            let asked = (!is_reload).then(|| unsaved(Next::Open(b)));
            assert_eq!(rt.state.dialog, asked);
            assert_eq!(text_of(&rt), "a1");
            assert_eq!(rt.state.shown_path(), Some(a.as_path()));
        }
    }
}

#[test]
fn edits_that_are_saved_after_all_stay_until_they_are_written() {
    for is_reload in [false, true] {
        for is_key in [false, true] {
            let what = format!("{is_reload}, {is_key}");
            let (mut rt, a, c) = dropping("saved-after-all", is_reload);
            fs::write(&a, "theirs").expect("write");
            if is_key {
                save(&mut rt);
            } else {
                leave(&mut rt, Next::Open(c));
                reply(&mut rt, Answer::Save);
            }
            run_all_jobs(&mut rt);
            let is_asked = matches!(rt.state.dialog, Some(Dialog::Prompt(Prompt::Changed(_))));
            assert!(is_asked, "{what}: {:?}", rt.state.dialog);
            assert_eq!(text_of(&rt), "a1", "{what}");
            assert_eq!(fs::read(&a).expect("reads"), b"theirs", "{what}");
        }
    }
}

#[test]
fn a_permission_to_drop_edits_ends_with_the_file_it_was_for() {
    for is_gone in [false, true] {
        let (mut rt, a, c) = dropping("one-file", false);
        if is_gone {
            fs::remove_file(a.with_file_name("b.md")).expect("it goes");
            run_all_jobs(&mut rt);
            rt.state.dialog = None;
        }
        rt.update(|s, _| s.doc.as_mut().expect("a document").undo());
        leave(&mut rt, Next::Open(c.clone()));
        rt.update(|s, _| s.doc.as_mut().expect("a document").redo());
        run_all_jobs(&mut rt);
        assert_eq!(text_of(&rt), "a1");
        assert_eq!(rt.state.dialog, Some(unsaved(Next::Open(c))));
    }
}

#[test]
fn a_file_read_again_leaves_no_question_about_edits() {
    for is_read_before in [false, true] {
        let (mut rt, a, _) = dropping("asked-again", true);
        let mut read = is_read_before.then(|| io::end_one_held(&mut rt.state));
        changed_outside(&mut rt, &a, "theirs too");
        if let Some(done) = read.take().flatten() {
            rt.update(|s, tx| io::apply(s, tx, done));
        }
        run_all_jobs(&mut rt);
        assert_eq!(rt.state.dialog, None, "{is_read_before}");
        assert_eq!(text_of(&rt), "theirs too");
        assert!(!rt.state.doc.as_ref().is_some_and(Document::is_dirty));
    }
}

#[test]
fn a_file_dropped_during_a_save_takes_the_place_of_the_one_that_waits() {
    let (a, b) = two_files("dropped");
    let c = b.with_file_name("c.md");
    fs::write(&c, "c").expect("write");
    let mut rt = held(&a);
    append(&mut rt, "1");
    save(&mut rt);
    leave(&mut rt, Next::Open(c));
    let dropped = b.clone();
    rt.update(move |s, tx| drop_open(s, &[dropped], tx));
    run_all_jobs(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(b.as_path()));
    assert_eq!(fs::read(&a).expect("reads"), b"a1");
}

/// The end of the job that waits longest reaches the app.
fn arrive(rt: &mut Runtime<State>, read: Option<io::Done>) {
    let done = read.expect("a job was done");
    rt.update(|s, tx| io::apply(s, tx, done));
}

#[test]
fn a_change_told_behind_a_failure_is_read_too() {
    let (mut rt, a, _) = dropping("behind", true);
    let older = io::end_one_held(&mut rt.state);
    rt.update(|s, _| s.report(Message::OwnFilesFailed, &"full"));
    changed_outside(&mut rt, &a, "theirs too");
    arrive(&mut rt, older);
    run_all_jobs(&mut rt);
    assert_eq!(text_of(&rt), "theirs too");
    rt.update(|s, _| close_dialog(s));
    assert_eq!(rt.state.dialog, None);
}

#[test]
fn an_older_reading_does_not_replace_a_change_that_is_shown() {
    let (mut rt, a, _) = dropping("older", true);
    let read = io::end_one_held(&mut rt.state);
    changed_outside(&mut rt, &a, "theirs too");
    arrive(&mut rt, read);
    assert_eq!(text_of(&rt), "theirs too");
    changed_outside(&mut rt, &a, "the last");
    run_all_jobs(&mut rt);
    assert_eq!(text_of(&rt), "the last");
    assert_eq!(rt.state.dialog, None);
}

#[test]
fn a_file_that_cannot_be_read_again_keeps_the_edits_and_asks_once_more() {
    let (mut rt, a, _) = dropping("unreadable", true);
    fs::write(&a, [0xff]).expect("write");
    run_all_jobs(&mut rt);
    assert!(matches!(rt.state.dialog, Some(Dialog::Error(_))));
    rt.update(|s, _| close_dialog(s));
    assert_eq!(asked_change(&rt.state), Ok(None));
    assert_eq!(text_of(&rt), "a1");
}

#[test]
fn a_quit_that_waits_for_the_file_read_again_is_not_replaced_by_a_click() {
    let (mut rt, a, c) = dropping("quits", true);
    ask_to_quit(&mut rt);
    reply(&mut rt, Answer::Save);
    run_all_jobs(&mut rt);
    let changed = Ok(Some(Next::Quit));
    assert_eq!(asked_change(&rt.state), changed);
    reply(&mut rt, Answer::Reload);
    leave(&mut rt, Next::Open(c));
    assert_eq!(rt.state.dialog, None);
    run_all_jobs(&mut rt);
    assert_eq!(rt.state.dialog, None);
    assert_eq!(rt.state.shown_path(), Some(a.as_path()));
    assert_eq!(text_of(&rt), "theirs");
}

#[test]
fn staying_with_the_edits_drops_no_save_that_was_asked_for() {
    for is_escape in [false, true] {
        let (a, b) = two_files("stays");
        let mut rt = held(&a);
        append(&mut rt, "1");
        save(&mut rt);
        append(&mut rt, "2");
        save(&mut rt);
        append(&mut rt, "3");
        leave(&mut rt, Next::Open(b));
        if is_escape {
            escape(&mut rt);
        } else {
            reply(&mut rt, Answer::Cancel);
        }
        run_all_jobs(&mut rt);
        assert_eq!(fs::read(&a).expect("reads"), b"a123", "{is_escape}");
        assert_eq!(text_of(&rt), "a123");
        assert_eq!(rt.state.shown_path(), Some(a.as_path()));
    }
}

#[test]
fn a_dropped_file_that_is_closed_before_it_opens_does_not_come_back() {
    let (a, b) = two_files("dropped-closed");
    let mut rt = held(&a);
    rt.state.join(b.clone());
    let dropped = b.clone();
    rt.update(move |s, tx| drop_open(s, &[dropped], tx));
    leave(&mut rt, Next::Close(b.clone()));
    run_all_jobs(&mut rt);
    assert_eq!(rt.state.index_of(&b), None);
    assert_eq!(rt.state.shown_path(), Some(a.as_path()));
}

#[test]
fn edits_to_what_the_file_has_are_not_called_a_conflict_after_a_reload() {
    for is_leaving in [false, true] {
        let (mut rt, a, c) = dropping("same", true);
        if is_leaving {
            leave(&mut rt, Next::Open(c.clone()));
            reply(&mut rt, Answer::Save);
            run_all_jobs(&mut rt);
            reply(&mut rt, Answer::Reload);
        }
        // The watcher tells late of the change that is being read.
        changed_outside(&mut rt, &a, "theirs");
        let read = io::end_one_held(&mut rt.state);
        arrive(&mut rt, read);
        assert_eq!(text_of(&rt), "theirs");
        append(&mut rt, "2");
        run_all_jobs(&mut rt);
        let asked = is_leaving.then(|| unsaved(Next::Open(c)));
        assert_eq!(rt.state.dialog, asked);
        assert_eq!(text_of(&rt), "theirs2");
    }
}

#[test]
fn a_quit_does_not_wait_for_a_file_that_keeps_changing() {
    let (mut rt, a, _) = dropping("busy", true);
    ask_to_quit(&mut rt);
    reply(&mut rt, Answer::Save);
    run_all_jobs(&mut rt);
    reply(&mut rt, Answer::Reload);
    let read = io::end_one_held(&mut rt.state);
    changed_outside(&mut rt, &a, "theirs too");
    arrive(&mut rt, read);
    assert!(rt.state.request.is_empty(), "it is not read once more");
    assert_eq!(rt.state.dialog, None);
}

#[test]
fn a_link_that_is_looked_up_still_opens_when_the_shown_file_is_closed() {
    for is_reload in [false, true] {
        let (mut rt, a, c) = if is_reload {
            dropping("looked-up", true)
        } else {
            let (a, b) = two_files("looked-up");
            (held(&a), a, b.with_file_name("c.md"))
        };
        fs::write(&c, "c").expect("write");
        let b = a.with_file_name("b.md");
        rt.state.join(open_files::resolve(&c));
        if is_reload {
            // The text is read, and the file is being read once more.
            let read = io::end_one_held(&mut rt.state);
            changed_outside(&mut rt, &a, "theirs too");
            arrive(&mut rt, read);
        }
        rt.update(|s, tx| follow(s, "b.md", tx));
        leave(&mut rt, Next::Close(a.clone()));
        run_all_jobs(&mut rt);
        assert_eq!(rt.state.shown_path(), Some(b.as_path()), "{is_reload}");
        assert_eq!(rt.state.index_of(&a), None, "{is_reload}");
    }
}

#[test]
fn a_dropped_file_still_opens_when_the_shown_file_is_closed() {
    let (a, b) = two_files("dropped-closing");
    let c = b.with_file_name("c.md");
    fs::write(&c, "c").expect("write");
    let mut rt = held(&a);
    rt.state.join(open_files::resolve(&c));
    let dropped = b.clone();
    rt.update(move |s, tx| drop_open(s, &[dropped], tx));
    leave(&mut rt, Next::Close(a));
    run_all_jobs(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(b.as_path()));
}

#[test]
fn a_neighbour_is_shown_when_the_closed_file_was_being_read_again() {
    let (mut rt, a, c) = dropping("neighbour", true);
    rt.state.join(c.clone());
    let read = io::end_one_held(&mut rt.state);
    changed_outside(&mut rt, &a, "theirs too");
    arrive(&mut rt, read);
    leave(&mut rt, Next::Close(a));
    run_all_jobs(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(c.as_path()));
    assert!(rt.state.request.is_empty());
}

#[test]
fn a_leave_that_is_asked_about_stands_when_the_file_read_again_keeps_the_edits() {
    for is_gone in [false, true] {
        for is_quit in [false, true] {
            let (mut rt, a, _) = dropping("stands", true);
            append(&mut rt, "2");
            let next = if is_quit {
                Next::Quit
            } else {
                Next::Close(a.clone())
            };
            leave(&mut rt, next.clone());
            if is_gone {
                fs::remove_file(&a).expect("it goes");
            }
            run_all_jobs(&mut rt);
            if is_gone {
                rt.update(|s, _| close_dialog(s));
            }
            let changed = Ok(Some(next));
            assert_eq!(asked_change(&rt.state), changed, "{is_gone}");
            assert_eq!(text_of(&rt), "a12");
        }
    }
}

#[test]
fn no_older_text_is_shown_as_the_file_when_another_is_chosen_during_a_reload() {
    for is_gone in [false, true] {
        for is_read_before in [false, true] {
            let (mut rt, a, c) = dropping("no-older", true);
            let read = is_read_before.then(|| io::end_one_held(&mut rt.state));
            changed_outside(&mut rt, &a, "theirs too");
            if let Some(read) = read {
                arrive(&mut rt, read);
            }
            if is_gone {
                fs::remove_file(&c).expect("it goes");
            }
            leave(&mut rt, Next::Open(c));
            if !is_gone {
                leave(&mut rt, Next::Open(a.clone()));
            }
            run_all_jobs(&mut rt);
            assert_eq!(rt.state.shown_path(), Some(a.as_path()));
            assert_eq!(text_of(&rt), "theirs too");
        }
    }
}

#[test]
fn undoing_every_edit_does_not_hide_that_the_file_read_again_is_another() {
    let (mut rt, _, _) = dropping("stays-asked", true);
    append(&mut rt, "2");
    run_all_jobs(&mut rt);
    let changed = Ok(None);
    assert_eq!(asked_change(&rt.state), changed);
    reply(&mut rt, Answer::Cancel);
    rt.update(|s, _| {
        let doc = s.doc.as_mut().expect("a document");
        doc.undo();
        doc.undo();
    });
    assert_eq!(text_of(&rt), "a");
    assert!(rt.state.doc.as_ref().is_some_and(Document::is_dirty));
    save(&mut rt);
    run_all_jobs(&mut rt);
    assert_eq!(asked_change(&rt.state), changed);
}

#[test]
fn a_dropped_folder_does_not_leave_the_window_empty_when_the_shown_file_is_closed() {
    let (a, b) = two_files("dropped-folder");
    let folder = a.with_file_name("folder");
    fs::create_dir_all(&folder).expect("folder");
    let mut rt = held(&a);
    rt.state.join(b.clone());
    rt.update(move |s, tx| drop_open(s, &[folder], tx));
    leave(&mut rt, Next::Close(a));
    run_all_jobs(&mut rt);
    assert!(matches!(rt.state.dialog, Some(Dialog::Error(_))));
    assert_eq!(rt.state.shown_path(), Some(b.as_path()));
}

#[test]
fn what_is_typed_after_the_answer_ends_it_also_when_it_is_undone() {
    for is_reload in [false, true] {
        let (mut rt, a, _) = dropping("typed-undone", is_reload);
        append(&mut rt, "2");
        rt.update(|s, _| s.doc.as_mut().expect("a document").undo());
        assert_eq!(text_of(&rt), "a1");
        run_all_jobs(&mut rt);
        let b = a.with_file_name("b.md");
        if is_reload {
            assert_eq!(asked_change(&rt.state), Ok(None));
        } else {
            assert_eq!(rt.state.dialog, Some(unsaved(Next::Open(b))));
        }
        assert_eq!(text_of(&rt), "a1");
    }
}

/// Whether the question says that the file changed again, and what the file had when it came.
fn asked_version(rt: &Runtime<State>) -> (bool, Seen) {
    match &rt.state.dialog {
        Some(Dialog::Prompt(Prompt::Changed(asked))) => (asked.is_again, (*asked.version).clone()),
        other => panic!("a question about a change: {other:?}"),
    }
}

fn seen(text: &str) -> Seen {
    Seen::Text {
        text: text.to_owned(),
        has_bom: false,
    }
}

#[test]
fn overwrite_asks_again_when_the_file_has_changed_since_the_question() {
    for is_told in [false, true] {
        let (a, _) = two_files("asks-again");
        let mut rt = held(&a);
        append(&mut rt, "1");
        changed_outside(&mut rt, &a, "theirs");
        leave(&mut rt, Next::Close(a.clone()));
        reply(&mut rt, Answer::Save);
        run_all_jobs(&mut rt);
        assert_eq!(asked_version(&rt), (false, seen("theirs")));
        for newer in ["newer", "newest"] {
            let asked = rt.state.dialog.clone();
            if is_told {
                changed_outside(&mut rt, &a, newer);
            } else {
                fs::write(&a, newer).expect("write");
            }
            assert_eq!(rt.state.dialog, asked, "the question is about its version");
            reply(&mut rt, Answer::Overwrite);
            run_all_jobs(&mut rt);
            assert_eq!(fs::read(&a).expect("reads"), newer.as_bytes());
            assert_eq!(asked_version(&rt), (true, seen(newer)));
            assert_eq!(asked_change(&rt.state), Ok(Some(Next::Close(a.clone()))));
        }
        reply(&mut rt, Answer::Overwrite);
        run_all_jobs(&mut rt);
        assert_eq!(fs::read(&a).expect("reads"), b"a1");
        assert_eq!(rt.state.dialog, None);
        assert_ne!(rt.state.shown_path(), Some(a.as_path()), "it is closed");
    }
}

#[test]
fn a_change_that_was_not_asked_about_is_told_as_a_newer_one() {
    for is_quit in [false, true] {
        let (a, _) = two_files("not-told");
        let mut rt = held(&a);
        append(&mut rt, "1");
        changed_outside(&mut rt, &a, "theirs");
        // The question that is up stays with the older version, and is left without Overwrite.
        changed_outside(&mut rt, &a, "newer");
        assert_eq!(asked_version(&rt), (false, seen("theirs")));
        if is_quit {
            ask_to_quit(&mut rt);
            reply(&mut rt, Answer::Save);
        } else {
            reply(&mut rt, Answer::Cancel);
            save(&mut rt);
        }
        run_all_jobs(&mut rt);
        assert_eq!(asked_version(&rt), (true, seen("newer")), "{is_quit}");
    }
}

#[test]
fn a_save_that_ends_during_a_reload_does_not_hide_that_the_change_is_a_newer_one() {
    let (a, _) = two_files("not-told-reload");
    let mut rt = held(&a);
    append(&mut rt, "1");
    save(&mut rt);
    changed_outside(&mut rt, &a, "theirs");
    fs::write(&a, "newer").expect("write");
    let found = io::end_one_held(&mut rt.state);
    reply(&mut rt, Answer::Reload);
    arrive(&mut rt, found);
    append(&mut rt, "2");
    run_all_jobs(&mut rt);
    assert_eq!(asked_version(&rt), (true, seen("newer")));
}

#[test]
fn a_change_after_the_file_was_back_is_told_as_a_newer_one() {
    for is_saving in [false, true] {
        let (a, _) = two_files("back-and-newer");
        let mut rt = held(&a);
        append(&mut rt, "1");
        if is_saving {
            save(&mut rt);
        }
        changed_outside(&mut rt, &a, "theirs");
        changed_outside(&mut rt, &a, "a");
        reply(&mut rt, Answer::Cancel);
        run_all_jobs(&mut rt);
        append(&mut rt, "2");
        changed_outside(&mut rt, &a, "newer");
        assert_eq!(asked_version(&rt), (true, seen("newer")), "{is_saving}");
    }
}

#[test]
fn a_change_after_a_save_or_a_reload_is_told_as_the_first_one() {
    for answer in [Answer::Overwrite, Answer::Reload] {
        let (a, _) = two_files("told-first");
        let mut rt = held(&a);
        append(&mut rt, "1");
        changed_outside(&mut rt, &a, "theirs");
        reply(&mut rt, answer);
        run_all_jobs(&mut rt);
        append(&mut rt, "2");
        changed_outside(&mut rt, &a, "newer");
        assert_eq!(asked_version(&rt), (false, seen("newer")), "{answer:?}");
    }
}

#[test]
fn overwrite_does_not_ask_about_what_an_earlier_save_wrote() {
    let (a, _) = two_files("own-text");
    let mut rt = held(&a);
    append(&mut rt, "1");
    save(&mut rt);
    changed_outside(&mut rt, &a, "theirs");
    // Back before the save that is under way gets to it.
    fs::write(&a, "a").expect("write");
    let written = io::end_one_held(&mut rt.state);
    append(&mut rt, "2");
    reply(&mut rt, Answer::Overwrite);
    arrive(&mut rt, written);
    run_all_jobs(&mut rt);
    assert_eq!(rt.state.dialog, None);
    assert_eq!(fs::read(&a).expect("reads"), b"a12");
}

#[test]
fn overwrite_asks_once_when_the_file_is_back_at_what_the_user_knows() {
    // What the question was about, and what the edits were made to.
    for back in ["theirs", "a"] {
        for is_told in [false, true] {
            let (a, _) = two_files("back");
            let mut rt = held(&a);
            append(&mut rt, "1");
            changed_outside(&mut rt, &a, "theirs");
            for text in ["newer", back] {
                if is_told {
                    changed_outside(&mut rt, &a, text);
                } else {
                    fs::write(&a, text).expect("write");
                }
            }
            reply(&mut rt, Answer::Overwrite);
            run_all_jobs(&mut rt);
            assert_eq!(fs::read(&a).expect("reads"), b"a1", "{back}, {is_told}");
            assert_eq!(rt.state.dialog, None);
        }
    }
}

#[test]
fn a_file_on_its_way_opens_although_the_shown_one_is_closed() {
    let (a, b) = two_files("on-its-way");
    let c = b.with_file_name("c.md");
    fs::write(&c, "c").expect("write");
    let c = open_files::resolve(&c);
    let mut rt = held(&a);
    rt.state.join(b);
    leave(&mut rt, Next::Open(c.clone()));
    leave(&mut rt, Next::Close(a));
    run_all_jobs(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(c.as_path()));
    assert!(rt.state.request.is_empty());
}

#[test]
fn a_file_dropped_on_a_question_takes_the_place_of_what_it_asks_about() {
    let (mut rt, a, c) = dropping("on-question", false);
    leave(&mut rt, Next::Close(a.clone()));
    let dropped = c.clone();
    rt.update(move |s, tx| drop_open(s, &[dropped], tx));
    run_all_jobs(&mut rt);
    assert_eq!(rt.state.dialog, Some(unsaved(Next::Open(c.clone()))));
    assert_eq!(text_of(&rt), "a1");
    reply(&mut rt, Answer::Discard);
    run_all_jobs(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(c.as_path()));
}

#[test]
fn an_older_reading_does_not_take_a_question_about_a_change_away() {
    let (a, _) = two_files("older-told");
    let mut rt = held(&a);
    let older = load_file(&a).expect("loads");
    append(&mut rt, "1");
    save(&mut rt);
    fs::write(&a, "theirs").expect("write");
    run_jobs(&mut rt);
    let changed = Ok(None);
    assert_eq!(asked_change(&rt.state), changed.clone());
    rt.update(|s, tx| tell(s, tx, &a, older));
    assert_eq!(asked_change(&rt.state), changed);
}
