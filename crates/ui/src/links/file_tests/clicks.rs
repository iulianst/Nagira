//! Clicks that follow quickly on one that opens a file.

use super::*;

/// Where the button `key` of the prompt will be.
fn button_place(file: &Path, key: &str) -> (f32, f32) {
    let mut rt = showing(file);
    type_at_the_end(&mut rt);
    rt.update(|s, tx| edits::leave_or_run(s, tx, Next::Quit));
    settle(&mut rt);
    centre(rect_of(&rt, key))
}

#[test]
fn a_double_click_on_a_link_to_a_file_answers_no_prompt() {
    let text = link_lines("b.md");
    let docs = folder("double", &[("a.md", &text), ("b.md", "b")]);
    let a = docs.join("a.md");
    let (x, y) = button_place(&a, "prompt-Save");
    let discard = button_place(&a, "prompt-Discard");
    for (at, held) in [
        ((x, y), 0.05),
        (discard, 0.05),
        (discard, 0.8),
        ((x, y + 100.0), 0.05),
    ] {
        let mut rt = showing(&a);
        type_at_the_end(&mut rt);
        click_once(&mut rt, at);
        assert!(is_asked(&rt), "{at:?}");
        click_again(&mut rt, at, held, 0.0);
        assert!(is_asked(&rt), "{at:?}");
        assert_eq!(text_of(&rt), format!("{text}!"));
        assert_eq!(fs::read_to_string(&a).expect("it reads"), text);
    }
    // A click of its own answers it.
    let mut rt = showing(&a);
    type_at_the_end(&mut rt);
    click_once(&mut rt, discard);
    rt.frame(1.0);
    click_once(&mut rt, discard);
    settle(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(docs.join("b.md").as_path()));
}

#[test]
fn a_double_click_on_a_link_presses_nothing_in_the_file_that_opens() {
    let b = format!(
        "# X\n\n{}",
        "- [ ] [wwwwwwwwwwwwwwww](https://a.b)\n".repeat(60)
    );
    let docs = folder(
        "double-open",
        &[("a.md", &link_lines("b.md#x")), ("b.md", &b)],
    );
    let b_path = docs.join("b.md");
    for mode in [Mode::Read, Mode::Edit] {
        // The boxes are at the left, and the links right of them.
        let left = {
            let mut rt = showing(&docs.join("a.md"));
            rt.state.file_modes.set(&b_path, Mode::Read);
            let from = centre(links_of(&rt)[0].rect);
            click_once(&mut rt, from);
            let elements = rt.elements();
            let boxes = elements.iter().filter(|e| e.role == "checkbox");
            centre(boxes.clone().nth(8).expect("a box").rect)
        };
        for x in [left.0, left.0 + 60.0] {
            for (held, pulled) in [(0.05, 0.0), (1.0, 60.0)] {
                let what = format!("{mode:?}, {x}, {held}");
                let mut rt = showing(&docs.join("a.md"));
                rt.state.file_modes.set(&b_path, mode);
                click_once(&mut rt, (x, left.1));
                assert_eq!(rt.state.shown_path(), Some(b_path.as_path()), "{what}");
                let before = (mode == Mode::Edit).then(|| caret(&rt));
                assert!(before.is_none_or(|at| at == 2), "{what}: {before:?}");
                click_again(&mut rt, (x, left.1), held, pulled);
                settle(&mut rt);
                assert_eq!(text_of(&rt), b, "{what}");
                assert!(rt.take_url_requests().is_empty(), "{what}");
                if mode == Mode::Edit {
                    assert_eq!(Some(caret(&rt)), before, "{what}");
                }
                assert_eq!(fs::read_to_string(&b_path).expect("it reads"), b);
                // A click of its own works again.
                rt.frame(1.0);
                click_once(&mut rt, (x, left.1));
                settle(&mut rt);
                let is_box = x < left.0 + 1.0;
                assert_eq!(text_of(&rt) != b, is_box, "{what}");
                if mode == Mode::Edit && !is_box {
                    assert_ne!(Some(caret(&rt)), before, "{what}");
                }
                fs::write(&b_path, &b).expect("it writes");
            }
        }
    }
}

/// Each click of a row of quick ones is the rest of the one before it, however long the row gets.
#[test]
fn a_row_of_quick_clicks_on_a_link_presses_nothing_else() {
    let text = link_lines("b.md");
    let boxes = "- [ ] wwwwwwwwwwwwwwww\n".repeat(60);
    let docs = folder("row", &[("a.md", &text), ("b.md", &boxes)]);
    let (a, b) = (docs.join("a.md"), docs.join("b.md"));
    let discard = button_place(&a, "prompt-Discard");
    let a_box = {
        let rt = showing(&b);
        let elements = rt.elements();
        let mut found = elements.iter().filter(|e| e.role == "checkbox");
        centre(found.nth(8).expect("a box").rect)
    };
    for (gap, clicks) in [(0.2, 4), (0.35, 3), (0.35, 6)] {
        let what = format!("{gap}, {clicks}");
        let mut rt = showing(&a);
        type_at_the_end(&mut rt);
        for _ in 0..clicks {
            click_once(&mut rt, discard);
            rt.frame(gap);
        }
        assert!(is_asked(&rt), "{what}");
        assert_eq!(text_of(&rt), format!("{text}!"), "{what}");

        let mut rt = showing(&a);
        rt.state.file_modes.set(&b, Mode::Edit);
        for _ in 0..clicks {
            click_once(&mut rt, a_box);
            rt.frame(gap);
        }
        assert_eq!(rt.state.shown_path(), Some(b.as_path()), "{what}");
        assert_eq!(text_of(&rt), boxes, "{what}");
        // One after a pause is a click of its own.
        rt.frame(1.0);
        click_once(&mut rt, a_box);
        assert_ne!(text_of(&rt), boxes, "{what}");
    }
}
