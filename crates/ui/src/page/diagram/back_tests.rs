//! Undo, redo and a change on disk with a part selected.

use nagira_markdown::flowchart::ChartPart::{self, Arrow, Box};
use rune::{Ime, Key, Runtime};

use super::super::keys::tests::{press, press_with, shift};
use super::super::on_block::tests::{go, letter, place};
use super::super::tests::{assert_focused, page, put_caret, rect_of, text};
use super::tests::{click_part, drawn, part_of, part_rect, tall_chart, wait};
use super::*;
use crate::Loaded;
use crate::dialog::Next;
use crate::document::undo::Way;
use crate::files::run_next;
use crate::tests::helpers::{centre, drag, primary, settle};

fn document(code: &str) -> String {
    format!("a\n\n```mermaid\nflowchart LR\n{code}\n```\n\nb\n")
}

/// The text of the field with `|` at the caret, if it is open.
fn open(rt: &Runtime<State>) -> Option<String> {
    let page = page(rt);
    let edit = &page.active.edit;
    let mut shown = edit.text.clone();
    shown.insert(edit.focus, '|');
    page.is_text_open().then_some(shown)
}

/// Checks the code, the part that is selected and its open text.
fn check(rt: &Runtime<State>, code: &str, part: ChartPart, shown: Option<&str>) {
    assert_eq!(text(rt), document(code));
    assert_eq!(part_of(rt, 1), Some(part), "{code}");
    assert_eq!(open(rt).as_deref(), shown, "{code}");
    assert_focused(rt, code);
}

#[test]
fn undo_and_redo_in_a_diagram() {
    // In the text that is open.
    let mut rt = drawn(&document("A[One] --> B"));
    click_part(&mut rt, 1, Box(0));
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Left);
    letter(&mut rt, "x");
    letter(&mut rt, "y");
    press(&mut rt, Key::Home);
    go(&mut rt, Way::Undo);
    check(&rt, "A[One] --> B", Box(0), Some("On|e"));
    go(&mut rt, Way::Redo);
    check(&rt, "A[Onxye] --> B", Box(0), Some("Onxy|e"));
    go(&mut rt, Way::Undo);
    letter(&mut rt, "z");
    check(&rt, "A[Onze] --> B", Box(0), Some("Onz|e"));

    // A letter had opened it.
    let mut rt = drawn(&document("A[One] --> B"));
    click_part(&mut rt, 1, Box(0));
    letter(&mut rt, "x");
    go(&mut rt, Way::Undo);
    check(&rt, "A[One] --> B", Box(0), Some("One|"));
    go(&mut rt, Way::Redo);
    check(&rt, "A[Onex] --> B", Box(0), Some("Onex|"));
    // It is not open any more.
    press(&mut rt, Key::Escape);
    go(&mut rt, Way::Undo);
    check(&rt, "A[One] --> B", Box(0), None);
    go(&mut rt, Way::Redo);
    check(&rt, "A[Onex] --> B", Box(0), None);

    // Another text of the diagram.
    press(&mut rt, Key::Tab);
    letter(&mut rt, "y");
    press_with(&mut rt, Key::Tab, shift());
    press(&mut rt, Key::Enter);
    go(&mut rt, Way::Undo);
    check(&rt, "A[Onex] --> B", Box(1), None);
    go(&mut rt, Way::Redo);
    check(&rt, "A[Onex] --> B[By]", Box(1), None);

    // A box with the same number was deleted before.
    let mut rt = drawn(&document("A --> B[One]\nA --> C[Two]"));
    click_part(&mut rt, 1, Box(1));
    press(&mut rt, Key::Delete);
    wait(&mut rt);
    click_part(&mut rt, 1, Box(1));
    press(&mut rt, Key::Enter);
    letter(&mut rt, "x");
    go(&mut rt, Way::Undo);
    assert_eq!(open(&rt).as_deref(), Some("Two|"));
    go(&mut rt, Way::Undo);
    check(&rt, "A --> B[One]\nA --> C[Two]", Box(1), None);

    // An arrow of a list.
    let mut rt = drawn(&document("A & B --> C"));
    click_part(&mut rt, 1, Arrow(1));
    letter(&mut rt, "n");
    go(&mut rt, Way::Undo);
    check(&rt, "A & B --> C", Arrow(1), Some("|"));
    go(&mut rt, Way::Redo);
    check(&rt, "A & B\nA --> C\nB -->|n| C", Arrow(1), Some("n|"));

    // Elsewhere.
    let mut rt = drawn(&document("A[One] --> B"));
    put_caret(&mut rt, 1);
    letter(&mut rt, "x");
    click_part(&mut rt, 1, Box(0));
    press(&mut rt, Key::Enter);
    go(&mut rt, Way::Undo);
    assert_eq!(place(&rt), Where::Piece(0));
    assert_eq!(text(&rt), document("A[One] --> B"));
}

#[test]
fn what_waits_comes_back() {
    let mut rt = drawn(&document("A[One] --> B"));
    click_part(&mut rt, 1, Box(0));
    press(&mut rt, Key::Enter);
    letter(&mut rt, " ");
    press(&mut rt, Key::Home);
    press(&mut rt, Key::End);
    letter(&mut rt, "x");
    go(&mut rt, Way::Undo);
    check(&rt, "A[One] --> B", Box(0), Some("One |"));
    go(&mut rt, Way::Undo);
    check(&rt, "A[One] --> B", Box(0), Some("One|"));
}

#[test]
fn undo_scrolls_to_the_part() {
    let mut rt = drawn(&tall_chart());
    click_part(&mut rt, 1, Box(0));
    letter(&mut rt, "x");
    wait(&mut rt);
    for way in [Way::Undo, Way::Redo] {
        rt.wheel_xy(400.0, 300.0, 0.0, -3000.0);
        settle(&mut rt);
        go(&mut rt, way);
        wait(&mut rt);
        let [_, top, _, height] = part_rect(&rt, 1, Box(0));
        let [_, own_top, _, own_height] = rect_of(&rt, "doc");
        assert!(
            top >= own_top - 1.0 && top + height <= own_top + own_height + 1.0,
            "{way:?}"
        );
    }
}

/// The file has this text on the disk now.
pub(super) fn reload(rt: &mut Runtime<State>, text: String) {
    let loaded = Loaded {
        text,
        has_bom: false,
        items: Vec::new(),
    };
    rt.update(move |s: &mut State, _| s.reload_shown(loaded));
    settle(rt);
    wait(rt);
}

#[test]
fn a_change_on_disk() {
    let code = "A[One] --> B[Two]\nB --> C";
    for (part, changed, found) in [
        (
            Box(1),
            "A[First] --> B[Two]\nB --> C",
            Some((Box(1), "Tw |o")),
        ),
        (Box(1), "A[One] --> B[New]\nB --> C", Some((Box(1), "New|"))),
        // It has another number.
        (
            Box(1),
            "X\nA[One] --> B[Two]\nB --> C",
            Some((Box(2), "Tw |o")),
        ),
        (Box(1), "A[One] --> C", None),
        (
            Arrow(1),
            "A[One] --> B[Two]\nB -.-> C",
            Some((Arrow(1), "|")),
        ),
        // Another arrow is before it.
        (Arrow(1), "A[One] --> C\nA --> B[Two]\nB --> C", None),
        (Arrow(1), "A[One] --> B[Two]", None),
        (Box(1), "A[One] --> B[Two", None),
    ] {
        for is_open in [false, true] {
            let mut rt = drawn(&document(code));
            click_part(&mut rt, 1, part);
            if is_open {
                press(&mut rt, Key::Enter);
                press(&mut rt, Key::Left);
            }
            reload(&mut rt, document(changed));
            let what = format!("{part:?} in {changed}");
            assert_eq!(text(&rt), document(changed));
            assert_focused(&rt, &what);
            let Some((number, shown)) = found else {
                assert_eq!(place(&rt), Where::On(1), "{what}");
                continue;
            };
            assert_eq!(part_of(&rt, 1), Some(number), "{what}");
            let shown = shown.replace(' ', "");
            assert_eq!(open(&rt), is_open.then_some(shown), "{what}");
        }
    }
    // What waits stays, and goes with the text.
    let mut rt = drawn(&document(code));
    click_part(&mut rt, 1, Box(1));
    press(&mut rt, Key::Enter);
    letter(&mut rt, " ");
    reload(&mut rt, document("A[First] --> B[Two]\nB --> C"));
    assert_eq!(open(&rt).as_deref(), Some("Two |"));
    letter(&mut rt, "x");
    assert_eq!(text(&rt), document("A[First] --> B[Two x]\nB --> C"));
    // Nothing is selected in another block.
    reload(
        &mut rt,
        "a paragraph that is long enough for the place of the caret\n".to_owned(),
    );
    assert_eq!(place(&rt), Where::Piece(0));
    rt.key(primary('a'));
    settle(&mut rt);
}

#[test]
fn an_arrow_beside_a_deleted_one_is_not_taken_for_it() {
    let code = "C\nA -->|one| B\nA -->|two| B";
    for (part, changed) in [
        (Arrow(0), "C\nA -->|two| B"),
        // There are as many boxes and arrows as before.
        (Arrow(0), "C\nA -->|two| B\nD"),
        (Arrow(0), "C\nA -->|two| B\nA -->|one| B"),
        (Arrow(1), "B --> A\nA -->|one| B\nA -->|two| B"),
    ] {
        let mut rt = drawn(&document(code));
        click_part(&mut rt, 1, part);
        press(&mut rt, Key::Enter);
        reload(&mut rt, document(changed));
        assert_eq!((place(&rt), open(&rt)), (Where::On(1), None), "{changed}");
    }

    // Both are as they were.
    let mut rt = drawn(&document(code));
    click_part(&mut rt, 1, Arrow(1));
    press(&mut rt, Key::Enter);
    reload(&mut rt, document(&format!("{code}\nD")));
    assert_eq!(open(&rt).as_deref(), Some("two|"));

    // No other one is between these boxes.
    let mut rt = drawn(&document("A -->|one| B"));
    click_part(&mut rt, 1, Arrow(0));
    press(&mut rt, Key::Enter);
    reload(&mut rt, document("A -->|one| B\nB --> C"));
    assert_eq!(open(&rt).as_deref(), Some("one|"));
}

#[test]
fn the_text_of_another_part_stays_closed() {
    // A box with the same name in another diagram.
    let two = [document("A[One] --> B"), document("A[Two] --> B")].concat();
    let mut rt = drawn(&two);
    click_part(&mut rt, 3, Box(0));
    letter(&mut rt, "x");
    wait(&mut rt);
    click_part(&mut rt, 1, Box(0));
    press(&mut rt, Key::Enter);
    go(&mut rt, Way::Undo);
    assert_eq!(text(&rt), two);
    assert_eq!((part_of(&rt, 3), open(&rt)), (Some(Box(0)), None));

    // An arrow that had the number of a deleted one, between the same boxes.
    let code = "A -->|one| B\nA -->|two| B";
    let mut rt = drawn(&document(code));
    click_part(&mut rt, 1, Arrow(0));
    press(&mut rt, Key::Delete);
    wait(&mut rt);
    click_part(&mut rt, 1, Arrow(0));
    press(&mut rt, Key::Enter);
    assert_eq!(open(&rt).as_deref(), Some("two|"));
    go(&mut rt, Way::Undo);
    check(&rt, code, Arrow(0), None);
}

#[test]
fn nothing_is_selected_after_all_was_replaced() {
    let is_at_end = |rt: &Runtime<State>| {
        check(rt, "A[One] --> B", Box(0), Some("One|"));
        assert_eq!(page(rt).active.edit.range(), (3, 3));
    };
    let mut rt = drawn(&document("A[One] --> B"));
    click_part(&mut rt, 1, Box(0));
    press(&mut rt, Key::Enter);
    rt.key(primary('a'));
    settle(&mut rt);
    letter(&mut rt, "x");
    go(&mut rt, Way::Undo);
    is_at_end(&rt);

    // Composed on a box whose text was not open.
    let mut rt = drawn(&document("A[One] --> B"));
    click_part(&mut rt, 1, Box(0));
    for ime in [
        Ime::Preedit("x".to_owned(), None, Vec::new()),
        Ime::Commit("x".to_owned()),
    ] {
        rt.ime(ime);
        settle(&mut rt);
    }
    assert_eq!(text(&rt), document("A[Onex] --> B"));
    go(&mut rt, Way::Undo);
    is_at_end(&rt);
}

#[test]
fn a_blank_at_the_end_of_a_line_stays() {
    let mut rt = drawn(&document("A[One] --> B"));
    click_part(&mut rt, 1, Box(0));
    press(&mut rt, Key::Enter);
    letter(&mut rt, " ");
    press_with(&mut rt, Key::Enter, shift());
    letter(&mut rt, "T");
    press(&mut rt, Key::Left);
    reload(&mut rt, document("A[One<br>T] --> C"));
    assert_eq!(open(&rt).as_deref(), Some("One \n|T"));
    reload(&mut rt, document("A[One<br>To] --> C"));
    assert_eq!(open(&rt).as_deref(), Some("One\nTo|"));
}

/// A flowchart far above the view, after `edit` in its first box. None of its drawings are kept.
fn far_away(edit: &str) -> Runtime<State> {
    let source = document("A[One] --> B") + &"\nmore\n".repeat(400);
    let mut rt = drawn(&source);
    click_part(&mut rt, 1, Box(0));
    letter(&mut rt, edit);
    wait(&mut rt);
    rt.wheel_xy(400.0, 300.0, 0.0, -9000.0);
    settle(&mut rt);
    rt.update(|s: &mut State, _| s.diagrams.clear());
    assert!(rt.state.scroll_y > 5000.0);
    rt
}

#[test]
fn undo_scrolls_to_a_part_without_a_drawing() {
    let mut rt = far_away("x");
    go(&mut rt, Way::Undo);
    wait(&mut rt);
    assert!(rt.state.scroll_y < 500.0, "{}", rt.state.scroll_y);
    part_rect(&rt, 1, Box(0));
    assert!(!page(&rt).part.is_awaited);
}

#[test]
fn a_part_that_cannot_be_drawn_is_scrolled_to() {
    let mut rt = far_away("x");
    // The engine does not draw so many dashed lines.
    let dashed = "A -.-> B\n".repeat(150);
    let changed = text(&rt).replace("A[x] --> B\n", &format!("A[x] --> B\n{dashed}"));
    reload(&mut rt, changed);
    rt.wheel_xy(400.0, 300.0, 0.0, -9000.0);
    settle(&mut rt);
    assert!(rt.state.scroll_y > 5000.0);
    // There is no step, and the place shows.
    go(&mut rt, Way::Undo);
    wait(&mut rt);
    assert_eq!(part_of(&rt, 1), Some(Box(0)));
    assert!(rt.state.scroll_y < 500.0, "{}", rt.state.scroll_y);
    assert!(!page(&rt).part.is_awaited);
}

#[test]
fn a_part_without_a_place_is_scrolled_to() {
    let mut rt = far_away("x");
    // Nothing is drawn of this box.
    let changed = text(&rt).replace("A[x]", "A@{ shape: text, label: \" \" }");
    reload(&mut rt, changed);
    rt.update(|_: &mut State, tx| tx.scroll_to_y("doc", 0.0));
    settle(&mut rt);
    wait(&mut rt);
    let row = rt.state.page_row_key(page(&rt).ids[1]);
    let [_, top, _, height] = rect_of(&rt, &row);
    // Its row is just out of view, and is still built.
    rt.update(move |_: &mut State, tx| tx.scroll_to_y("doc", top + height));
    settle(&mut rt);
    rect_of(&rt, &row);
    let before = rt.state.scroll_y;
    go(&mut rt, Way::Undo);
    wait(&mut rt);
    assert_eq!(part_of(&rt, 1), Some(Box(0)));
    assert!(rt.state.scroll_y < before, "{}", rt.state.scroll_y);
}

#[test]
fn a_late_drawing_does_not_scroll_back_from_the_thumb() {
    let mut rt = far_away("x");
    go(&mut rt, Way::Undo);
    assert!(page(&rt).part.is_awaited);
    let (x, y) = centre(rect_of(&rt, "scroll-thumb"));
    drag(&mut rt, (x, y), (x, y + 200.0));
    assert!(rt.state.scroll_y > 1000.0);
    wait(&mut rt);
    assert!(rt.state.scroll_y > 1000.0, "{}", rt.state.scroll_y);
}

#[test]
fn a_late_drawing_does_not_scroll_back_from_the_start() {
    let mut rt = far_away("x");
    let source = "\nmore\n".repeat(400) + text(&rt);
    rt.update(move |s: &mut State, _| {
        s.active = Some(s.join("a.md".into()));
        s.reload_shown(Loaded {
            text: source,
            has_bom: false,
            items: Vec::new(),
        });
        let (page, doc) = (s.page.as_mut().unwrap(), s.doc.as_ref().unwrap());
        page.select_part(doc.text(), page.ids[400], Box(0));
    });
    settle(&mut rt);
    go(&mut rt, Way::Undo);
    assert_eq!(part_of(&rt, 400), Some(Box(0)));
    assert!(page(&rt).part.is_awaited);
    rt.update(|s: &mut State, tx| run_next(s, tx, Next::Show("a.md".into()), None));
    settle(&mut rt);
    wait(&mut rt);
    assert!(rt.state.scroll_y < 1.0, "{}", rt.state.scroll_y);
}

#[test]
fn a_change_on_disk_above_the_diagram() {
    let own = document("A[One] --> B[Two]");
    let other = document("A[Six] --> B");
    let with_open = |changed: String| {
        let mut rt = drawn(&own);
        click_part(&mut rt, 1, Box(0));
        press(&mut rt, Key::Enter);
        press(&mut rt, Key::Left);
        reload(&mut rt, changed);
        rt
    };
    // A diagram with a box of the same name is now where the caret was.
    let rt = with_open([&*other, "\n", &own].concat());
    assert_eq!((place(&rt), open(&rt)), (Where::On(1), None));
    // So is one after a change of all that is above and in the diagram.
    let rt = with_open([&*other.replacen('a', "c", 1), "\n", &other].concat());
    assert_eq!((place(&rt), open(&rt)), (Where::On(1), None));
    // So is one that came above it, with another change below.
    let rt = with_open([&*other, "\n", &own, "\nend\n"].concat());
    assert_eq!((place(&rt), open(&rt)), (Where::On(1), None));

    // It is the same diagram.
    for changed in [
        own.replacen('a', "abc", 1),
        own.replacen('a', "abc", 1).replace("Two", "Six"),
        [&*own, "\n", &other].concat(),
    ] {
        let rt = with_open(changed.clone());
        assert_eq!(open(&rt).as_deref(), Some("On|e"), "{changed}");
    }
}
