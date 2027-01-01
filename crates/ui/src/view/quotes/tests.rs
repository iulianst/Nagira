use rune::{ElementInfo, Runtime};

use super::*;
use crate::page::tests::state;
use crate::style::{text_color, theme};
use crate::tests::helpers::{env, settle, state_of};
use crate::view::PAGE_PAD_X;
use crate::{State, view};

/// A document in both modes, at this many steps of the zoom.
fn in_both_modes(markdown: &str, steps: i32) -> [Runtime<State>; 2] {
    // The caret is behind the last block, so that no mark of it is in a quote.
    let states = [state_of(markdown), state(markdown, markdown.len() as u32)];
    states.map(|state| {
        let mut rt = Runtime::new(state, view, (800.0, 1400.0), env());
        rt.update(|s, _| s.font_steps = steps);
        settle(&mut rt);
        rt
    })
}

/// Where the text of the page begins.
fn page_left(rt: &Runtime<State>) -> f32 {
    let elements = rt.elements();
    let page = elements.iter().find(|e| e.key.as_deref() == Some("doc"));
    page.expect("the page").rect[0] + PAGE_PAD_X
}

/// The bars of a page, as `[level, top, bottom]`: those that touch are one.
pub(crate) fn bars_of(rt: &Runtime<State>) -> Vec<[f32; 3]> {
    let color = quote_bar_color(&theme(false));
    let elements = rt.elements();
    let left = page_left(rt);
    let is_bar = |e: &&ElementInfo| e.fill == color && (e.rect[2] - BAR_WIDTH).abs() < 0.01;
    let mut bars: Vec<[f32; 3]> = Vec::new();
    for bar in elements.iter().filter(is_bar) {
        let [x, y, width, height] = bar.rect;
        let level = (x + width + BAR_GAP - left) / INDENT - 1.0;
        let above = bars
            .iter_mut()
            .rfind(|above| (above[0] - level).abs() < 0.01 && (above[2] - y).abs() < 1.01);
        match above {
            Some(above) => above[2] = y + height,
            None => bars.push([level.round(), y, y + height]),
        }
    }
    bars
}

fn levels(rt: &Runtime<State>) -> Vec<f32> {
    bars_of(rt).iter().map(|[level, ..]| *level).collect()
}

fn text_of(rt: &Runtime<State>, content: &str) -> ElementInfo {
    let mut elements = rt.elements().into_iter();
    let found = elements.find(|e| {
        let own = e.text.as_deref();
        own.is_some_and(|own| own.trim_start_matches("• ") == content)
    });
    found.unwrap_or_else(|| panic!("no {content:?}"))
}

#[test]
fn each_quote_has_one_bar_at_its_level() {
    for (markdown, expected) in [
        ("a\n", &[][..]),
        ("> a\n", &[0.0]),
        ("> a\n>\n>\n> b\n", &[0.0]),
        ("> a\n\n> b\n", &[0.0, 0.0]),
        ("> a\n>\n> > b\n>\n> c\n", &[0.0, 1.0]),
        ("> > a\n>\n> > b\n", &[0.0, 1.0, 1.0]),
        ("- a\n\n  > b\n  >\n  > c\n", &[1.0]),
        ("> - a\n>\n>   > b\n>\n> c\n", &[0.0, 2.0]),
        ("> a\nb\n", &[0.0]),
        ("> a", &[0.0]),
    ] {
        for (rt, mode) in in_both_modes(markdown, 0).iter().zip(["read", "edit"]) {
            assert_eq!(levels(rt), expected, "{mode}: {markdown:?}");
        }
    }
}

/// All kinds of blocks in one quote.
const ALL_KINDS: &str = "> # first\n>\n> text\n>\n> - item\n>\n> ```rust\n> code\n> ```\n>\n> | head |\n> |---|\n> | cell |\n>\n> ---\n>\n\
    > ```mermaid\n> pie\n> ```\n>\n> $$x$$\n>\n> ![i](u)\n>\n> last\n\nbelow\n";

#[test]
fn the_bar_goes_along_all_kinds_of_blocks_without_a_gap() {
    for steps in [-2, 0, 1, 5] {
        for (rt, mode) in in_both_modes(ALL_KINDS, steps).iter().zip(["read", "edit"]) {
            let bars = bars_of(rt);
            assert_eq!(bars.len(), 1, "{mode} at {steps}: {bars:?}");
            let [_, top, bottom] = bars[0];
            let (first, last) = (text_of(rt, "first").rect, text_of(rt, "last").rect);
            assert!((top - first[1]).abs() < 0.6, "{mode}: {top} {first:?}");
            let end = last[1] + last[3];
            assert!((bottom - end).abs() < 0.6, "{mode}: {bottom} {last:?}");
            assert!(bottom < text_of(rt, "below").rect[1], "{mode}");
        }
    }
}

#[test]
fn the_text_is_right_of_the_bar_at_the_indent() {
    for rt in &in_both_modes("a\n\n> b\n>\n> > c\n", 5) {
        let left = |content| text_of(rt, content).rect[0] + text_of(rt, content).inset[0];
        assert!((left("b") - left("a") - INDENT).abs() < 0.01);
        assert!((left("c") - left("a") - 2.0 * INDENT).abs() < 0.01);
    }
}

#[test]
fn a_long_text_wraps_and_a_rule_does_not_cross_the_bar() {
    let long = ["many words"; 40].join(" ");
    for (rt, mode) in in_both_modes(&format!("> {long}\n>\n> ---\n\nbelow\n"), 0)
        .iter()
        .zip(["read", "edit"])
    {
        let words = text_of(rt, &long).rect;
        assert!(words[3] > 60.0, "{mode}: {words:?}");
        let elements = rt.elements();
        let ink = theme(false).separator;
        let is_rule = |e: &&ElementInfo| e.fill == ink && (e.rect[3] - 1.0).abs() < 0.01;
        let rule = elements.iter().find(is_rule).expect("the rule").rect;
        assert!((rule[0] - page_left(rt) - INDENT).abs() < 0.01, "{mode}");
        assert!((rule[0] + rule[2] - words[0] - words[2]).abs() < 0.6);
    }
}

#[test]
fn text_in_a_quote_is_gray_and_code_is_not() {
    let t = theme(false);
    let markdown = "plain\n\n> # head\n>\n> text\n>\n> > deep\n>\n> | top |\n> |---|\n> | cell |\n>\n> ```\n> code\n> ```\n\nbelow\n";
    for (rt, mode) in in_both_modes(markdown, 0).iter().zip(["read", "edit"]) {
        for (content, is_quoted) in [
            ("plain", false),
            ("head", true),
            ("text", true),
            ("deep", true),
            ("top", true),
            ("cell", true),
            ("code", false),
            ("below", false),
        ] {
            let color = text_of(rt, content).text_color;
            assert_eq!(color, Some(text_color(is_quoted, &t)), "{mode}: {content}");
        }
    }
}

#[test]
fn markers_in_a_quote_are_gray_too() {
    let t = theme(false);
    for rt in &in_both_modes("> - a\n>\n> - ```\n>   code\n>   ```\n", 0) {
        let elements = rt.elements();
        let has_marker =
            |e: &&ElementInfo| e.text.as_deref().is_some_and(|text| text.starts_with('•'));
        let markers: Vec<_> = elements.iter().filter(has_marker).collect();
        assert_eq!(markers.len(), 2);
        assert!(
            markers
                .iter()
                .all(|e| e.text_color == Some(text_color(true, &t)))
        );
    }
}

#[test]
fn a_bar_is_no_text_and_takes_no_click() {
    let [mut read, mut edit] = in_both_modes("> a\n\nb\n", 0);
    for rt in [&mut read, &mut edit] {
        let [_, top, bottom] = bars_of(rt)[0];
        let x = page_left(rt) + INDENT - BAR_GAP - 1.0;
        rt.pointer_move(x, f32::midpoint(top, bottom));
        rt.pointer_down(x, f32::midpoint(top, bottom));
        rt.pointer_up(x, f32::midpoint(top, bottom));
        settle(rt);
    }
    // The click goes to the text beside it.
    let page = edit.state.page.as_ref().expect("the page");
    assert_eq!(page.caret(), 2);
}

#[test]
fn only_rows_near_the_view_have_bars() {
    let markdown = "> a\n>\n".repeat(5000);
    for rt in &in_both_modes(&markdown, 0) {
        let color = quote_bar_color(&theme(false));
        let count = rt.elements().iter().filter(|e| e.fill == color).count();
        assert!((1..300).contains(&count), "{count}");
    }
}

#[test]
fn the_colors_can_be_told_apart() {
    let contrast = |a: rune::Color, b: rune::Color| {
        let (a, b) = (a.luminance() + 0.05, b.luminance() + 0.05);
        a.max(b) / a.min(b)
    };
    for dark in [false, true] {
        let t = theme(dark);
        let (text, bar) = (text_color(true, &t), quote_bar_color(&t));
        for ground in [t.bg, t.card] {
            assert!(contrast(text, ground) >= 4.5, "dark {dark}: text");
        }
        assert!(contrast(text, t.text) >= 1.5, "dark {dark}: plain text");
        assert!(contrast(bar, t.bg) >= 1.5, "dark {dark}: bar");
        assert!(contrast(bar, text) >= 2.0, "dark {dark}: bar and text");
        assert_ne!(bar.luminance() > text.luminance(), dark);
    }
}
