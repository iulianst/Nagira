//! Whether Up and Down go one line at a time, also where a line wraps.

use rune::{Key, Mods, Runtime};

use crate::page::keys::tests::{press_with, shift};
use crate::page::tests::{open_at, page, put_caret, state, text};
use crate::tests::helpers::{env, settle};
use crate::{State, view};

/// The paragraphs before and behind the one that wraps. Each has one line.
const AROUND: &str = "word and some more of it, and so on to the end";

fn caret_rect(rt: &Runtime<State>) -> [f32; 4] {
    let caret = rt.input_caret(&page(rt).active_key());
    caret.expect("a caret")
}

/// Presses `key` until the caret is at the end of the document. In each field it goes to the next line each time.
fn walk(source: &str, from: usize, key: &Key, mods: Mods) {
    let mut rt = open_at(source, from as u32);
    let direction = if *key == Key::Down { 1.0 } else { -1.0 };
    let mut presses = 0;
    loop {
        let (place, id) = (page(&rt).active.place, page(&rt).active_key());
        let [_, y, _, height] = caret_rect(&rt);
        let caret = page(&rt).ends().caret;
        press_with(&mut rt, key.clone(), mods);
        presses += 1;
        assert!(presses < 200, "{source}: {key:?} from {from} does not end");
        if (page(&rt).active.place, page(&rt).active_key()) != (place, id) {
            continue;
        }
        let [_, new_y, ..] = caret_rect(&rt);
        let lines = (new_y - y) / height * direction;
        if page(&rt).ends().caret == caret && lines.abs() < 0.1 {
            let is_last = if direction > 0.0 {
                caret as usize >= text(&rt).len() - AROUND.len()
            } else {
                caret as usize <= AROUND.len()
            };
            assert!(is_last, "{source}: {key:?} from {from} stays at {caret}");
            return;
        }
        assert!(
            (0.6..1.6).contains(&lines) || mods.shift && lines.abs() < 0.1,
            "{source}: {key:?} from {from} goes {lines} lines at {caret}"
        );
    }
}

#[test]
fn up_and_down_go_one_line_at_a_time() {
    let long = "x".repeat(80);
    let hebrew = "שלום עולם זה טקסט ארוך מאוד בעברית ".repeat(4) + &"זה טק ".repeat(7) + "זה";
    let words = "of it of it of it and **some** more of it ".repeat(9);
    for middle in [
        format!("- of it of it of it of it of it {long}"),
        format!("of it of {long} it of it {long} a {long} b"),
        format!("# of it of it of it of it of it {long} more"),
        format!("> {words}"),
        format!("| a | b |\n|---|--:|\n| {words}| {words} |"),
        format!("| a | b |\n|:-:|--:|\n| {hebrew} | {hebrew} |"),
        hebrew,
    ] {
        let source = format!("{AROUND}\n\n{middle}\n\n{AROUND}");
        let last = source.len() - AROUND.len();
        for from in [0, 16, 35, AROUND.len()] {
            for mods in [Mods::default(), shift()] {
                walk(&source, from, &Key::Down, mods);
                walk(&source, last + from, &Key::Up, mods);
            }
        }
    }
}

/// A line can break at any mark or space then.
#[test]
fn up_and_down_from_each_place_of_a_cell_with_marks() {
    let words = "w **bold one** and `code` then *more of it* ".repeat(9);
    let table = format!("| a | b |\n|---|---|\n| {words}| {words}|");
    let source = format!("{AROUND}\n\n{table}\n\n{AROUND}");
    let second = AROUND.len() + 2 + table.len() - words.len();
    for from in (second..second + words.len()).step_by(43) {
        walk(&source, from, &Key::Down, Mods::default());
        walk(&source, from, &Key::Up, Mods::default());
    }
}

#[test]
fn up_and_down_pass_images_side_by_side() {
    let images: Vec<_> = (0..30)
        .map(|index| format!("[![{}](u)](v)", &"Build ok"[..3 + index % 6]))
        .collect();
    let images = images.concat();
    let source = format!("{AROUND}\n\nw {images} w\n\n{AROUND}");
    let last = source.len() - AROUND.len();
    for from in (0..=AROUND.len()).step_by(3) {
        walk(&source, from, &Key::Down, Mods::default());
        walk(&source, last + from, &Key::Up, Mods::default());
    }
}

/// The next line is out of view then, and only the caret takes the page there.
#[test]
fn up_and_down_go_one_line_at_a_time_in_code_higher_than_the_window() {
    let lines: Vec<_> = (0..30).map(|line| format!("line {line}\n")).collect();
    let source = format!("```\n{}```\n", lines.concat());
    let mut rt = Runtime::new(state(&source, 6), view, (900.0, 300.0), env());
    settle(&mut rt);
    let line = |rt: &Runtime<State>| {
        let before = &source[..page(rt).ends().caret as usize];
        before.matches('\n').count()
    };
    for wanted in (2..=30).chain((1..30).rev()) {
        let key = if line(&rt) < wanted {
            Key::Down
        } else {
            Key::Up
        };
        press_with(&mut rt, key, Mods::default());
        assert_eq!(line(&rt), wanted);
    }
}

/// Its text takes several lines, and the caret has no place in it. The same with a formula that is not drawn yet. Each press takes the caret on.
#[test]
fn up_and_down_pass_an_image_whose_text_wraps() {
    let image = format!("![{}](u)", "text of an image ".repeat(20));
    let mut middles = vec![
        format!("some words of it {image} and more words"),
        format!("{image} and more words"),
        format!("some words of it {image}"),
        format!("**[{image}](v)** and {image}{image}"),
        image,
        format!(
            "some words of it ${}$ and more words",
            "a + b ".repeat(40).trim_end()
        ),
    ];
    let cell = "of it ![alt text](u) and [![another alt text](u)](v) ".repeat(6);
    middles.push(format!(
        "| a | b | c |\n|---|--:|---|\n|{cell}|{cell}|{cell}|"
    ));
    for (middle, width) in middles
        .iter()
        .flat_map(|middle| [(middle, 900.0), (middle, 420.0)])
    {
        let source = format!("{AROUND}\n\n{middle}\n\n{AROUND}");
        let last = source.len() - AROUND.len();
        for from in (0..=AROUND.len()).step_by(23) {
            for (from, key) in [(from, Key::Down), (last + from, Key::Up)] {
                let mut rt = Runtime::new(state(&source, from as u32), view, (width, 700.0), env());
                rt.update(|s, tx| tx.scroll_into_view(s.caret_row_key()));
                settle(&mut rt);
                put_caret(&mut rt, from as u32);
                let is_there = |caret: usize| match key {
                    Key::Down => caret >= last,
                    _ => caret <= AROUND.len(),
                };
                while !is_there(page(&rt).ends().caret as usize) {
                    // Both sides of a line break are at the same byte, and the page can scroll.
                    let place = |rt: &Runtime<State>| {
                        let y = caret_rect(rt)[1] + rt.state.scroll_y;
                        (page(rt).ends().caret, y.round())
                    };
                    let was = place(&rt);
                    press_with(&mut rt, key.clone(), Mods::default());
                    let now = place(&rt);
                    assert!(
                        now != was,
                        "{source}: {key:?} from {from} at {width} stays at {now:?}"
                    );
                }
            }
        }
    }
}
