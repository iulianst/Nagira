//! Headless tests of the page.

use rune::Runtime;

use super::draw::field_key;
use super::*;
use crate::document::Document;
use crate::mode::Mode;
use crate::tests::helpers::{centre, env, settle};
use crate::{State, view};

/// One of each kind of block.
pub(crate) const SAMPLE: &str = "# A **bold** title\n\nText with *em*, `code`, ~~gone~~, a [link](u) and\n\
    ![a b](u) over \\* two lines.\n\n> A quote\n> goes on.\n\n- item\n  - nested\n    text\n- [ ] task\n\n\
    3. third\n\n   more\n\n- ```\n  in item\n  ```\n\n```rust\nfn main() {}\n\nend\n```\n\n    indented\n\n---\n\n\
    <div>\nraw\n</div>\n\n| a | [b] |\n|---|---|\n| c | d |\n\n[b]: u\n\n![alone](u)\n\nLast.\n";

pub(crate) fn state(text: &str, caret: u32) -> State {
    let mut s = State::new(nagira_render::items(&nagira_markdown::parse(text)));
    let mut doc = Document::from_text(text, false);
    doc.edit.set_caret(caret as usize);
    s.doc = Some(doc);
    s.mode = Mode::Edit;
    s.open_page();
    s
}

/// The page of `text`, with the caret at `|`.
pub(crate) fn open(text: &str) -> Runtime<State> {
    let caret = text.find('|').expect("a caret");
    open_at(&text.replacen('|', "", 1), caret as u32)
}

pub(crate) fn open_at(text: &str, caret: u32) -> Runtime<State> {
    let mut rt = Runtime::new(state(text, caret), view, (900.0, 1400.0), env());
    settle(&mut rt);
    rt
}

pub(crate) fn page(rt: &Runtime<State>) -> &Page {
    rt.state.page.as_ref().expect("the page")
}

pub(crate) fn text(rt: &Runtime<State>) -> &str {
    rt.state.doc.as_ref().expect("the document").text()
}

/// The text with `|` at the caret.
pub(crate) fn shown(rt: &Runtime<State>) -> String {
    let mut shown = text(rt).to_owned();
    shown.insert(page(rt).caret() as usize, '|');
    shown
}

pub(crate) fn click_at(rt: &mut Runtime<State>, x: f32, y: f32) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

/// Clicks the task box of a piece.
pub(crate) fn click_box(rt: &mut Runtime<State>, piece: usize) {
    let key = format!("box-{}", page(rt).ids[piece]);
    let (x, y) = centre(rect_of(rt, &key));
    click_at(rt, x, y);
}

pub(super) fn rect_of(rt: &Runtime<State>, key: &str) -> [f32; 4] {
    let elements = rt.elements();
    let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
    found.unwrap_or_else(|| panic!("no {key}")).rect
}

pub(crate) fn field_rect(rt: &Runtime<State>, piece: usize) -> [f32; 4] {
    rect_of(rt, &field_key(page(rt).ids[piece]))
}

fn active_key(rt: &Runtime<State>) -> String {
    page(rt).active_key()
}

pub(crate) fn assert_focused(rt: &Runtime<State>, what: &str) {
    let elements = rt.elements();
    let focused = elements.iter().find(|e| e.focused);
    assert_eq!(
        focused.and_then(|e| e.key.clone()),
        Some(active_key(rt)),
        "{what}"
    );
}

#[test]
fn a_click_moves_the_caret_and_the_focus() {
    let mut rt = open("|one\n\ntwo\n\nthree\n");
    assert_focused(&rt, "at first");
    for piece in [1, 2, 0] {
        let (x, y) = centre(field_rect(&rt, piece));
        click_at(&mut rt, x, y);
        assert_eq!(page(&rt).active.place, Where::Piece(piece));
        assert_eq!(page(&rt).caret(), page(&rt).split.pieces[piece].content.end);
        assert_focused(&rt, "after the click");
    }
}

/// Moves the caret as the arrow keys do.
pub(crate) fn put_caret(rt: &mut Runtime<State>, caret: u32) {
    rt.update(move |s: &mut State, _| {
        let text = s.doc.as_ref().expect("the document").text();
        let page = s.page.as_mut().expect("the page");
        page.set_caret(text, caret);
        page.take_focus();
    });
    settle(rt);
}

/// Puts `new` in place of a range of the document, with the caret after it.
fn change(rt: &mut Runtime<State>, range: std::ops::Range<usize>, new: &str) {
    let made = Replacement {
        range: ByteRange::new(range.start as u32, range.end as u32),
        text: new.to_owned(),
    };
    rt.update(move |s: &mut State, _| {
        let doc = s.doc.as_mut().expect("the document");
        let made = doc.replace(made).expect("it fits");
        let caret = made.range.start + made.text.len() as u32;
        let page = s.page.as_mut().expect("the page");
        page.update(doc.text(), &made, caret);
    });
    settle(rt);
}

/// Everything drawn that has text, with its place.
fn drawn(rt: &Runtime<State>) -> Vec<(String, [f32; 4])> {
    let elements = rt.elements();
    let texts = elements.iter().filter_map(|e| {
        let text = e.text.clone().filter(|text| !text.is_empty())?;
        e.path.contains("/doc/").then_some((text, e.rect))
    });
    texts.collect()
}

fn read_mode(text: &str) -> Runtime<State> {
    let mut s = state(text, 0);
    s.mode = Mode::Read;
    let mut rt = Runtime::new(s, view, (900.0, 1400.0), env());
    settle(&mut rt);
    rt
}

/// [`SAMPLE`] without its code, which has a line with its language in Read mode only.
fn without_code() -> String {
    let (before, code) = SAMPLE.split_once("- ```").expect("code in an item");
    let (_, after) = code.split_once("---\n").expect("the rule");
    let (rule, html) = after.split_once("<div>").expect("HTML");
    let (_, table) = html.split_once("</div>\n").expect("its end");
    format!("{before}---\n{rule}{table}")
}

#[test]
fn the_page_shows_no_syntax() {
    let whole = |rt: &Runtime<State>| -> String {
        let texts = drawn(rt).into_iter().map(|(text, _)| text);
        let all: String = texts.collect();
        all.split_whitespace().collect()
    };
    let sample = without_code();
    let edit = whole(&open_at(&sample, 0));
    // Read mode does not show link definitions.
    assert_eq!(edit.replace("[b]:u", ""), whole(&read_mode(&sample)));
}

#[test]
fn a_block_is_where_read_mode_has_it() {
    let text = without_code().replace("[b]: u\n\n", "");
    let read = drawn(&read_mode(&text));
    for (text, rect) in drawn(&open_at(&text, 0)) {
        let mut same = read.iter().filter(|(shown, _)| shown.contains(&text));
        let close = |a: f32, b: f32| (a - b).abs() < 0.01;
        assert!(
            same.any(|(_, other)| close(other[1], rect[1]) && close(other[3], rect[3])),
            "{text:?} at {rect:?}"
        );
    }
}

#[test]
fn moving_the_caret_moves_nothing() {
    let mut rt = open_at(SAMPLE, 0);
    let before = drawn(&rt);
    let pieces = page(&rt).split.pieces.clone();
    for (index, piece) in pieces.iter().enumerate() {
        if page(&rt).has_field(SAMPLE, index) {
            put_caret(&mut rt, piece.content.start);
            assert_eq!(page(&rt).active.place.field_piece(), Some(index));
            assert_eq!(drawn(&rt), before, "with the caret in {piece:?}");
            assert_focused(&rt, "after the move");
        }
    }
    assert_eq!(text(&rt), SAMPLE);
}

/// Clicks at `x` points into a line of a piece, and checks where the caret is drawn.
fn click_line(rt: &mut Runtime<State>, piece: usize, x: f32, line: f32) -> String {
    let rect = field_rect(rt, piece);
    let (x, y) = (rect[0] + x, rect[1] + line);
    click_at(rt, x, y);
    let key = active_key(rt);
    let caret = rt.input_caret(&key).expect("a caret");
    assert!((caret[0] - x).abs() < 14.0, "{caret:?} for {x}");
    assert!(
        caret[1] <= y && y <= caret[1] + caret[3],
        "{caret:?} for {y}"
    );
    shown(rt)
}

#[test]
fn a_click_puts_the_caret_under_the_pointer() {
    let mut rt = open("# T**i**tle|\n\n- a\n  - b *c* d\n");
    assert_eq!(
        click_line(&mut rt, 0, 1.0, 15.0),
        "# |T**i**tle\n\n- a\n  - b *c* d\n"
    );
    let after = click_line(&mut rt, 2, 15.0, 8.0);
    let hidden = after.find('|').expect("the caret");
    assert!((24..=26).contains(&hidden), "{after:?}");
    let long = format!("|a {}\n\nb", "word **bold** ".repeat(40));
    let mut rt = open(&long);
    click_line(&mut rt, 0, 300.0, 28.0);
    assert!(page(&rt).caret() > 60);
}

#[test]
fn a_click_between_two_blocks_goes_to_the_nearest() {
    let mut rt = open("one\n\ntwo\n\n|three\n");
    let rect = field_rect(&rt, 0);
    click_at(&mut rt, rect[0] + 300.0, rect[1] + rect[3] + 1.0);
    assert_eq!(shown(&rt), "one|\n\ntwo\n\nthree\n");
    let rect = field_rect(&rt, 2);
    click_at(&mut rt, rect[0] + 300.0, rect[1] - 1.0);
    assert_eq!(shown(&rt), "one\n\ntwo\n\nthree|\n");
    assert_focused(&rt, "after the click");
}

#[test]
fn a_click_on_the_margins_goes_to_the_nearest_text() {
    let mut rt = open("abc\n\nd|");
    let [x, y, _, height] = field_rect(&rt, 0);
    for (x, y, caret) in [(x + 2.0, y - 10.0, 0), (x - 10.0, y + height / 2.0, 0)] {
        put_caret(&mut rt, 6);
        click_at(&mut rt, x, y);
        assert_eq!(page(&rt).caret(), caret);
        assert_focused(&rt, "after a click on a margin");
    }
}

#[test]
fn a_click_on_code_leaves_the_line_of_its_fence() {
    let mut rt = open("```rust|\nabcdef\n```");
    let [x, y, _, height] = field_rect(&rt, 0);
    // The line of the fence is above the code.
    click_at(&mut rt, x + 16.0, y + height * 1.5);
    assert_eq!(page(&rt).active.place, Where::Piece(0));
    assert_eq!(shown(&rt), "```rust\nab|cdef\n```");
    assert_focused(&rt, "after the click");
}

#[test]
fn an_id_stays_with_its_piece() {
    let mut rt = open("|one\n\ntwo\n\nthree\n");
    let ids = page(&rt).ids.clone();
    change(&mut rt, 0..0, "x");
    assert_eq!(page(&rt).ids, ids);
    change(&mut rt, 1..1, "a\n\n");
    let after = page(&rt).ids.clone();
    assert_eq!(after.len(), 4);
    assert_eq!(after[2..], ids[1..]);
    assert_eq!(after[1], ids[0], "the one with the caret");
    put_caret(&mut rt, 0);
    change(&mut rt, 0..4, "");
    assert_eq!(page(&rt).ids[1..], ids[1..]);
}

#[test]
fn ids_are_never_shared() {
    let mut rt = open("a\n\nb|\n\nc\n");
    for (range, new) in [
        (4..4, "\n\n"),
        (0..6, ""),
        (0..0, "# "),
        (2..3, ""),
        (0..0, "x\n\n"),
    ] {
        change(&mut rt, range, new);
        let mut ids = page(&rt).ids.clone();
        if page(&rt).active.place.field_piece().is_none() {
            ids.push(page(&rt).active.id);
        }
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count, "{:?}", shown(&rt));
        assert_focused(&rt, new);
    }
}

#[test]
fn the_field_with_the_caret_stays() {
    let mut rt = open("a\n\nbc|\n");
    let id = page(&rt).active.id;
    for (range, new, after) in [
        (4..4, "\n\n", "a\n\nb\n\n|c\n"),
        (4..6, "", "a\n\nb|c\n"),
        (1..3, "", "a|bc\n"),
        (3..3, "\n\n", "abc\n\n|\n"),
        (5..5, "d", "abc\n\nd|\n"),
    ] {
        change(&mut rt, range, new);
        assert_eq!(shown(&rt), after);
        assert_eq!(page(&rt).active.id, id, "{after:?}");
        assert_focused(&rt, after);
    }
}

#[test]
fn only_blocks_near_the_view_are_built() {
    let text = "Paragraph with some words.\n\n".repeat(10_000);
    let mut rt = open_at(&text, 0);
    for y in [0.0, 100_000.0, 150_000.0] {
        rt.update(move |_, tx| tx.scroll_to_y("doc", y));
        settle(&mut rt);
        let rows = drawn(&rt);
        assert!((20..200).contains(&rows.len()), "{} rows", rows.len());
        let bottom = rows
            .iter()
            .map(|(_, rect)| rect[1] + rect[3])
            .fold(0.0, f32::max);
        assert!(bottom >= 1390.0, "blank below {bottom} at {y}");
    }
}

#[test]
fn an_empty_document_has_a_row_to_write_in() {
    for text in ["|", "\n|\n", "|\r\n\r\n"] {
        let rt = open(text);
        assert_eq!(page(&rt).active.place, Where::Row, "{text:?}");
        assert_focused(&rt, text);
        assert!(rect_of(&rt, &active_key(&rt))[3] > 10.0);
    }
    let mut rt = open("|");
    click_at(&mut rt, 500.0, 900.0);
    assert_focused(&rt, "after a click below");
}

#[test]
fn a_row_follows_the_last_block() {
    for text in [
        "|a\n\n| b |\n|---|",
        "|a\n\n---\n",
        "|a\n\n![b](u)",
        "|a\n\n<div>\nb\n",
        "|a\n\n```\nb\n```",
        "|a\n\n```\nb\n```\n\n",
    ] {
        let mut rt = open(text);
        let before = drawn(&rt);
        click_at(&mut rt, 500.0, 1200.0);
        assert_eq!(page(&rt).active.place, Where::End, "{text:?}");
        assert_eq!(super::tests::text(&rt), text.replacen('|', "", 1));
        assert_focused(&rt, text);
        let row = rect_of(&rt, &active_key(&rt));
        assert!(
            before.iter().all(|(_, rect)| rect[1] + rect[3] <= row[1]),
            "{text:?}"
        );
    }
    for (text, after) in [
        ("|a\n\n```\nb\n", "a\n\n```\nb\n|"),
        ("|a\n\nb\n\n", "a\n\nb|\n\n"),
    ] {
        let mut rt = open(text);
        click_at(&mut rt, 500.0, 1200.0);
        assert_eq!(shown(&rt), after, "there is no row after it");
        assert_focused(&rt, text);
    }
}

#[test]
fn a_click_on_what_has_no_field_goes_below_it() {
    for (text, what) in [
        ("|a\n\n| ![b](u) |\n|---|\n\nc", "[image: b]"),
        ("|a\n\n![b](u)\n\nc", "[image: b]"),
    ] {
        let mut rt = open(text);
        let place = drawn(&rt).into_iter().find(|(shown, _)| shown == what);
        let (x, y) = centre(place.expect("it is drawn").1);
        click_at(&mut rt, x, y);
        assert_eq!(page(&rt).active.place, Where::Below(1), "{text:?}");
        assert_eq!(page(&rt).row_index(super::tests::text(&rt)), Some(2));
        assert_focused(&rt, text);
    }
}

#[test]
fn the_language_shows_only_with_the_caret_there() {
    let has =
        |rt: &Runtime<State>, what: &str| drawn(rt).iter().any(|(shown, _)| shown.contains(what));
    let rt = open("```rust|\ncode\n```\n");
    assert_eq!(page(&rt).active.place, Where::Language(0));
    assert!(has(&rt, "rust") && has(&rt, "code") && !has(&rt, "`"));
    assert_focused(&rt, "on the fence");
    let rt = open("```rust\nco|de\n```\n");
    assert!(!has(&rt, "rust") && has(&rt, "code"));
    let rt = open("```|");
    assert_eq!(page(&rt).active.place, Where::Language(0));
    assert!(!has(&rt, "`"));
    assert_focused(&rt, "on an empty fence");
}

#[test]
fn a_click_on_a_task_box_checks_it() {
    let mut rt = open("a|\n\n- [ ] b\r\n- [x] c\n");
    click_box(&mut rt, 1);
    assert_eq!(shown(&rt), "a|\n\n- [x] b\r\n- [x] c\n");
    assert_focused(&rt, "after the click");
    click_box(&mut rt, 1);
    assert_eq!(shown(&rt), "a|\n\n- [ ] b\r\n- [x] c\n");
}

#[test]
fn the_caret_goes_with_the_document_to_another_mode() {
    let mut rt = open("one\n\nt|wo\n");
    rt.update(|s, tx| crate::show_mode(s, tx, Mode::Source));
    settle(&mut rt);
    let caret = |rt: &Runtime<State>| rt.state.doc.as_ref().expect("the document").edit.range().1;
    assert_eq!(caret(&rt), 6);
    assert!(rt.state.page.is_none());
    rt.update(|s, tx| {
        s.doc.as_mut().expect("the document").edit.set_caret(2);
        crate::show_mode(s, tx, Mode::Edit);
    });
    settle(&mut rt);
    assert_eq!(shown(&rt), "on|e\n\ntwo\n");
    assert_focused(&rt, "in the page");
}

#[test]
fn an_edit_of_the_page_shows_in_read_mode() {
    let mut rt = open("one|\n");
    change(&mut rt, 3..3, "!");
    rt.update(|s, tx| crate::show_mode(s, tx, Mode::Read));
    settle(&mut rt);
    assert!(drawn(&rt).iter().any(|(shown, _)| shown == "one!"));
}

#[test]
fn another_document_does_not_get_the_heights_of_the_last_one() {
    let long = "word ".repeat(600);
    let tall = [long.as_str(); 150].join("\n\n");
    let short = ["a"; 150].join("\n\n");
    let height = |rt: &Runtime<State>| rect_of(rt, super::draw::PAGE_KEY)[3];
    let mut rt = open_at(&tall, 0);
    for piece in (0..150).step_by(2) {
        rt.update(move |s, tx| {
            let id = s.page.as_ref().expect("the page").ids[piece];
            tx.scroll_into_view(s.page_row_key(id));
        });
        settle(&mut rt);
    }
    rt.update(|s, _| {
        s.doc = Some(Document::from_text(&short, false));
        s.open_page();
    });
    settle(&mut rt);
    // The rows built while it scrolls back are measured, and the others are estimated.
    let apart = (height(&rt) - height(&open_at(&short, 0))).abs();
    assert!(apart < crate::view::ESTIMATED_ITEM_HEIGHT, "{apart}");
}
