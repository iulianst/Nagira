//! Whether the mounted blocks fill the view while scrolling.

mod common;

use common::*;
use edit_trial_spike::page::{Others, PAGE_KEY, Page, view};
use rune::{Env, Runtime};

/// The size of the trial's window: wide enough that a paragraph needs fewer lines than its source.
const SIZE: (f32, f32) = (900.0, 640.0);
const PAD: f32 = 24.0;

/// Sections with a paragraph, a quote and a list, each written over several lines.
fn long() -> String {
    "## Section\n\nA paragraph is written\nover **two bold\nlines** and has a [link](https://example.com).\n\n\
     > A quote goes\n> over two lines.\n\n- First item\n- Second item\n\n"
        .repeat(60)
}

/// The empty space at the top and bottom of the view, in points.
fn blank(rt: &Runtime<Page>) -> (f32, f32) {
    let (mut top, mut bottom) = (f32::MAX, f32::MIN);
    for e in rt.elements() {
        if e.key.as_deref().is_some_and(|k| k.starts_with("row-")) {
            top = top.min(e.rect[1]);
            bottom = bottom.max(e.rect[1] + e.rect[3]);
        }
    }
    (top.max(0.0), (SIZE.1 - bottom).max(0.0))
}

#[test]
fn the_view_is_filled_while_scrolling() {
    // A slow scroll, a fast one, and one of more than a view a frame.
    for step in [40.0, 300.0, 900.0] {
        check(step);
    }
}

fn check(step: f32) {
    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(Page::new(&long(), Others::ReadOnly), view, SIZE, env);
    settle(&mut rt);
    let mut worst = (0.0_f32, 0.0_f32);
    let mut y = 0.0;
    let frames = (6000.0 / step) as usize;
    for frame in 0..2 * frames {
        // Down, then up again.
        y += if frame < frames { step } else { -step };
        rt.update(move |_, tx| tx.scroll_to_y(PAGE_KEY, y));
        rt.frame(1.0 / 60.0);
        let (top, bottom) = blank(&rt);
        worst = (worst.0.max(top), worst.1.max(bottom));
    }
    println!("{step} points a frame: {worst:?}");
    assert!(
        worst.0 <= PAD && worst.1 <= PAD,
        "blank top and bottom: {worst:?}, {step} points a frame"
    );
}
