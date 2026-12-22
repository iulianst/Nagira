//! Trial C: an input method's composition while the page around it changes, and committing it.

mod common;

use common::*;
use edit_trial_spike::page::{Others, PAGE_KEY, Page};
use rune::{Ime, Runtime};

const TEXT: &str = "one\n\ntwo\r\nlines\r\n\r\nthree\n";

fn compose(rt: &mut Runtime<Page>, text: &str) {
    let end = text.len();
    rt.ime(Ime::Preedit(text.into(), Some((end, end)), Vec::new()));
    settle(rt);
}

fn commit(rt: &mut Runtime<Page>, text: &str) {
    rt.ime(Ime::Commit(text.into()));
    settle(rt);
}

fn preedit(rt: &Runtime<Page>) -> Option<String> {
    rt.focused_preedit().map(|(text, _)| text.to_owned())
}

/// A page with a composition open after `two` in the second block.
fn composing(source: &str) -> Runtime<Page> {
    let mut rt = open(source, Others::ReadOnly);
    put_caret(&mut rt, 1, 3);
    compose(&mut rt, "に");
    compose(&mut rt, "にほ");
    assert_eq!(preedit(&rt).as_deref(), Some("にほ"));
    assert_eq!(rt.state.source(), source, "nothing is written yet");
    rt
}

#[test]
fn a_composition_is_drawn_and_written_once_by_the_input_method() {
    let mut rt = open(TEXT, Others::ReadOnly);
    put_caret(&mut rt, 1, 3);
    let before = pixels(&mut rt);
    compose(&mut rt, "にほ");
    assert!(difference(&before, &pixels(&mut rt)).is_some_and(|[x0, _, x1, _]| x1 - x0 > 10.0));
    commit(&mut rt, "日本");
    assert_eq!(preedit(&rt), None);
    assert_eq!(rt.state.source(), "one\n\ntwo日本\r\nlines\r\n\r\nthree\n");
}

#[test]
fn it_survives_changes_to_the_blocks_around_it() {
    let mut rt = composing(TEXT);
    rt.update(|page, _| {
        page.insert(0, "zero\n\n");
        let last = page.insert(4, "\nfour\n");
        page.block_mut(last)
            .expect("four")
            .text
            .replace(1..5, "FOUR");
        page.block_mut(0).expect("one").text.replace(0..3, "ONE");
    });
    settle(&mut rt);
    assert_eq!(preedit(&rt).as_deref(), Some("にほ"));
    compose(&mut rt, "にほん");
    commit(&mut rt, "日本");
    assert_eq!(
        rt.state.source(),
        "zero\n\nONE\n\ntwo日本\r\nlines\r\n\r\nthree\n\nFOUR\n"
    );
}

#[test]
fn it_survives_a_block_around_it_going_away() {
    let mut rt = composing(TEXT);
    rt.update(|page, _| {
        page.blocks.remove(0);
        page.blocks.pop();
    });
    settle(&mut rt);
    assert_eq!(preedit(&rt).as_deref(), Some("にほ"));
    commit(&mut rt, "日本");
    assert_eq!(rt.state.source(), "two日本\r\nlines\r\n\r\n");
}

#[test]
fn it_survives_changes_to_its_own_block() {
    let mut rt = composing(TEXT);
    rt.update(|page, _| {
        let text = &mut page.block_mut(1).expect("two").text;
        text.replace(5..10, "LINES");
        text.replace(0..0, "**b** ");
    });
    settle(&mut rt);
    assert_eq!(preedit(&rt).as_deref(), Some("にほ"));
    commit(&mut rt, "日本");
    assert_eq!(
        rt.state.source(),
        "one\n\n**b** two日本\r\nLINES\r\n\r\nthree\n"
    );
}

#[test]
fn it_survives_being_scrolled_out_of_view() {
    let source = format!("one\n\ntwo\n\n{}", "more\n\n".repeat(400));
    let mut rt = composing(&source);
    rt.update(|_, tx| tx.scroll_to_y(PAGE_KEY, 8000.0));
    settle(&mut rt);
    settle(&mut rt);
    let far = mounted(&rt);
    assert!(
        !far.contains(&1),
        "Rune keeps the field without drawing it: {far:?}"
    );
    assert!(far.iter().any(|&id| id > 100), "{far:?}");
    assert_eq!(preedit(&rt).as_deref(), Some("にほ"));
    // The next key of the composition brings the field back into view, as typing does.
    compose(&mut rt, "にほん");
    settle(&mut rt);
    assert!(field_rect(&rt, 1)[1] >= 0.0, "the field is in view again");
    commit(&mut rt, "日本");
    assert_eq!(rt.state.source(), source.replacen("two", "two日本", 1));
}

#[test]
fn committing_from_code_writes_it_once() {
    let mut rt = composing(TEXT);
    rt.edit.ime_reset = false;
    rt.update(|page, _| assert!(page.commit()));
    settle(&mut rt);
    let written = "one\n\ntwoにほ\r\nlines\r\n\r\nthree\n";
    assert_eq!(rt.state.source(), written);
    assert_eq!(preedit(&rt), None);
    rt.update(|page, _| assert!(!page.commit()));
    settle(&mut rt);
    assert_eq!(rt.state.source(), written);
    // So an input method that still holds the composition can write it a second time.
    assert!(!rt.edit.ime_reset, "Rune does not tell the input method");
    commit(&mut rt, "にほ");
    assert_eq!(rt.state.source(), written.replace("にほ", "にほにほ"));
}

#[test]
fn committing_by_blur_writes_it_once_resets_the_input_method_and_keeps_the_caret() {
    let mut rt = composing(TEXT);
    rt.edit.ime_reset = false;
    let before = rt.core().focus_gen();
    rt.update(Page::commit_by_blur);
    rt.frame(0.0);
    let written = "one\n\ntwoにほ\r\nlines\r\n\r\nthree\n";
    assert_eq!(
        rt.state.committed.as_deref(),
        Some(written),
        "a save sees the text in one frame"
    );
    settle(&mut rt);
    assert!(rt.edit.ime_reset, "Rune tells the input method");
    assert_ne!(rt.core().focus_gen(), before);
    assert_eq!(rt.state.source(), written);
    press(&mut rt, rune::Key::Text("X".into()));
    compose(&mut rt, "か");
    commit(&mut rt, "蚊");
    assert_eq!(rt.state.source(), written.replace("にほ", "にほX蚊"));
}

#[test]
fn leaving_the_field_writes_it_once_and_tells_the_input_method() {
    let mut rt = composing(TEXT);
    rt.edit.ime_reset = false;
    rt.update(|_, tx| tx.blur());
    settle(&mut rt);
    assert_eq!(rt.state.source(), "one\n\ntwoにほ\r\nlines\r\n\r\nthree\n");
    assert!(rt.edit.ime_reset, "the input method is told");
}

#[test]
fn clicking_another_block_writes_it_to_its_own_block() {
    let mut rt = composing(TEXT);
    rt.click("block-2");
    settle(&mut rt);
    assert_eq!(rt.state.source(), "one\n\ntwoにほ\r\nlines\r\n\r\nthree\n");
    assert_eq!(rt.state.active, Some(2));
}

/// Two blocks are selected in part, and one between them in full. The caret is at one end.
fn held(active: u64) -> Runtime<Page> {
    let mut rt = open(
        "one\n\ntwo\n\nthree\r\nlines\r\n\r\nfour\n",
        Others::ReadOnly,
    );
    put_caret(&mut rt, active, if active == 0 { 1 } else { 2 });
    rt.update(|page, _| page.held = Some(((0, 1), (2, 2))));
    settle(&mut rt);
    rt
}

#[test]
fn a_composition_replaces_a_selection_over_several_blocks() {
    for active in [0, 2] {
        let mut rt = held(active);
        compose(&mut rt, "に");
        assert_eq!(preedit(&rt).as_deref(), Some("に"), "active {active}");
        assert_eq!(rt.state.source(), "oree\r\nlines\r\n\r\nfour\n");
        compose(&mut rt, "にほ");
        commit(&mut rt, "日本");
        assert_eq!(
            rt.state.source(),
            "o日本ree\r\nlines\r\n\r\nfour\n",
            "active {active}"
        );
        assert_eq!(rt.state.blocks.len(), 2);
    }
}

#[test]
fn deleting_the_selection_first_and_composing_after_works_too() {
    for active in [0, 2] {
        let mut rt = held(active);
        rt.update(|page, _| page.delete_held());
        compose(&mut rt, "にほ");
        commit(&mut rt, "日本");
        assert_eq!(
            rt.state.source(),
            "o日本ree\r\nlines\r\n\r\nfour\n",
            "active {active}"
        );
    }
}

#[test]
fn typing_goes_on_after_the_block_is_scrolled_out_of_view() {
    let source = format!("one\n\ntwo\n\n{}", "more\n\n".repeat(400));
    let mut rt = open(&source, Others::ReadOnly);
    put_caret(&mut rt, 1, 3);
    rt.update(|_, tx| tx.scroll_to_y(PAGE_KEY, 8000.0));
    settle(&mut rt);
    settle(&mut rt);
    assert!(!mounted(&rt).contains(&1));
    press(&mut rt, rune::Key::Text("X".into()));
    settle(&mut rt);
    assert_eq!(rt.state.source(), source.replacen("two", "twoX", 1));
    assert!(field_rect(&rt, 1)[1] >= 0.0, "the field is in view again");
}
