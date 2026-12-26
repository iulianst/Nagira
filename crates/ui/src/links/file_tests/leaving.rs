//! Links to files while there are unsaved edits, or while another file is on its way.

use super::*;
use crate::tests::helpers::asked_change;

#[test]
fn unsaved_edits_are_asked_about_first() {
    let text = long("start", "[a](b.md#x)");
    let docs = folder("asks", &[("a.md", &text), ("b.md", &long("start", "# X"))]);
    let a = docs.join("a.md");
    let edited = format!("{text}!");
    for (reply, is_saved) in [
        (Answer::Cancel, false),
        (Answer::Save, true),
        (Answer::Discard, false),
    ] {
        fs::write(&a, &text).expect("it writes");
        let mut rt = showing(&a);
        type_at_the_end(&mut rt);
        rt.update(|s, tx| tx.scroll_key_to(crate::view::item_key(s, 201), 0.0));
        settle(&mut rt);
        click(&mut rt, "a");
        assert!(is_asked(&rt));
        let before = below_the_top(&rt, "a");
        answer(&mut rt, reply);
        assert_eq!(rt.state.dialog, None);
        if reply == Answer::Cancel {
            assert_eq!(text_of(&rt), edited);
            assert!(is_dirty(&rt));
            assert!((below_the_top(&rt, "a") - before).abs() < 0.5);
        } else {
            assert_eq!(rt.state.shown_path(), Some(docs.join("b.md").as_path()));
            assert!(below_the_top(&rt, "X").abs() < 1.0);
        }
        let on_disk = fs::read_to_string(&a).expect("it reads");
        assert_eq!(on_disk, if is_saved { &edited } else { &text }.as_str());
    }
}

#[test]
fn edits_stay_when_the_file_does_not_open() {
    let docs = folder("stay", &[("a.md", "[a](b.md#x)"), ("b.md", "# X")]);
    let b = docs.join("b.md");
    let mut rt = held(&docs.join("a.md"));
    type_at_the_end(&mut rt);
    click(&mut rt, "a");
    rt.update(io::run_held);
    settle(&mut rt);
    assert!(is_asked(&rt));
    fs::remove_file(&b).expect("it goes");
    answer(&mut rt, Answer::Discard);
    run_jobs(&mut rt);
    assert_eq!(failure(&rt), Some((Message::FileNotFound, "b.md#x")));
    assert_eq!(text_of(&rt), "[a](b.md#x)!");
    assert!(is_dirty(&rt));
    // It is not text.
    fs::write(&b, [0xff, 0xfe, 0xff]).expect("it writes");
    rt.update(|s, _| s.dialog = None);
    click(&mut rt, "a");
    rt.update(io::run_held);
    answer(&mut rt, Answer::Discard);
    run_jobs(&mut rt);
    assert_eq!(
        failure(&rt).map(|(what, _)| what),
        Some(Message::OpenFailed)
    );
    assert!(is_dirty(&rt));
}

#[test]
fn a_later_choice_drops_the_heading() {
    let far = long("start", "# X");
    let docs = folder(
        "later",
        &[
            ("a.md", "[a](b.md#x) [c](c.md)"),
            ("b.md", &far),
            ("c.md", &far),
        ],
    );
    let (b, c) = (docs.join("b.md"), docs.join("c.md"));
    // Before and after it is known what the first is.
    for steps in [0, 1] {
        for is_link in [false, true] {
            let mut rt = held(&docs.join("a.md"));
            rt.state.join(c.clone());
            click(&mut rt, "a");
            for _ in 0..steps {
                rt.update(io::run_held);
            }
            if is_link {
                click(&mut rt, "c");
            } else {
                let next = Next::Show(c.clone());
                rt.update(move |s, tx| edits::leave_or_run(s, tx, next));
            }
            run_jobs(&mut rt);
            assert_eq!(rt.state.shown_path(), Some(c.as_path()));
            assert!(rt.state.scroll_y.abs() < 0.5, "{steps}, {is_link}");
            assert_eq!(rt.state.index_of(&b), None);
        }
    }
    // Edits made while it loads are asked about.
    let mut rt = held(&docs.join("a.md"));
    click(&mut rt, "a");
    rt.update(io::run_held);
    type_at_the_end(&mut rt);
    run_jobs(&mut rt);
    assert!(is_asked(&rt));
    answer(&mut rt, Answer::Discard);
    run_jobs(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(b.as_path()));
    assert!(below_the_top(&rt, "X").abs() < 1.0);
}

/// Another file waits until the edits are written, or until the file is read again. The link is what was asked for last.
#[test]
fn a_link_takes_the_place_of_a_file_that_waits() {
    let files = [("a.md", "[a](b.md)"), ("b.md", "b"), ("c.md", "c")];
    for is_reload in [false, true] {
        let docs = folder("waits", &files);
        let (a, b, c) = (docs.join("a.md"), docs.join("b.md"), docs.join("c.md"));
        let mut rt = held(&a);
        type_at_the_end(&mut rt);
        let next = Next::Open(c.clone());
        rt.update(move |s, tx| edits::leave_or_run(s, tx, next));
        if is_reload {
            fs::write(&a, "theirs").expect("it writes");
        }
        answer(&mut rt, Answer::Save);
        if is_reload {
            rt.update(io::run_held);
            settle(&mut rt);
            let changed = Ok(Some(Next::Open(c)));
            assert_eq!(asked_change(&rt.state), changed);
            answer(&mut rt, Answer::Reload);
        }
        click(&mut rt, "a");
        run_jobs(&mut rt);
        assert_eq!(rt.state.dialog, None, "{is_reload}");
        assert_eq!(rt.state.shown_path(), Some(b.as_path()), "{is_reload}");
        let text = if is_reload { "theirs" } else { "[a](b.md)!" };
        assert_eq!(fs::read_to_string(&a).expect("it reads"), text);
    }
}

#[test]
fn a_file_closed_after_the_click_does_not_come_back() {
    let files = [("a.md", "[a](b.md) [c](a.md)"), ("b.md", "b")];
    for (link, is_reload) in [("a", false), ("a", true), ("c", false)] {
        let docs = folder("closed", &files);
        let (a, b) = (docs.join("a.md"), docs.join("b.md"));
        let mut rt = held(&a);
        let closed = if link == "a" { b.clone() } else { a.clone() };
        if link == "a" {
            rt.state.join(b.clone());
        }
        if is_reload {
            type_at_the_end(&mut rt);
        }
        click(&mut rt, link);
        if is_reload {
            rt.update(io::run_held);
            settle(&mut rt);
            fs::write(&a, "theirs").expect("it writes");
            answer(&mut rt, Answer::Save);
            rt.update(io::run_held);
            settle(&mut rt);
            answer(&mut rt, Answer::Reload);
        }
        let next = Next::Close(closed.clone());
        rt.update(move |s, tx| edits::leave_or_run(s, tx, next));
        run_jobs(&mut rt);
        assert_eq!(rt.state.dialog, None, "{link}, {is_reload}");
        assert_eq!(rt.state.index_of(&closed), None, "{link}, {is_reload}");
    }
}

#[test]
fn a_heading_that_is_clicked_later_keeps_the_page() {
    let files = [("a.md", "[a](b.md) [x](#x)\n\n# X"), ("b.md", "b")];
    // While the first is looked up, and while it is read.
    for steps in [0, 1] {
        let docs = folder("heading", &files);
        let a = docs.join("a.md");
        let mut rt = held(&a);
        click(&mut rt, "a");
        for _ in 0..steps {
            rt.update(io::run_held);
        }
        click(&mut rt, "x");
        run_jobs(&mut rt);
        assert_eq!(rt.state.shown_path(), Some(a.as_path()), "{steps}");
        assert_eq!(rt.state.files.len(), 1, "{steps}");
    }
}
