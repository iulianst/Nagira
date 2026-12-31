//! How a `math` block looks in Edit mode.

use super::*;
use crate::page::tests::{page as edit_page, state};
use crate::view::items::INDENT;

/// The page of `markdown` in Edit mode, with the caret at byte `caret`, before its formulas are there.
fn waiting(markdown: &str, caret: u32) -> Page {
    window(state(markdown, caret))
}

fn editing(markdown: &str, caret: u32) -> Page {
    let mut page = waiting(markdown, caret);
    page.wait();
    page
}

/// The lines in the color of the links, which only the frame has here.
fn frames(page: &Page) -> Vec<[f32; 4]> {
    let elements = page.rt.elements();
    let color = |e: &ElementInfo| e.border_color.filter(|color| color.a > 0.0);
    let in_page = elements.iter().filter(|e| e.path.contains("/doc/"));
    let framed = in_page.filter(|e| color(e).is_some() && e.role != "code");
    framed.map(|e| e.rect).collect()
}

const WIDE: &str = "x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x\
    +x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x+x";

#[test]
fn a_block_is_drawn_where_read_mode_draws_it() {
    let wide = format!("above\n\n```math\n{WIDE}\n```\n");
    for source in [
        "above\n\n```math\nx^2\n```\n\nbelow\n",
        "above\n\n> ```math\n> x\n> + y\n> ```\n",
        "above\n\n- a\n\n  ```math\n  x\n  ```\n",
        &wide,
    ] {
        let read = drawn(source).pictures();
        let inside = source.find("math").expect("a block") as u32;
        for caret in [0, inside] {
            assert_eq!(
                editing(source, caret).pictures(),
                read,
                "{source:?} {caret}"
            );
        }
    }
}

#[test]
fn only_the_block_with_the_caret_has_a_frame() {
    for (source, depth) in [
        ("above\n\n```math\n\\sum_{i=1}^n x\n```\n\nbelow\n", 0.0),
        (
            "above\n\n> ```math\n> \\sum_{i=1}^n x\n> ```\n\nbelow\n",
            1.0,
        ),
        (
            "above\n\n- a\n\n  ```math\n  \\sum_{i=1}^n x\n  ```\n\nbelow\n",
            1.0,
        ),
    ] {
        assert_eq!(frames(&editing(source, 0)), NONE);
        let inside = source.find("math").expect("a block") as u32;
        let page = editing(source, inside);
        let frames = frames(&page);
        assert_eq!(frames.len(), 1, "{source:?}");
        let [left, top, width, height] = frames[0];
        let row = page.text("above").rect[0] + depth * INDENT;
        assert!(is_near(left, row - 3.0), "{source:?}: {left} {row}");
        assert!(is_near(width, TEXT - depth * INDENT + 6.0), "{width}");
        // The margins of the picture are empty.
        let [x, y, w, h] = page.picture();
        assert!(left < x && x + w < left + width, "{source:?}");
        assert!(top < y + 2.0 && y + h - 2.0 < top + height, "{source:?}");
        // It takes no room.
        let below = |caret| editing(source, caret).text("below").rect;
        assert_eq!(below(0), below(inside));
    }
}

#[test]
fn the_source_does_not_show_before_the_drawing() {
    let source = "above\n\n```math\nx^2\n```\n\nbelow\n";
    for caret in [0, 12] {
        let mut page = waiting(source, caret);
        assert_eq!(page.pictures(), NONE);
        let shows = |page: &Page| {
            let elements = page.rt.elements();
            let found = |e: &ElementInfo| e.text.as_deref() == Some("x^2");
            elements.iter().any(|e| found(e) && e.opacity > 0.0)
        };
        assert!(!shows(&page));
        let below = page.text("below").rect[1];
        page.wait();
        assert_eq!(page.pictures().len(), 1);
        // The room for it is about that of a line.
        assert!((page.text("below").rect[1] - below).abs() < 12.0);
    }
}

#[test]
fn a_block_that_cannot_be_drawn_is_its_code() {
    let source = "above\n\n```math\n\\foo\n```\n\nbelow\n";
    let read = drawn(source);
    for caret in [0, 12] {
        let page = editing(source, caret);
        assert_eq!(page.pictures(), NONE);
        assert_eq!(page.text("\\foo").rect, read.text("\\foo").rect);
    }
}

#[test]
fn a_block_is_drawn_again_after_each_change_of_mode_and_theme() {
    let mut page = drawn("above\n\n```math\nx\n```\n");
    let before = page.picture();
    page.rt.set_system_dark(true);
    page.show(Mode::Edit);
    page.wait();
    let after = page.picture();
    assert!(before.iter().zip(after).all(|(a, b)| is_near(*a, b)));
    page.show(Mode::Read);
    page.wait();
    assert!(
        before
            .iter()
            .zip(page.picture())
            .all(|(a, b)| is_near(*a, b))
    );
}

#[test]
fn a_click_on_the_drawing_takes_the_caret_there() {
    let mut page = editing("above\n\n```math\nx^2\n```\n\nbelow\n", 0);
    let (x, y) = centre(page.picture());
    page.rt.pointer_move(x, y);
    page.rt.pointer_down(x, y);
    page.rt.pointer_up(x, y);
    settle(&mut page.rt);
    assert_eq!(edit_page(&page.rt).caret(), 15);
    assert_eq!(frames(&page).len(), 1);
}
