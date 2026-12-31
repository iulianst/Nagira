//! A shown file that another program made unreadable: what is no text there, and a file that cannot be read at all.

use std::sync::mpsc;
use std::time::Duration;

use super::*;
use crate::files::LoadRequest;
use crate::io::Job;
use crate::watch::Look;

/// Another program writes something that is no text into the shown file, which is told in a message. That is closed.
fn garbled(rt: &mut Runtime<State>, path: &Path) {
    fs::write(path, b"\xffq").expect("write");
    rt.update(|s, tx| is_told(s, tx, path));
    assert!(matches!(rt.state.dialog, Some(Dialog::Error(_))));
    rt.update(|s, _| close_dialog(s));
    assert_eq!(rt.state.dialog, None);
}

fn is_dirty(rt: &Runtime<State>) -> bool {
    rt.state.doc.as_ref().is_some_and(Document::is_dirty)
}

#[test]
fn a_page_whose_file_is_no_text_any_more_can_be_written_back() {
    for is_edited in [false, true] {
        let (a, _) = two_files("no-text-back");
        let mut rt = held(&a);
        if is_edited {
            append(&mut rt, "1");
            rt.update(|s, _| s.doc.as_mut().expect("a document").undo());
        }
        garbled(&mut rt, &a);
        assert!(is_dirty(&rt));
        save(&mut rt);
        run_jobs(&mut rt);
        assert_eq!(fs::read(&a).expect("reads"), b"\xffq", "it asks first");
        assert!(matches!(
            rt.state.dialog,
            Some(Dialog::Prompt(Prompt::Changed(_)))
        ));
        reply(&mut rt, Answer::Overwrite);
        run_jobs(&mut rt);
        assert_eq!(fs::read(&a).expect("reads"), b"a");
        assert!(!is_dirty(&rt));
        assert_eq!(rt.state.dialog, None);
    }
}

#[test]
fn leaving_a_page_whose_file_is_no_text_any_more_asks() {
    let (a, b) = two_files("no-text-leave");
    let mut rt = held(&a);
    garbled(&mut rt, &a);
    assert_eq!(ask_to_quit(&mut rt), QuitResponse::Defer);
    assert_eq!(rt.state.dialog, Some(unsaved(Next::Quit)));
    reply(&mut rt, Answer::Cancel);
    leave(&mut rt, Next::Open(b.clone()));
    run_jobs(&mut rt);
    assert_eq!(rt.state.dialog, Some(unsaved(Next::Open(b))));
    assert_eq!(text_of(&rt), "a");
}

#[test]
fn edits_that_may_go_are_asked_about_again_once_the_file_is_no_text() {
    let (a, b) = two_files("no-text-discard");
    let mut rt = held(&a);
    append(&mut rt, "1");
    leave(&mut rt, Next::Open(b.clone()));
    reply(&mut rt, Answer::Discard);
    // The other file has not been read yet.
    garbled(&mut rt, &a);
    run_jobs(&mut rt);
    assert_eq!(text_of(&rt), "a1");
    assert_eq!(rt.state.dialog, Some(unsaved(Next::Open(b.clone()))));
    reply(&mut rt, Answer::Discard);
    run_jobs(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(b.as_path()));
}

#[test]
fn edits_that_may_go_are_asked_about_again_however_the_file_is_found_to_be_no_text() {
    for by_save in [false, true] {
        let (a, b) = two_files("no-text-found");
        let mut rt = held(&a);
        append(&mut rt, "1");
        if by_save {
            save(&mut rt);
            append(&mut rt, "2");
        }
        leave(&mut rt, Next::Open(b));
        reply(&mut rt, Answer::Discard);
        let text = text_of(&rt).to_owned();
        if by_save {
            fs::write(&a, b"\xffq").expect("write");
        } else {
            changed_outside(&mut rt, &a, "theirs");
            fs::write(&a, b"\xffq").expect("write");
            rt.update(|s, tx| is_told(s, tx, &a));
        }
        run_jobs(&mut rt);
        assert_eq!(text_of(&rt), text, "{by_save}");
        assert_eq!(rt.state.shown_path(), Some(a.as_path()));
        assert!(rt.state.dialog.is_some());
    }
}

#[test]
fn edits_that_may_go_are_asked_about_again_also_after_a_save_that_could_not_read_the_file() {
    let (a, b) = two_files("no-text-unread");
    let mut rt = held(&a);
    append(&mut rt, "1");
    fs::remove_file(&a).expect("removes");
    fs::create_dir(&a).expect("a folder, which cannot be read");
    save(&mut rt);
    run_jobs(&mut rt);
    reply(&mut rt, Answer::Cancel);
    leave(&mut rt, Next::Open(b.clone()));
    reply(&mut rt, Answer::Discard);
    // The other file has not been read yet.
    fs::remove_dir(&a).expect("removes");
    garbled(&mut rt, &a);
    run_jobs(&mut rt);
    assert_eq!(text_of(&rt), "a1");
    assert_eq!(rt.state.dialog, Some(unsaved(Next::Open(b))));
}

#[test]
fn a_file_that_has_the_text_again_is_not_unsaved() {
    let (a, _) = two_files("no-text-again");
    let mut rt = held(&a);
    garbled(&mut rt, &a);
    changed_outside(&mut rt, &a, "a");
    assert!(!is_dirty(&rt));
    assert_eq!(rt.state.dialog, None);
}

#[test]
fn a_new_text_after_something_that_is_no_text_asks_before_it_replaces_the_page() {
    let (a, _) = two_files("no-text-new");
    let mut rt = held(&a);
    garbled(&mut rt, &a);
    changed_outside(&mut rt, &a, "theirs");
    assert!(matches!(
        rt.state.dialog,
        Some(Dialog::Prompt(Prompt::Changed(_)))
    ));
    assert_eq!(text_of(&rt), "a");
    reply(&mut rt, Answer::Reload);
    run_jobs(&mut rt);
    assert_eq!(text_of(&rt), "theirs");
    assert!(!is_dirty(&rt));
}

/// The app with a watch that reports to the test, and a file that cannot be read, since a folder has its name.
fn unread(name: &str) -> (Runtime<State>, PathBuf, mpsc::Receiver<Look>) {
    let (a, _) = two_files(name);
    let mut rt = held(&a);
    let (reports, looks) = mpsc::channel();
    let watch = Watch::spawn(move |_, look| {
        let _ = reports.send(look);
    });
    let watch = watch.expect("a watch");
    fs::remove_file(&a).expect("removes");
    fs::create_dir(&a).expect("a folder");
    watch.target(Some(&a));
    rt.state.watch = Some(watch);
    (rt, a, looks)
}

/// The app with a watch whose looks the test takes itself.
fn watched(name: &str) -> (Runtime<State>, PathBuf) {
    let (a, _) = two_files(name);
    let mut rt = held(&a);
    rt.state.watch = Some(silent_watch());
    (rt, a)
}

fn looks() -> impl Iterator<Item = Look> {
    std::iter::successors(Some(Look::default()), |look| look.next())
}

fn take_look(rt: &mut Runtime<State>, path: &Path, look: Look) {
    let job = Job::Load(LoadRequest::look_of(path.to_path_buf(), look));
    rt.update(|s, tx| io::arrive(s, tx, io::run_here(job)));
}

#[test]
fn a_file_that_cannot_be_read_is_looked_at_again_until_it_can() {
    let (mut rt, a, looks) = unread("locked");
    take_look(&mut rt, &a, Look::default());
    assert_eq!(rt.state.dialog, None);
    assert!(!is_dirty(&rt));
    fs::remove_dir(&a).expect("removes");
    fs::write(&a, "theirs").expect("write");
    let look = looks.recv_timeout(Duration::from_secs(10)).expect("a look");
    take_look(&mut rt, &a, look);
    assert_eq!(text_of(&rt), "theirs");
    assert_eq!(rt.state.dialog, None);
}

#[test]
fn the_looks_at_a_file_that_cannot_be_read_end_with_a_message() {
    let (mut rt, a, _looks) = unread("locked-for-long");
    let looks: Vec<Look> = looks().collect();
    let last = looks.len() - 1;
    assert_eq!(last, 5);
    for (number, look) in looks.into_iter().enumerate() {
        take_look(&mut rt, &a, look);
        assert_eq!(rt.state.dialog.is_some(), number == last, "{number}");
        assert!(!is_dirty(&rt));
    }
}

#[test]
fn a_file_that_is_half_written_for_a_moment_asks_nothing() {
    let (mut rt, a) = watched("half");
    let theirs = "their \u{e9}".as_bytes();
    // Each look finds more of it, cut in the middle of a letter.
    for (half, look) in [&theirs[..7], b"their text \xc3"].into_iter().zip(looks()) {
        fs::write(&a, half).expect("write");
        take_look(&mut rt, &a, look);
        assert_eq!(rt.state.dialog, None);
    }
    fs::write(&a, theirs).expect("write");
    take_look(&mut rt, &a, Look::default());
    assert_eq!(text_of(&rt), "their \u{e9}");
    assert_eq!(rt.state.dialog, None);
    assert!(!is_dirty(&rt));
}

#[test]
fn something_that_is_no_text_counts_once_two_looks_find_the_same() {
    let (mut rt, a) = watched("no-text-twice");
    for (number, look) in looks().take(2).enumerate() {
        fs::write(&a, b"\xffq").expect("write");
        take_look(&mut rt, &a, look);
        assert!(is_dirty(&rt));
        assert_eq!(rt.state.dialog.is_some(), number == 1);
    }
}

#[test]
fn something_that_is_no_text_and_changes_all_the_time_counts_after_the_last_look() {
    let (mut rt, a) = watched("no-text-changes");
    let last = looks().count() - 1;
    for (number, look) in looks().enumerate() {
        fs::write(&a, [0xff, b'0' + number as u8]).expect("write");
        take_look(&mut rt, &a, look);
        assert!(is_dirty(&rt));
        assert_eq!(rt.state.dialog.is_some(), number == last, "{number}");
    }
}

#[test]
fn leaving_between_two_looks_at_something_that_is_no_text_asks() {
    for is_quit in [false, true] {
        for is_fine in [false, true] {
            let (mut rt, a) = watched("no-text-between");
            let b = a.with_file_name("b.md");
            fs::write(&a, b"\xffq").expect("write");
            take_look(&mut rt, &a, Look::default());
            assert_eq!(rt.state.dialog, None);
            let next = if is_quit {
                Next::Quit
            } else {
                Next::Open(b.clone())
            };
            if is_quit {
                assert_eq!(ask_to_quit(&mut rt), QuitResponse::Defer);
            } else {
                leave(&mut rt, next.clone());
            }
            assert_eq!(rt.state.dialog, Some(unsaved(next.clone())));
            if !is_fine {
                let second = Look::default().next().expect("a second look");
                take_look(&mut rt, &a, second);
                rt.update(|s, _| close_dialog(s));
                assert_eq!(rt.state.dialog, Some(unsaved(next)));
                assert_eq!(text_of(&rt), "a");
                continue;
            }
            fs::write(&a, "theirs").expect("write");
            take_look(&mut rt, &a, Look::default());
            run_jobs(&mut rt);
            assert_eq!(rt.state.dialog, None);
            if is_quit {
                assert!(rt.state.request.has_quit);
            } else {
                assert_eq!(rt.state.shown_path(), Some(b.as_path()));
            }
        }
    }
}

#[test]
fn a_file_that_arrives_between_two_looks_asks_before_it_replaces_the_page() {
    let (mut rt, a) = watched("no-text-arrives");
    let b = a.with_file_name("b.md");
    append(&mut rt, "1");
    leave(&mut rt, Next::Open(b.clone()));
    reply(&mut rt, Answer::Discard);
    fs::write(&a, b"\xffq").expect("write");
    take_look(&mut rt, &a, Look::default());
    run_jobs(&mut rt);
    assert_eq!(text_of(&rt), "a1");
    assert_eq!(rt.state.dialog, Some(unsaved(Next::Open(b))));
}

#[cfg(windows)]
#[test]
fn a_file_that_is_locked_for_a_moment_is_shown_after_it() {
    use std::io::Write;
    use std::os::windows::fs::OpenOptionsExt;

    let (a, _) = two_files("locked-really");
    let mut rt = held(&a);
    crate::setup(&mut rt.state, std::sync::Arc::new(|| {}));
    // Lets the watch begin.
    std::thread::sleep(Duration::from_millis(500));
    let lock = fs::OpenOptions::new().write(true).share_mode(0).open(&a);
    let mut lock = lock.expect("a lock");
    lock.write_all(b"theirs").expect("write");
    lock.sync_all().expect("write");
    std::thread::sleep(Duration::from_millis(700));
    rt.update(|s, tx| {
        crate::poll(s, 0.0, tx);
    });
    assert_eq!((text_of(&rt), rt.state.dialog.is_none()), ("a", true));
    drop(lock);
    for _ in 0..1_000 {
        if text_of(&rt) == "theirs" {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        rt.update(|s, tx| {
            crate::poll(s, 0.0, tx);
        });
    }
    assert_eq!(text_of(&rt), "theirs");
    assert_eq!(rt.state.dialog, None);
}
