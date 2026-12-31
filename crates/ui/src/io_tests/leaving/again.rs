//! What the user does while the shown file is read again, or another one that takes its place.

use super::*;

#[test]
fn edits_stay_when_a_second_file_is_chosen_and_the_question_about_it_is_cancelled() {
    for is_reload in [false, true] {
        // The first file is there before the question is answered, or after it.
        for is_read in [false, true] {
            let what = format!("{is_reload}, {is_read}");
            let (mut rt, a, c) = dropping("second", is_reload);
            leave(&mut rt, Next::Open(c.clone()));
            if is_read {
                run_all_jobs(&mut rt);
            }
            assert_eq!(rt.state.dialog, Some(unsaved(Next::Open(c))), "{what}");
            reply(&mut rt, Answer::Cancel);
            run_all_jobs(&mut rt);
            assert_eq!(rt.state.dialog, None, "{what}");
            assert_eq!(text_of(&rt), "a1", "{what}");
            assert_eq!(rt.state.shown_path(), Some(a.as_path()), "{what}");
            assert!(rt.state.doc.as_ref().is_some_and(Document::is_dirty));
        }
    }
}

#[test]
fn a_file_that_cannot_be_read_once_more_leaves_no_question_about_edits() {
    let (mut rt, a, _) = dropping("once-more", true);
    let read = io::end_one_held(&rt.state);
    arrive(&mut rt, read);
    fs::write(&a, [0xff]).expect("write");
    rt.update(|s, tx| is_told(s, tx, &a));
    run_all_jobs(&mut rt);
    assert_eq!(text_of(&rt), "theirs");
    rt.update(|s, _| close_dialog(s));
    assert_eq!(rt.state.dialog, None);
}

#[test]
fn a_text_typed_over_an_older_one_is_not_saved_over_the_newer_file() {
    let (mut rt, a, c) = dropping("stays-older", true);
    let read = io::end_one_held(&rt.state);
    arrive(&mut rt, read);
    append(&mut rt, "2");
    fs::write(&a, "theirs too").expect("write");
    leave(&mut rt, Next::Open(c));
    reply(&mut rt, Answer::Cancel);
    rt.update(|s, tx| is_told(s, tx, &a));
    reply(&mut rt, Answer::Cancel);
    rt.update(|s, _| s.doc.as_mut().expect("a document").undo());
    assert_eq!(text_of(&rt), "theirs");
    assert!(rt.state.doc.as_ref().is_some_and(Document::is_dirty));
    save(&mut rt);
    run_all_jobs(&mut rt);
    assert_eq!(asked_change(&rt.state), Ok(None));
    assert_eq!(fs::read_to_string(&a).expect("it reads"), "theirs too");
}
