//! The ground behind the drawing of an open formula in Edit mode.

use nagira_render::Role;
use rune::{Key, PaintCommand};

use super::fields::{editing, open_drawing, open_formula, open_tex, press};
use super::*;
use crate::math::MARGIN;
use crate::page::tests::{click_at, page as edit_page};
use crate::style::{body_font, font, selection_fill, theme};
use crate::view::formulas::EM;

/// How far the ground reaches around the formula and its carets, in points.
const SPACE: f32 = 3.0;

/// Where the page begins below the bars, in points.
const PAGE_TOP: f32 = 60.0;

/// Each kind of place that a formula can have.
const PLACES: [&str; 12] = [
    "a $x$ b",
    "$\\frac{x}{2}$ at the start",
    "at the end $x^2$",
    "`a`$\\frac{x}{2}$`b` between",
    "# a $x$ b",
    "above\n\n$$\\frac{x}{2}$$\n\nbelow",
    "above\n\n$$\nx\n$$\n\nbelow",
    "above\n$$\\frac{x}{2}$$\nbelow",
    "- a $x$\n- b",
    "> $$x$$",
    "| $x$ | b |\n|---|---|\n| c | d |",
    "| a | b |\n|---|---|\n| $\\frac{x}{2}$ | d |",
];

/// A formula with a line of its own that is wider than the page.
fn wide() -> String {
    format!("above\n\n$$\\frac{{x}}{{2}}{}$$\n\nbelow", "+a".repeat(60))
}

/// The page of `source` with the caret at its start, and all in it drawn.
fn closed(source: &str) -> Page {
    editing(&format!("|{source}"))
}

/// Opens the only formula with a click on its start.
fn open(page: &mut Page) {
    let [x, y, _, height] = page.picture();
    click_at(&mut page.rt, x + 5.0, y + height / 2.0);
    settle(&mut page.rt);
    page.rest();
    assert!(edit_page(&page.rt).caret_in_drawing().is_some());
}

fn opened(source: &str) -> Page {
    let mut page = closed(source);
    open(&mut page);
    page
}

/// A part of the window, as `[left, top, right, bottom]`.
type Sides = [f32; 4];

fn sides([x, y, w, h]: [f32; 4]) -> Sides {
    [x, y, x + w, y + h]
}

/// What is painted of the only ground, and how many texts of a field beside it are painted before it.
fn ground(page: &mut Page) -> (Sides, usize) {
    let color = selection_fill(&theme(false));
    let snapshot = page.rt.frame_snapshot(0.0).snapshot;
    let mut clips: Vec<Option<Sides>> = Vec::new();
    let mut texts = Vec::new();
    let mut found = Vec::new();
    for command in &snapshot.commands {
        match command {
            PaintCommand::PushClip(shape) => clips.push(Some(sides(shape.rect))),
            PaintCommand::PushTransform(_) | PaintCommand::PushOpacityGroup(_) => clips.push(None),
            PaintCommand::Pop => {
                clips.pop();
            }
            PaintCommand::Text(run) => {
                let key = run.key.as_deref().unwrap_or_default();
                if key.starts_with("field-") || key.starts_with("cell-") {
                    texts.push(run.baseline_origin[1]);
                }
            }
            PaintCommand::Fill {
                shape, color: own, ..
            } if *own == color => {
                let all = sides(shape.rect);
                let seen = clips.iter().flatten().fold(all, |seen, clip| {
                    [
                        seen[0].max(clip[0]),
                        seen[1].max(clip[1]),
                        seen[2].min(clip[2]),
                        seen[3].min(clip[3]),
                    ]
                });
                let is_beside = |y: &&f32| seen[1] <= **y && **y < seen[3];
                found.push((seen, texts.iter().filter(is_beside).count()));
            }
            _ => {}
        }
    }
    assert_eq!(found.len(), 1, "{found:?}");
    found[0]
}

/// The parts of the window that hold both of these.
fn around(a: Sides, b: Sides) -> Sides {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// The only picture, without the margin that it has for letters that reach out of it.
fn drawing(page: &Page, source: &str) -> Sides {
    let font = if source.starts_with('#') {
        font(Role::Heading(1), 1.0)
    } else {
        body_font(1.0)
    };
    let margin = MARGIN * EM * font.size;
    let [left, top, right, bottom] = sides(page.picture());
    [left + margin, top + margin, right - margin, bottom - margin]
}

fn assert_near(own: &[f32], expected: &[f32], most: f32, what: &str) {
    let is_same = own.iter().zip(expected).all(|(a, b)| (a - b).abs() <= most);
    assert!(is_same, "{what:?}: {own:?} and {expected:?}");
}

#[test]
fn the_ground_has_room_for_the_formula_and_its_carets() {
    for source in PLACES {
        let mut page = opened(source);
        press(&mut page, Key::Home);
        let mut all = drawing(&page, source);
        let (own, texts) = ground(&mut page);
        assert_eq!(texts, 0, "{source:?}: it is behind the text");
        let mut carets = 0;
        while let Some([x, y, height]) = edit_page(&page.rt).caret_in_drawing() {
            assert_eq!(ground(&mut page).0, own, "{source:?}: it stays");
            all = around(all, [x, y, x, y + height]);
            carets += 1;
            press(&mut page, Key::Right);
        }
        assert!(carets > 1, "{source:?}");
        let [left, top, right, bottom] = all;
        let expected = [left - SPACE, top - SPACE, right + SPACE, bottom + SPACE];
        assert_near(&own, &expected, 1.0, source);
    }
}

#[test]
fn the_ground_of_a_wide_formula_is_not_cut_off_at_its_ends() {
    let mut page = opened(&wide());
    let caret = |page: &Page| edit_page(&page.rt).caret_in_drawing().expect("a caret");
    press(&mut page, Key::Home);
    let [_, top, height] = caret(&page);
    let start = page.text("above").rect[0];
    let [left, own_top, _, bottom] = ground(&mut page).0;
    assert_near(&[left], &[start - SPACE], 1.0, "its start");
    assert!(own_top <= top - SPACE + 1.0 && top + height + SPACE - 1.0 <= bottom);
    // The caret in the denominator reaches down the most.
    press(&mut page, Key::Right);
    press(&mut page, Key::Down);
    let [_, top, height] = caret(&page);
    assert_near(&[bottom], &[top + height + SPACE], 1.0, "its lower edge");
    let source = wide().replacen("a$$", "a|$$", 1);
    let mut page = open_drawing(&source);
    let [x, ..] = caret(&page);
    let [_, _, right, _] = ground(&mut page).0;
    assert_near(&[right], &[x + SPACE], 1.0, "its end");
}

#[test]
fn the_ground_of_a_wide_formula_is_not_cut_off_above_and_below() {
    for steps in [-5, 0, 8] {
        let mut page = editing(&wide().replacen("$$", "$$|", 1));
        page.zoom_to(steps);
        page.rest();
        open_formula(&mut page);
        page.rest();
        let [_, top, _, bottom] = ground(&mut page).0;
        // The caret in the numerator reaches up the most, and the one in the denominator down.
        for is_top in [true, false] {
            press(&mut page, Key::Home);
            press(&mut page, Key::Right);
            if !is_top {
                press(&mut page, Key::Down);
            }
            let caret = edit_page(&page.rt).caret_in_drawing();
            let [_, y, height] = caret.expect("a caret");
            let (own, expected) = if is_top {
                (top, y - SPACE)
            } else {
                (bottom, y + height + SPACE)
            };
            assert_near(&[own], &[expected], 1.0, &format!("{steps} {is_top}"));
        }
    }
}

#[test]
fn the_ground_and_the_caret_stay_at_the_formula_after_a_zoom() {
    for source in ["a $|x$ b", "above\n\n$$|x$$\n\nbelow"] {
        for steps in [-5, 5] {
            let place = |page: &mut Page| {
                let caret = edit_page(&page.rt).caret_in_drawing().expect("a caret");
                (ground(page).0, caret)
            };
            let mut page = open_drawing(source);
            page.zoom_to(steps);
            page.rest();
            let own = place(&mut page);
            let mut page = editing(source);
            page.zoom_to(steps);
            page.rest();
            open_formula(&mut page);
            page.rest();
            let expected = place(&mut page);
            assert_near(&own.0, &expected.0, 0.5, source);
            assert_near(&own.1, &expected.1, 0.5, source);
        }
    }
}

#[test]
fn the_ground_of_a_formula_that_is_edited_as_tex_has_the_same_room() {
    let source = "a $|\\frac{x}{2}$ b";
    let mut page = editing(source);
    open_tex(&mut page);
    page.rest();
    let [left, top, right, bottom] = drawing(&page, source);
    let expected = [left - SPACE, top - SPACE, right + SPACE, bottom + SPACE];
    let (own, texts) = ground(&mut page);
    assert_near(&own, &expected, 1.0, source);
    assert_eq!(texts, 0);
}

/// Where each letter and picture of the page is.
fn places(page: &mut Page) -> Vec<(String, [f32; 4])> {
    // A snapshot leaves no pictures.
    let pictures = page.pictures();
    let snapshot = page.rt.frame_snapshot(0.0).snapshot;
    let mut all: Vec<_> = Vec::new();
    for command in &snapshot.commands {
        if let PaintCommand::Text(run) = command {
            let [x, y] = run.baseline_origin;
            let text = run.display[run.bytes.clone()].to_owned();
            // The bars above the page change with an edit. The field over the drawing has no letters that are seen.
            if y > PAGE_TOP && run.color.a > 0.0 {
                all.push((text, [x, y, 0.0, 0.0]));
            }
        }
    }
    all.extend(
        pictures
            .into_iter()
            .map(|rect| ("a picture".to_owned(), rect)),
    );
    all
}

fn assert_same(own: &[(String, [f32; 4])], expected: &[(String, [f32; 4])], what: &str) {
    let texts = |all: &[(String, [f32; 4])]| -> Vec<String> {
        all.iter().map(|(text, _)| text.clone()).collect()
    };
    assert_eq!(texts(own), texts(expected), "{what:?}");
    for ((text, own), (_, expected)) in own.iter().zip(expected) {
        assert_near(own, expected, 0.01, &format!("{what} {text}"));
    }
}

#[test]
fn nothing_moves_when_a_formula_opens_and_closes() {
    for source in PLACES {
        // What is below tells the height.
        let source = &format!("{source}\n\nlast");
        let mut page = closed(source);
        let before = places(&mut page);
        page.rt.frame(FRAME);
        open(&mut page);
        assert_same(&places(&mut page), &before, source);
        press(&mut page, Key::Escape);
        page.rest();
        assert!(!edit_page(&page.rt).is_in_open());
        assert_same(&places(&mut page), &before, source);
    }
}

#[test]
fn nothing_moves_when_a_wide_formula_opens() {
    let source = wide().replacen("$$", "$$|", 1);
    let mut page = editing(&source);
    let before = places(&mut page);
    page.rt.frame(FRAME);
    open_formula(&mut page);
    page.rest();
    assert!(edit_page(&page.rt).caret_in_drawing().is_some());
    assert_same(&places(&mut page), &before, &source);
}

#[test]
fn a_formula_that_is_typed_in_is_where_a_closed_one_is() {
    for source in PLACES {
        let source = &format!("{source}\n\nlast");
        let mut page = opened(source);
        press(&mut page, Key::Home);
        press(&mut page, Key::Text("m".to_owned()));
        page.rest();
        let start = source.find('$').expect("a formula");
        let start = start + source[start..].find(['x', '\\']).expect("its TeX");
        let (before, behind) = source.split_at(start);
        let mut closed = closed(&format!("{before}m{behind}"));
        assert_same(&places(&mut page), &places(&mut closed), source);
    }
}

#[test]
fn a_click_on_the_room_around_a_formula_is_beside_it() {
    let mut page = open_drawing("a $|x$ b");
    let [_, top, right, bottom] = ground(&mut page).0;
    click_at(&mut page.rt, right - 0.5, f32::midpoint(top, bottom));
    settle(&mut page.rt);
    page.rest();
    assert!(!edit_page(&page.rt).is_in_open());
}

#[test]
fn a_click_on_the_edge_of_a_text_beside_a_wide_formula_is_in_that_text() {
    let source = wide();
    for steps in [0, 8] {
        let mut page = editing(&source.replacen("$$", "$$|", 1));
        page.zoom_to(steps);
        page.rest();
        for (text, is_above) in [("above", true), ("below", false)] {
            let [x, top, _, height] = page.text(text).rect;
            let y = if is_above {
                top + height - 0.5
            } else {
                top + 0.5
            };
            click_at(&mut page.rt, x + 1.0, y);
            settle(&mut page.rt);
            let start = source.find(text).expect("the text") as u32;
            assert_eq!(edit_page(&page.rt).caret(), start, "{steps} {text}");
        }
    }
}
