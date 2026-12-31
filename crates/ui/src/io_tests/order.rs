//! What the file was found to have, in orders of saves, looks and answers that once went wrong.

use super::*;
use crate::files::LoadRequest;
use crate::io::Job;

/// The watcher asks for a look at the file at `path`, which waits with the other jobs.
fn look(rt: &mut Runtime<State>, path: &Path) {
    let job = Job::Load(LoadRequest::look(path.to_path_buf()));
    rt.update(|s, tx| s.submit(tx, job));
}

/// Another program writes `text`, and what the look at it found is known.
fn found(rt: &mut Runtime<State>, path: &Path, text: &str) {
    changed_outside(rt, path, text);
}

fn undo(rt: &mut Runtime<State>) {
    rt.update(|s, _| s.doc.as_mut().expect("a document").undo());
}

/// What the job that waits longest found reaches the app.
fn end_one(rt: &mut Runtime<State>) {
    let done = io::end_one_held(&rt.state).expect("a job");
    rt.update(|s, tx| io::apply(s, tx, done));
}

fn is_dirty(rt: &Runtime<State>) -> bool {
    rt.state.doc.as_ref().is_some_and(Document::is_dirty)
}

/// The app with a save of `a1` under way and a question about `theirs`, but the file is back at `a`.
fn back_behind_a_question(name: &str) -> (Runtime<State>, PathBuf) {
    let (a, _) = two_files(name);
    let mut rt = held(&a);
    append(&mut rt, "1");
    save(&mut rt);
    found(&mut rt, &a, "theirs");
    assert_eq!(asked_change(&rt.state), Ok(None));
    fs::write(&a, "a").expect("write");
    (rt, a)
}

#[test]
fn a_question_about_a_change_goes_with_the_last_edit() {
    for is_quit in [false, true] {
        let (mut rt, a) = back_behind_a_question("last-edit");
        if is_quit {
            ask_to_quit(&mut rt);
            reply(&mut rt, Answer::Cancel);
            found(&mut rt, &a, "theirs");
            fs::write(&a, "a").expect("write");
        }
        end_one(&mut rt);
        assert_eq!(fs::read(&a).expect("reads"), b"a1");
        assert!(!is_dirty(&rt));
        assert_eq!(rt.state.dialog, None, "{is_quit}");
    }
}

#[test]
fn an_earlier_save_is_an_own_text_while_a_later_one_is_under_way() {
    let (mut rt, a) = back_behind_a_question("own");
    append(&mut rt, "2");
    reply(&mut rt, Answer::Overwrite);
    end_one(&mut rt);
    assert_eq!(fs::read(&a).expect("reads"), b"a1");
    rt.update(|s, tx| is_told(s, tx, &a));
    assert_eq!(rt.state.dialog, None);
    run_jobs(&mut rt);
    run_jobs(&mut rt);
    assert_eq!(rt.state.dialog, None);
    assert_eq!(fs::read(&a).expect("reads"), b"a12");
    assert!(!is_dirty(&rt));
}

#[test]
fn a_save_that_fails_does_not_hide_what_an_earlier_one_wrote() {
    let (mut rt, a) = back_behind_a_question("hidden");
    append(&mut rt, "2");
    reply(&mut rt, Answer::Overwrite);
    found(&mut rt, &a, "a");
    end_one(&mut rt);
    assert_eq!(fs::read(&a).expect("reads"), b"a1");
    let set_read_only = |is_read_only| {
        let mut rights = fs::metadata(&a).expect("it is there").permissions();
        rights.set_readonly(is_read_only);
        fs::set_permissions(&a, rights).expect("rights");
    };
    set_read_only(true);
    end_one(&mut rt);
    set_read_only(false);
    assert!(matches!(rt.state.dialog, Some(Dialog::Error(_))));
    rt.update(|s, _| close_dialog(s));
    assert_eq!(rt.state.dialog, None);
    undo(&mut rt);
    undo(&mut rt);
    assert_eq!(text_of(&rt), "a");
    assert_eq!(ask_to_quit(&mut rt), QuitResponse::Defer);
    assert_eq!(rt.state.dialog, Some(unsaved(Next::Quit)));
}

#[test]
fn after_a_reload_no_older_text_is_shown_first() {
    let (a, _) = two_files("older-first");
    let mut rt = held(&a);
    append(&mut rt, "1");
    found(&mut rt, &a, "theirs");
    let older = io::look(&a);
    reply(&mut rt, Answer::Reload);
    fs::write(&a, "newest").expect("write");
    rt.update(|s, tx| io::arrive(s, tx, older));
    assert_eq!(text_of(&rt), "a1");
    run_jobs(&mut rt);
    assert_eq!(text_of(&rt), "newest");
    assert_eq!(rt.state.dialog, None);
}

#[test]
fn a_write_right_after_a_save_is_shown() {
    for theirs in ["theirs", "a"] {
        let (a, _) = two_files("right-after");
        let mut rt = held(&a);
        append(&mut rt, "1");
        save(&mut rt);
        let written = io::end_one_held(&rt.state).expect("a save");
        fs::write(&a, theirs).expect("write");
        look(&mut rt, &a);
        rt.update(|s, tx| io::apply(s, tx, written));
        run_jobs(&mut rt);
        assert_eq!(rt.state.dialog, None, "{theirs}");
        assert_eq!(text_of(&rt), theirs);
        assert!(!is_dirty(&rt));
    }
}

#[test]
fn a_text_chosen_with_overwrite_stays_until_it_is_written() {
    let (a, _) = two_files("chosen");
    let mut rt = held(&a);
    append(&mut rt, "1");
    found(&mut rt, &a, "theirs");
    reply(&mut rt, Answer::Cancel);
    undo(&mut rt);
    save(&mut rt);
    run_jobs(&mut rt);
    reply(&mut rt, Answer::Overwrite);
    found(&mut rt, &a, "a");
    found(&mut rt, &a, "newer");
    assert_eq!(text_of(&rt), "a");
    assert_eq!(asked_change(&rt.state), Ok(None));
}

#[test]
fn a_look_during_a_reload_is_not_forgotten() {
    for is_edited in [false, true] {
        let (a, _) = two_files("look-reload");
        let mut rt = held(&a);
        append(&mut rt, "1");
        found(&mut rt, &a, "theirs");
        reply(&mut rt, Answer::Reload);
        found(&mut rt, &a, "a");
        if !is_edited {
            undo(&mut rt);
            assert!(!is_dirty(&rt));
        }
        found(&mut rt, &a, "newer");
        assert_eq!(rt.state.dialog, None);
        if is_edited {
            undo(&mut rt);
            assert!(is_dirty(&rt), "the file has something else");
        }
        // This ends the reload.
        save(&mut rt);
        run_jobs(&mut rt);
        if is_edited {
            assert_eq!(asked_change(&rt.state), Ok(None));
        } else {
            assert_eq!(rt.state.dialog, None);
            assert_eq!(text_of(&rt), "newer");
        }
    }
}

#[test]
fn a_file_that_is_gone_when_it_is_read_again_is_struck_through() {
    let (a, _) = two_files("gone-again");
    let mut rt = held(&a);
    append(&mut rt, "1");
    found(&mut rt, &a, "theirs");
    reply(&mut rt, Answer::Reload);
    fs::remove_file(&a).expect("it goes");
    look(&mut rt, &a);
    assert!(io::end_one_held(&rt.state).is_some_and(|done| {
        rt.update(|s, tx| io::apply(s, tx, done));
        io::end_one_held(&rt.state).is_none()
    }));
    assert!(rt.state.files[0].missing);
    assert!(matches!(rt.state.dialog, Some(Dialog::Error(_))));
    rt.update(|s, _| close_dialog(s));
    assert_eq!(asked_change(&rt.state), Ok(None));
    assert_eq!(text_of(&rt), "a1");
}
