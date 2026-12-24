use super::*;

/// An SVG of 200 by 40 points, with `content` in it.
fn svg(content: &str) -> String {
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"200\" height=\"40\">{content}</svg>")
}

/// How many pixels are painted, and how wide the painted part is.
fn painted(svg: &str) -> (usize, u32) {
    let (width, _, rgba) =
        draw_with_text(svg.as_bytes(), ImageLimits::new()).expect("a drawn image");
    let pixels = rgba.as_chunks::<4>().0.iter().enumerate();
    let columns: Vec<u32> = pixels
        .filter(|(_, pixel)| pixel[3] > 0)
        .map(|(index, _)| index as u32 % width)
        .collect();
    let first = columns.iter().min().copied().unwrap_or_default();
    let last = columns.iter().max().copied().unwrap_or_default();
    (columns.len(), last - first)
}

/// Whether the system has `family`. The tests that need one do nothing without it.
fn has(family: &str) -> bool {
    !installed_family_files(family).is_empty()
}

fn has_any_font() -> bool {
    [SANS_SERIF, SERIF, MONOSPACE]
        .iter()
        .flat_map(|names| names.iter())
        .any(|name| has(name))
}

#[test]
fn text_is_drawn_whatever_font_it_names() {
    if !has_any_font() {
        return;
    }
    let of = |attributes: &str| {
        painted(&svg(&format!(
            "<text x=\"5\" y=\"30\" font-size=\"20\" {attributes}>Hello</text>"
        )))
    };
    for attributes in [
        "",
        "font-family=\"sans-serif\"",
        "font-family=\"No Such Font\"",
        "font-family=\"Verdana,Geneva,DejaVu Sans,sans-serif\"",
        "style=\"font-family:&quot;Arial&quot;, monospace\"",
    ] {
        assert!(of(attributes).0 > 100, "{attributes}");
    }
}

#[test]
fn a_named_font_is_used() {
    if !has("Arial") || !has("Courier New") {
        return;
    }
    let width = |family: &str| {
        painted(&svg(&format!(
            "<text x=\"5\" y=\"30\" font-size=\"20\" font-family=\"{family}\">iiiiii</text>"
        )))
        .1
    };
    assert!(width("Courier New") > 2 * width("Arial"));
    assert!(width("monospace") > 2 * width("sans-serif"));
}

/// The kind of font after an installed one is not used, so it does not stand in for other text.
#[test]
fn text_with_no_font_does_not_get_the_one_of_other_text() {
    if !has("Arial") || !has("Courier New") {
        return;
    }
    let width = |other: &str| {
        painted(&svg(&format!(
            "<style>.a {{ font-family: {other} }}</style><text x=\"5\" y=\"30\" font-size=\"20\">iiiiii</text>"
        )))
        .1
    };
    assert_eq!(width("Courier New, monospace"), width("Arial"));
}

#[test]
fn only_an_svg_with_text_is_drawn_here() {
    let limits = ImageLimits::new();
    assert!(draw_with_text(b"\x89PNG\r\n\x1a\ntext", limits).is_none());
    assert!(draw_with_text(b"text", limits).is_none());
    assert!(draw_with_text(svg("<rect/>").as_bytes(), limits).is_none());
    assert!(draw_with_text(b"<svg><text>", limits).is_none(), "broken");
}

#[test]
fn the_families_of_an_svg_are_found_however_they_are_written() {
    let lists = |svg: &str| -> Vec<Vec<String>> {
        let lists = family_lists(svg).into_iter();
        lists
            .map(|list| list.into_iter().map(str::to_owned).collect())
            .collect()
    };
    let expected = [["Segoe UI", "Arial"]];
    for svg in [
        "<text font-family=\"Segoe UI,Arial\" x=\"1\">a, b</text>",
        "<text font-family = \"'Segoe UI', Arial\">a</text>",
        "<text font-family='\"Segoe UI\" , Arial'>a</text>",
        "<text style=\"font-family:'Segoe UI',Arial\" x=\"1\">a, b</text>",
        "<text style=\"font-family: Segoe UI, Arial; fill: red\">a</text>",
        "<style>text { font-family: \"Segoe UI\", Arial }</style>",
        "<style>text { font-family: Segoe UI, Arial !important; }</style>",
    ] {
        assert_eq!(lists(svg), expected, "{svg}");
    }
    assert_eq!(lists("font-family"), [[""; 0]; 0]);
    assert_eq!(lists("font-family: 'Arial"), [[""; 0]; 0], "no end");
}

/// An image from the web decides how many fonts it names, and looking for one takes time.
#[test]
fn a_long_list_of_families_is_cut() {
    let svg =
        "font-family: a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r, s, t, u;".repeat(500);
    let names: usize = family_lists(&svg).iter().map(Vec::len).sum();
    assert!(names <= MAX_FAMILIES, "{names}");
}
