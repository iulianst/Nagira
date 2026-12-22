//! Trial B: whether a read-only field draws like a writable one.

mod common;

use common::*;
use edit_trial_spike::page::Others;

const SAMPLE: &str = include_str!("../../../tests/fixtures/markdown/sample.md");

/// Each kind of block with hidden symbols, small enough for one screen.
const SHORT: &str = "# A **bold** title\n\nText with *em*, `code`, ~~gone~~ and a [link](https://example.com)\n\
    over two lines.\n\n> A quote\n> goes on.\n\n- item\n  - nested\n\n1. first\n\n```rust\nfn main() {}\n```\n\nLast.\n";

#[test]
fn read_only_fields_draw_as_writable_ones() {
    for source in [SHORT, SAMPLE] {
        let mut writable = open(source, Others::Writable);
        let expected = pixels(&mut writable);
        assert!(ink(&expected) > 5000, "something is drawn");
        let mut rt = open(source, Others::ReadOnly);
        for id in rt.state.window() {
            let id = id as u64;
            assert_eq!(field_rect(&rt, id), field_rect(&writable, id), "{id}");
        }
        assert_eq!(difference(&pixels(&mut rt), &expected), None);
    }
}

#[test]
fn nothing_moves_when_a_block_becomes_writable() {
    let mut rt = open(SHORT, Others::ReadOnly);
    let ids: Vec<u64> = rt.state.blocks.iter().map(|b| b.id).collect();
    let last = *ids.last().expect("a block");
    let before: Vec<_> = ids.iter().map(|&id| field_rect(&rt, id)).collect();
    let drawn = pixels(&mut rt);
    rt.click(&format!("block-{last}"));
    settle(&mut rt);
    assert_eq!(rt.state.active, Some(last));
    let after: Vec<_> = ids.iter().map(|&id| field_rect(&rt, id)).collect();
    assert_eq!(before, after);
    let [x0, y0, x1, y1] = difference(&drawn, &pixels(&mut rt)).expect("the caret");
    assert!(x1 - x0 <= 3.0 && y1 - y0 <= 30.0, "only a caret");
}

/// Why the page does not use `selectable`: Rune then draws the field as plain text, which lays out
/// differently and does not take focus from a click.
#[test]
fn selectable_fields_are_not_the_same_as_fields() {
    let writable = open(SAMPLE, Others::Writable);
    let mut rt = open(SAMPLE, Others::Selectable);
    for id in rt.state.window() {
        let id = id as u64;
        let (a, b) = (field_rect(&writable, id), field_rect(&rt, id));
        if a[3] != b[3] {
            println!(
                "{:?}: {} against {}",
                rt.state.blocks[id as usize].text.source(),
                a[3],
                b[3]
            );
        }
    }
    rt.click("block-0");
    settle(&mut rt);
    assert_eq!(rt.state.active, None);
}

#[test]
fn typing_goes_to_the_block_that_was_clicked() {
    let mut rt = open("one\n\ntwo\n", Others::ReadOnly);
    put_caret(&mut rt, 1, 0);
    press(&mut rt, rune::Key::Text("X".into()));
    put_caret(&mut rt, 0, 3);
    press(&mut rt, rune::Key::Text("Y".into()));
    assert_eq!(rt.state.source(), "oneY\n\nXtwo\n");
}
