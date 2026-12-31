//! The bars of a page while it is edited.

use nagira_markdown::edit::BlockType;
use rune::{Key, Runtime};

use crate::State;
use crate::commands::Command;
use crate::page::commands::tests::run;
use crate::page::keys::tests::{caret_rect, press};
use crate::page::tests::{open, shown};
use crate::tests::helpers::text_rect;
use crate::view::quotes::tests::bars_of;

fn levels(rt: &Runtime<State>) -> Vec<f32> {
    bars_of(rt).iter().map(|[level, ..]| *level).collect()
}

#[test]
fn a_quote_that_an_edit_adds_or_removes_has_its_bar_or_none() {
    let mut rt = open("one\n\ntw|o\n\nthree\n");
    assert_eq!(levels(&rt), [] as [f32; 0]);
    run(&mut rt, Command::Block(BlockType::Quote));
    assert_eq!(levels(&rt), [0.0]);
    run(&mut rt, Command::Block(BlockType::Quote));
    assert_eq!(levels(&rt), [] as [f32; 0]);
}

#[test]
fn a_quote_without_text_has_a_bar() {
    assert_eq!(levels(&open("a\n\n>|\n")), [0.0]);
    assert_eq!(levels(&open("a|\n\n>\n\nb\n")), [0.0]);
    assert_eq!(levels(&open("a|\n\n> >\n\nb\n")), [0.0, 1.0]);
}

/// The empty row with the caret has the bars at these levels.
fn assert_row(rt: &Runtime<State>, expected: &[f32]) {
    let [_, y, _, height] = caret_rect(rt);
    let middle = y + height / 2.0;
    let beside = bars_of(rt).into_iter();
    let beside = beside.filter(|[_, top, bottom]| *top < middle && middle < *bottom);
    let beside: Vec<_> = beside.map(|[level, ..]| level).collect();
    assert_eq!(beside, expected, "{}", shown(rt));
}

#[test]
fn the_empty_row_with_the_caret_is_in_the_bar() {
    let mut rt = open("> one|\n>\n> two\n");
    press(&mut rt, Key::Enter);
    assert_eq!(levels(&rt), [0.0], "one bar along all three");
    assert_row(&rt, &[0.0]);
    // Enter in an empty row goes out of the quote.
    let mut rt = open("> one|\n");
    press(&mut rt, Key::Enter);
    assert_row(&rt, &[0.0]);
    press(&mut rt, Key::Enter);
    assert_row(&rt, &[]);
    assert_eq!(levels(&rt), [0.0]);
}

#[test]
fn the_empty_row_of_a_nested_quote_has_both_bars() {
    let mut rt = open("> one\n>\n> > two|\n>\n> three\n");
    press(&mut rt, Key::Enter);
    assert_row(&rt, &[0.0, 1.0]);
    assert_eq!(levels(&rt), [0.0, 1.0]);
    press(&mut rt, Key::Enter);
    assert_row(&rt, &[0.0]);
    assert_eq!(levels(&rt), [0.0, 1.0]);
}

#[test]
fn the_empty_row_of_a_quote_in_an_item_is_beside_its_bar() {
    let mut rt = open("- a\n\n  > one|\n");
    let before = caret_rect(&rt)[0];
    press(&mut rt, Key::Enter);
    assert_row(&rt, &[1.0]);
    let after = caret_rect(&rt)[0];
    assert!(after < before, "{after} {before}");
    assert_eq!(levels(&rt), [1.0]);
}

#[test]
fn the_empty_row_above_a_quote_behind_a_bullet_has_no_gap_in_its_bar() {
    let mut rt = open("- > |a\n");
    press(&mut rt, Key::Enter);
    assert_row(&rt, &[1.0]);
    assert_eq!(levels(&rt), [1.0]);
}

#[test]
fn the_bar_of_the_empty_row_does_not_reach_text_out_of_the_quote() {
    let mut rt = open("> > # one|\ntwo\n");
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Enter);
    assert_row(&rt, &[0.0]);
    let below = text_rect(&rt, "two")[1];
    let bars = bars_of(&rt);
    let is_above = |[_, _, bottom]: &[f32; 3]| *bottom < below - 1.0;
    assert!(bars.iter().all(is_above), "{bars:?} {below}");
}
