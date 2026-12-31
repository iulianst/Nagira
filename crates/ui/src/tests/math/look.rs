//! How the formulas look.

use super::*;
use crate::math::{Around, Key, Look, Shown};
use crate::page::tests::state;
use crate::style::{body_font, text_color, theme};
use crate::view::code_head::tests::tags;
use crate::view::formulas::{EM, pixels};
use crate::view::items::INDENT;

/// The width of the only formula, which other tests of the engine know the size of.
fn width_of(markdown: &str) -> f32 {
    drawn(markdown).picture()[2]
}

#[test]
fn a_formula_takes_the_place_of_its_source() {
    let mut page = shown("a $x^2$ b\n");
    let before = page.text("a $x^2$ b").rect;
    assert!(page.pictures().is_empty(), "it shows its source at first");
    page.wait();
    let text = page.text("a $x^2$ b").rect;
    assert!(text[3] >= before[3]);
    let [x, y, w, h] = page.picture();
    assert!(x > text[0] && x + w < text[0] + text[2], "{x} {w} {text:?}");
    assert!(y + h * 0.5 > text[1] && y + h * 0.5 < text[1] + text[3]);
}

#[test]
fn a_drawn_formula_has_no_line() {
    let mut page = shown("```math\n\\frac{a}{b}\n```\n");
    assert_eq!(tags(&page.rt), [Some("math".to_owned())]);
    page.wait();
    assert_eq!(page.pictures().len(), 1);
    assert_eq!(tags(&page.rt), []);
}

#[test]
fn a_formula_alone_is_in_the_middle() {
    for source in [
        "$$x$$",
        "$$\na % note\n+b\n$$",
        "```math\nx\n```",
        "```math\na\n+b\n```",
        "> $$\n> x\n> $$",
        "- $$x$$",
    ] {
        let page = drawn(&format!("above\n\n{source}\n\nbelow\n"));
        let [x, y, w, h] = page.picture();
        let page_left = page.text("above").rect[0];
        let indent = if source.starts_with(['>', '-']) {
            INDENT
        } else {
            0.0
        };
        let middle = page_left + f32::midpoint(TEXT, indent);
        assert!(is_near(x + w / 2.0, middle), "{source}: {x} {w} {middle}");
        assert!(y >= page.text("above").rect[1], "{source}");
        assert!(y + h <= page.text("below").rect[1], "{source}");
    }
}

#[test]
fn several_lines_of_source_look_like_one() {
    let one = drawn("$$a+b$$\n").picture();
    let several = drawn("$$\na\n+b\n$$\n").picture();
    let alike = one.iter().zip(several).all(|(a, b)| is_near(*a, b));
    assert!(alike, "{one:?} {several:?}");
}

#[test]
fn all_line_breaks_and_empty_lines_are_drawn_once() {
    for source in [
        "$$a\u{2028}b$$",
        "$$\r\na\r\n$$",
        "$$\na\rb\n$$",
        "```math\n\n\na\n```",
        "a $x\u{2028}y$ b",
        "a $x\ny$ b",
    ] {
        let page = drawn(&format!("{source}\n"));
        assert_eq!(page.pictures().len(), 1, "{source:?}");
    }
}

#[test]
fn a_formula_too_wide_scrolls_alone_and_shrinks_in_a_line() {
    let long = "x+".repeat(100) + "x";
    for source in [format!("$$\n{long}\n$$\n"), format!("$${long}$$\n")] {
        let page = drawn(&source);
        assert!(page.rt.elements().iter().any(|e| e.scroll_axes[0]));
        assert!(
            page.rt
                .instances()
                .iter()
                .any(|i| i.params[1] == KIND_IMAGE)
        );
    }
    let [_, _, width, _] = drawn(&format!("${long}$\n")).picture();
    assert!(width <= TEXT + 10.0, "{width}");
}

#[test]
fn the_wheel_over_a_wide_formula_moves_the_page() {
    let long = "x+".repeat(100) + "x";
    let mut page = drawn(&format!("$${long}$$\n\n{}", long_document(60)));
    let (x, y) = centre(page.text(&format!("$${long}$$")).rect);
    page.rt.wheel(x.min(600.0), y, -30.0);
    settle(&mut page.rt);
    assert!(page.rt.state.scroll_y > 0.0);
}

#[test]
fn what_cannot_be_drawn_is_marked() {
    let marks = |page: &Page| page.rt.instances().len();
    for source in [
        "$\\foo$",
        "$$\\foo$$",
        "$$\n\\foo\n$$",
        "```math\n\\foo\n```",
    ] {
        let mut page = shown(&format!("{source}\n"));
        let text = page
            .rt
            .elements()
            .iter()
            .filter_map(|e| e.text.clone())
            .collect::<Vec<_>>();
        let before = marks(&page);
        page.wait();
        assert_eq!(page.pictures(), NONE);
        assert!(marks(&page) > before, "{source}: no mark is drawn");
        let after = page
            .rt
            .elements()
            .iter()
            .filter_map(|e| e.text.clone())
            .collect::<Vec<_>>();
        assert_eq!(after, text, "the source stays");
    }
}

#[test]
fn a_formula_grows_with_the_zoom_at_once() {
    let mut page = drawn("a $x$ b\n\n$$\ny\n$$\n");
    let before = page.pictures();
    page.zoom_to(20);
    let scale = page.rt.state.font_scale();
    assert!(scale > 1.5);
    // The sides end on whole pixels.
    for round in ["the old picture", "the new one"] {
        let now = page.pictures();
        assert_eq!(now.len(), 2, "{round}");
        for (before, now) in before.iter().zip(&now) {
            assert!(
                (now[2] - before[2] * scale).abs() < 1.5,
                "{round}: {before:?} {now:?}"
            );
        }
        page.wait();
    }
}

#[test]
fn the_formulas_change_with_the_theme() {
    let mut page = drawn("$x$\n");
    let light = page.rt.state.formulas.known();
    page.rt.set_system_dark(true);
    settle(&mut page.rt);
    page.wait();
    let dark = page.rt.state.formulas.known();
    assert_eq!((light.len(), dark.len()), (1, 1));
    assert!(dark[0].1.is_some() && light[0].1 != dark[0].1);
}

#[test]
fn another_screen_draws_again_in_the_same_place() {
    let mut page = drawn("a $x$ b\n");
    let before = page.picture();
    page.rt.set_viewport(WINDOW, 3.0);
    settle(&mut page.rt);
    assert!(page.rt.state.formulas.is_asking());
    page.wait();
    let now = page.picture();
    assert!(
        before.iter().zip(now).all(|(a, b)| is_near(*a, b)),
        "{before:?} {now:?}"
    );
}

#[test]
fn a_formula_is_as_large_as_the_text_around_it() {
    assert!(width_of("# a $x$\n") > width_of("a $x$\n") * 1.3);
    let cell = "| a |\n| --- |\n| $x$ |\n";
    assert!(is_near(width_of(cell), width_of("a $x$\n")));
}

#[test]
fn a_formula_in_a_link_has_its_color() {
    let page = drawn("$x$ [a $y$ b](https://example.com) $z$\n");
    let known = page.rt.state.formulas.known();
    let ink = |tex: &str| {
        known
            .iter()
            .find(|(known, _)| known == tex)
            .and_then(|(_, ink)| *ink)
    };
    assert!(ink("x").is_some());
    assert_eq!(ink("x"), ink("z"));
    assert_ne!(ink("x"), ink("y"));
}

#[test]
fn a_formula_stays_in_its_cell() {
    let long = "x+".repeat(100) + "x";
    let page = drawn(&format!("| a | b |\n| --- | --- |\n| ${long}$ | c |\n"));
    let [x, _, w, _] = page.picture();
    let cell = page.text(&format!("${long}$")).rect;
    assert!(x + w <= cell[0] + cell[2] + 1.0, "{x} {w} {cell:?}");
}

#[test]
fn a_short_formula_keeps_its_size_in_a_table_with_many_columns() {
    let row = |cell: &str| format!("|{}\n", format!(" {cell} |").repeat(30));
    let expected = width_of("a $x_1$\n");
    let page = drawn(&[row("a"), row("---"), row("$x_1$")].concat());
    let widths: Vec<f32> = page.pictures().iter().map(|[_, _, w, _]| *w).collect();
    let is_full = |width: &f32| is_near(*width, expected);
    // Rune leaves out those that are beyond the edge.
    assert!(widths.len() > 10, "{widths:?}");
    assert!(widths.iter().all(is_full), "{widths:?} {expected}");
}

#[test]
fn formulas_that_need_more_room_than_the_page_has_make_the_table_scroll() {
    let row = |cell: &str| format!("|{}\n", format!(" {cell} |").repeat(20));
    let expected = width_of("a $x+y+z$\n");
    let page = drawn(&[row("a"), row("---"), row("$x+y+z$")].concat());
    assert!(is_near(page.pictures()[0][2], expected));
    let elements = page.rt.elements();
    let table = elements.iter().find(|e| e.role == "table").expect("it");
    assert!(table.rect[2] > 20.0 * expected, "{:?}", table.rect);
}

#[test]
fn a_screen_reader_hears_the_source_without_its_signs() {
    for (markdown, heard) in [
        ("a $x^2$ b\n", "a x^2 b"),
        ("$$x^2$$\n", "x^2"),
        ("$$\nx^2\n$$\n", "x^2"),
    ] {
        let page = drawn(markdown);
        let update = page.rt.accessibility_tree();
        let heard_all: Vec<String> = update
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label().or(node.value()).map(|s| s.trim().to_owned()))
            .collect();
        assert!(
            heard_all.iter().any(|h| h == heard),
            "{markdown:?}: {heard_all:?}"
        );
        assert!(!heard_all.iter().any(|h| h.contains('$')), "{heard_all:?}");
    }
}

#[test]
fn a_link_with_a_formula_can_be_clicked() {
    let mut page = drawn("x [a $\\frac{1}{2}$ b](https://a.b)");
    let picture = page.picture();
    let elements = page.rt.elements();
    let links: Vec<_> = elements.iter().filter(|e| e.role == "link").collect();
    assert_eq!(links.len(), 1);
    let (x, y) = centre(picture);
    page.rt.pointer_move(x, y);
    page.rt.pointer_down(x, y);
    page.rt.pointer_up(x, y);
    settle(&mut page.rt);
    assert_eq!(page.rt.take_url_requests(), ["https://a.b"]);
}

#[test]
fn a_formula_in_a_quote_is_gray_like_its_text() {
    let source = "$x$\n\n> $x$\n\n[$x$](u)\n\n> [$x$](u)\n";
    assert_colors_of_text(&drawn(source), "read");
    let mut edit = window(state(source, 0));
    edit.wait();
    assert_colors_of_text(&edit, "edit");
}

/// Each `$x$` of the page is drawn in the color of the text around it.
fn assert_colors_of_text(page: &Page, mode: &str) {
    assert_eq!(page.pictures().len(), 4, "{mode}");
    let formulas = &page.rt.state.formulas;
    for is_quoted in [false, true] {
        let size = body_font(1.0).size;
        let key = Key::new("x", false, Around { size, is_quoted }, false);
        let em = size * EM * pixels(env().scale);
        let look = Look::new(em, text_color(is_quoted, &theme(false)));
        // One in another color would be drawn anew.
        let is_drawn = matches!(formulas.get(&key, look), Shown::Drawn(_));
        assert!(is_drawn && !formulas.is_asking(), "{mode}: {is_quoted}");
    }
}
