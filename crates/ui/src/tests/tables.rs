//! How wide tables are on the page.

use super::helpers::*;
use crate::view::*;
use crate::*;
use rune::{Runtime, WheelEvent};

fn paragraph() -> String {
    ["word"; 200].join(" ")
}

/// The page with a paragraph and a table of so many columns with `cell` in each, in a window this wide.
fn table_page(columns: usize, cell: &str, width: f32) -> Runtime<State> {
    let row = |cell: &str| format!("|{}\n", format!(" {cell} |").repeat(columns));
    let markdown = [&paragraph(), "\n\n", &row("a"), &row("---"), &row(cell)].concat();
    let mut rt = Runtime::new(state_of(&markdown), view, (width, 900.0), env());
    rt.frame(0.0);
    rt
}

fn rect_of_role(rt: &Runtime<State>, role: &str) -> [f32; 4] {
    let elements = rt.elements();
    let element = elements.iter().rfind(|e| e.role == role);
    element.unwrap_or_else(|| panic!("no {role}")).rect
}

/// Turns the wheel sideways over the table, to its end. One turn goes only so far.
fn turn_sideways(rt: &mut Runtime<State>) {
    let [x, y, ..] = rect_of_role(rt, "table");
    for _ in 0..5 {
        let turn = WheelEvent::new(-900.0, 0.0).at(x.max(300.0), y + 10.0);
        rt.wheel_event(turn.precise(true));
        settle(rt);
    }
}

#[test]
fn a_table_that_fits_is_as_wide_as_the_text() {
    let long = "some words that wrap ".repeat(20);
    for width in [480.0, 700.0, 1400.0] {
        for cell in ["b", &long] {
            let mut rt = table_page(3, cell, width);
            let paragraph = text_rect(&rt, &paragraph());
            let last = rect_of_role(&rt, "cell");
            let (table_end, text_end) = (last[0] + last[2], paragraph[0] + paragraph[2]);
            assert!(
                (table_end - text_end).abs() < 0.5,
                "{width}: {table_end} {text_end}"
            );
            turn_sideways(&mut rt);
            assert_eq!(rect_of_role(&rt, "cell"), last, "{width}: it does not move");
        }
    }
}

#[test]
fn a_table_too_wide_for_the_page_scrolls_sideways() {
    let mut rt = table_page(40, "word", 600.0);
    let end = |rt: &Runtime<State>| {
        let last = rect_of_role(rt, "cell");
        last[0] + last[2]
    };
    let table = rect_of_role(&rt, "table");
    assert!(table[2] > 600.0, "{table:?}");
    assert!((table[0] + table[2] - end(&rt)).abs() <= 2.0);
    turn_sideways(&mut rt);
    let page_end = 600.0 - PAGE_PAD_X;
    assert!(end(&rt) <= page_end, "{} {page_end}", end(&rt));
    let [x, _, width, _] = text_rect(&rt, &paragraph());
    assert!(x + width <= page_end, "the text stays in the window");
}
