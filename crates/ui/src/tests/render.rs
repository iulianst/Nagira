use super::helpers::*;
use crate::style::*;
use crate::view::items::*;
use crate::view::*;
use crate::*;
use nagira_render::Role;
use rune::tok::{self};
use rune::{Env, Runtime};

#[test]
fn the_view_builds_and_frames_a_document() {
    let mut rt = Runtime::new(state_of("# Title\n\nbody\n"), view, (480.0, 320.0), env());
    rt.frame(0.0);
    assert!(rt.find("doc").is_some());
}

#[test]
fn an_empty_document_still_frames() {
    let mut rt = Runtime::new(State::default(), view, (480.0, 320.0), env());
    rt.frame(0.0);
}

#[test]
fn a_table_renders_as_an_aligned_grid_with_header_and_body_cells() {
    let markdown = "| Name | Score | Note |\n| :--- | :---: | ---: |\n| alpha | 1 | first |\n| beta | 20 | second |\n";
    let mut rt = Runtime::new(state_of(markdown), view, (600.0, 400.0), env());
    rt.frame(0.0);
    let elements = rt.elements();
    let table = elements
        .iter()
        .find(|e| e.role == "table")
        .expect("a table element");
    let headers: Vec<_> = elements
        .iter()
        .filter(|e| e.role == "columnheader")
        .collect();
    let cells: Vec<_> = elements.iter().filter(|e| e.role == "cell").collect();
    assert_eq!(
        headers
            .iter()
            .filter_map(|e| e.text.as_deref())
            .collect::<Vec<_>>(),
        ["Name", "Score", "Note"]
    );
    assert_eq!(cells.len(), 6);
    // Headers are bold; body cells are regular.
    for header in &headers {
        let style = header.text_style.as_ref().expect("header text style");
        assert_eq!(style.weight, 600.0);
    }
    for cell in &cells {
        let style = cell.text_style.as_ref().expect("cell text style");
        assert_eq!(style.weight, 400.0);
    }
    // Every cell lies inside the table, and columns share left edges and widths.
    for cell in headers.iter().chain(cells.iter()) {
        assert!(cell.rect[0] >= table.rect[0], "cell left of table");
        assert!(
            cell.rect[0] + cell.rect[2] <= table.rect[0] + table.rect[2],
            "cell right of table"
        );
    }
    let by_text = |text: &str| {
        elements
            .iter()
            .find(|e| e.text.as_deref() == Some(text))
            .unwrap_or_else(|| panic!("missing cell {text}"))
    };
    for (top, bottom) in [("Name", "alpha"), ("Score", "1"), ("Note", "first")] {
        let a = by_text(top).rect;
        let b = by_text(bottom).rect;
        assert_eq!(a[0], b[0], "column left edges align: {top} / {bottom}");
        assert_eq!(a[2], b[2], "column widths align: {top} / {bottom}");
        assert!(a[1] < b[1], "body row sits below the header: {top}");
    }
    // Cells in the same row share a top edge and height.
    let name = by_text("Name").rect;
    let score = by_text("Score").rect;
    let note = by_text("Note").rect;
    assert_eq!(name[1], score[1]);
    assert_eq!(name[1], note[1]);
    assert_eq!(name[3], score[3]);
    assert_eq!(name[3], note[3]);
}

#[test]
fn the_document_column_stays_at_page_width_and_centers_in_a_wide_window() {
    let mut rt = Runtime::new(state_of("# Title\n\nbody\n"), view, (1600.0, 800.0), env());
    rt.frame(0.0);
    let elements = rt.elements();
    let rect_of = |key: &str| {
        elements
            .iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("missing {key}"))
            .rect
    };
    let doc = rect_of("doc");
    let area = rect_of("doc-area");
    assert!(
        (doc[2] - PAGE_WIDTH).abs() <= 0.5,
        "doc width {} should be {PAGE_WIDTH}",
        doc[2]
    );
    let left = doc[0] - area[0];
    let right = area[0] + area[2] - (doc[0] + doc[2]);
    assert!(
        (left - right).abs() <= 0.5,
        "page margins {left} and {right} should match"
    );
}

#[test]
fn long_table_cell_text_wraps_inside_the_page_instead_of_widening_the_table() {
    let markdown = "| Short | Long | Number |\n| --- | :--- | ---: |\n| a | This is a long cell with many words that should wrap onto several lines inside its column instead of pushing the table off the side of the window. | 123 |\n| b | short | 4 |\n";
    let mut rt = Runtime::new(state_of(markdown), view, (480.0, 400.0), env());
    rt.frame(0.0);
    let elements = rt.elements();
    let doc = elements
        .iter()
        .find(|e| e.key.as_deref() == Some("doc"))
        .expect("doc column");
    let table = elements
        .iter()
        .find(|e| e.role == "table")
        .expect("a table element");
    assert!(
        table.rect[0] + table.rect[2] <= doc.rect[0] + doc.rect[2] + 0.5,
        "table extends past the document column"
    );
    let header = elements
        .iter()
        .find(|e| e.role == "columnheader")
        .expect("a header cell");
    let long = elements
        .iter()
        .find(|e| e.role == "cell" && e.text.as_deref().is_some_and(|t| t.starts_with("This is")))
        .expect("the long cell");
    assert!(
        long.rect[3] > header.rect[3],
        "wrapped cell height {} should exceed one line {}",
        long.rect[3],
        header.rect[3]
    );
    assert!(
        long.rect[0] + long.rect[2] <= table.rect[0] + table.rect[2] + 0.5,
        "wrapped cell spills past the table"
    );
}

#[test]
fn code_blocks_render_in_a_bordered_box_and_wrap_long_lines() {
    let markdown = "```rust\nfn main() { println!(\"a long line of code that has to wrap inside the box instead of spilling past its border\"); }\n```\n";
    let mut rt = Runtime::new(state_of(markdown), view, (400.0, 300.0), env());
    rt.frame(0.0);
    let elements = rt.elements();
    let theme = tok::theme(false);
    let code = elements
        .iter()
        .find(|e| e.role == "code")
        .expect("code box");
    let text = elements
        .iter()
        .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with("fn main")))
        .expect("code text");
    assert_eq!(code.fill, theme.card);
    assert_eq!(code.border_color, Some(theme.card_border));
    assert!(code.radius > 0.0, "code box should have rounded corners");
    assert!(
        code.inset[0] > 0.0 && code.inset[1] > 0.0,
        "code box padding"
    );
    assert!(text.wrap, "code text should wrap");
    assert!(text.rect[0] >= code.rect[0] + code.inset[0] - 0.5);
    assert!(text.rect[1] >= code.rect[1] + code.inset[1] - 0.5);
    assert!(
        text.rect[0] + text.rect[2] <= code.rect[0] + code.rect[2] + 0.5,
        "code text spills past its box"
    );
    let line_height = text
        .text_style
        .as_ref()
        .expect("code text style")
        .line_height;
    assert!(
        text.rect[3] > line_height * 1.5,
        "wrapped code height {} should span several lines of {}",
        text.rect[3],
        line_height
    );
    assert_eq!(text.text_color, Some(theme.text));
}

#[test]
fn soft_line_breaks_in_prose_reflow_on_one_line() {
    let markdown = "one\ntwo\nthree\n\n- item\n  wrapped\n";
    let mut rt = Runtime::new(state_of(markdown), view, (600.0, 400.0), env());
    rt.frame(0.0);
    let elements = rt.elements();
    let find = |text: &str| {
        elements
            .iter()
            .find(|e| e.text.as_deref() == Some(text))
            .unwrap_or_else(|| panic!("missing text {text}"))
    };
    for text in ["one two three", "• item wrapped"] {
        let paragraph = find(text);
        let height = paragraph
            .text_style
            .as_ref()
            .expect("text style")
            .line_height;
        assert!(
            paragraph.rect[3] <= height * 1.5,
            "{text}: wrapped text should fit one line, height {} vs line {height}",
            paragraph.rect[3]
        );
    }
}

#[test]
fn inline_code_renders_as_monospace_chips_in_rows_and_table_cells() {
    let markdown = "Use `inline` now.\n\n| Name |\n| --- |\n| `cell` |\n";
    let close = |a: rune::Color, b: rune::Color| {
        let (a, b) = (a.premul_srgb(1.0), b.premul_srgb(1.0));
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3)
    };
    assert_ne!(
        theme(false).card,
        theme(true).card,
        "light and dark card fills differ"
    );

    for dark in [false, true] {
        let mut rt = Runtime::new(
            state_of(markdown),
            view,
            (600.0, 400.0),
            Env {
                system_dark: dark,
                scale: 2.0,
            },
        );
        rt.frame(0.0);
        let t = theme(dark);
        let elements = rt.elements();
        let paragraph = elements
            .iter()
            .position(|e| e.text.as_deref() == Some("Use inline now."))
            .expect("paragraph text");
        let cell = elements
            .iter()
            .position(|e| e.role == "cell" && e.text.as_deref() == Some("cell"))
            .expect("table cell");

        let snapshot = rt.frame_snapshot(0.0).snapshot;
        let commands = &snapshot.commands;
        for (kind, index, code) in [("paragraph", paragraph, 4..10), ("cell", cell, 0..4)] {
            let runs: Vec<_> = commands
                .iter()
                .filter_map(|cmd| match cmd {
                    rune::PaintCommand::Text(run)
                        if run.element_index == Some(index)
                            && run.bytes.start < code.end
                            && code.start < run.bytes.end =>
                    {
                        Some(run)
                    }
                    _ => None,
                })
                .collect();
            assert!(!runs.is_empty(), "{kind}: no shaped runs over inline code");
            for run in &runs {
                assert_eq!(
                    run.style.family,
                    tok::Family::Mono,
                    "{kind}: inline code must be monospace"
                );
            }

            let chip = commands
                .iter()
                .find_map(|cmd| match cmd {
                    rune::PaintCommand::Fill {
                        element_index: Some(idx),
                        role,
                        shape,
                        color,
                        text_bytes: Some(bytes),
                        ..
                    } if *idx == index
                        && *role == "span_background"
                        && *bytes == code
                        && close(*color, t.card) =>
                    {
                        Some(*shape)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{kind}: missing inline code background"));
            assert!(
                chip.radii
                    .iter()
                    .all(|r| (r - INLINE_CODE_RADIUS).abs() < 1e-3),
                "{kind}: chip radii {:?} should be {INLINE_CODE_RADIUS}",
                chip.radii
            );
            let bordered = commands.iter().any(|cmd| match cmd {
                rune::PaintCommand::Border {
                    element_index: Some(idx),
                    shape,
                    widths,
                    color,
                    ..
                } => {
                    *idx == index
                        && *shape == chip
                        && close(*color, t.card_border)
                        && widths.iter().all(|w| (w - BORDER_WIDTH).abs() < 1e-3)
                }
                _ => false,
            });
            assert!(bordered, "{kind}: missing inline code border");
        }
    }
}

#[test]
fn theme_follows_the_system_dark_setting() {
    let markdown = "body\n\n```\ncode\n```\n\n| a |\n| --- |\n| 1 |\n";
    let mut rt = Runtime::new(state_of(markdown), view, (600.0, 400.0), env());
    rt.frame(0.0);
    let light = theme(false);
    let dark = theme(true);
    let assert_theme = |elements: &[rune::ElementInfo], t: &tok::Theme| {
        let app = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("app"))
            .expect("app root");
        let body = elements
            .iter()
            .find(|e| e.text.as_deref() == Some("body"))
            .expect("body text");
        let code = elements
            .iter()
            .find(|e| e.role == "code")
            .expect("code box");
        let table = elements.iter().find(|e| e.role == "table").expect("table");
        assert_eq!(app.fill, t.bg, "window background");
        assert_eq!(body.text_color, Some(t.text), "body text color");
        assert_eq!(code.fill, t.card, "code box fill");
        assert_eq!(code.border_color, Some(t.card_border), "code box border");
        assert_eq!(table.fill, t.card, "table fill");
    };
    let elements = rt.elements();
    assert_theme(&elements, &light);
    rt.set_system_dark(true);
    settle(&mut rt);
    let elements = rt.elements();
    assert_theme(&elements, &dark);
    rt.set_system_dark(false);
    settle(&mut rt);
    let elements = rt.elements();
    assert_theme(&elements, &light);
}

#[test]
fn ui_text_uses_the_requested_font_stack_and_code_stays_monospace() {
    let expected = tok::Family::Named(
        "-apple-system, BlinkMacSystemFont, 'Segoe WPC', 'Segoe UI', system-ui, 'Ubuntu', 'Droid Sans', sans-serif",
    );
    assert_eq!(UI_FONT_FAMILY, expected);
    assert_eq!(body_font(1.0).family, expected);
    assert_eq!(table_head_font(1.0).family, expected);
    for level in 1..=6 {
        assert_eq!(
            font(Role::Heading(level), 1.0).family,
            expected,
            "heading {level}"
        );
    }
    assert_eq!(font(Role::Paragraph, 1.0).family, expected);
    assert_eq!(
        code_font(1.0).family,
        tok::Family::Mono,
        "code stays monospace"
    );
}

#[test]
fn dark_text_matches_the_washed_out_reference_color() {
    assert_eq!(dark_text(), rune::Color::srgb_u8(187, 190, 191));
    assert_eq!(theme(true).text, dark_text(), "dark theme text");
    assert_eq!(
        theme(false).text,
        tok::theme(false).text,
        "light theme text is unchanged"
    );
    let markdown = "# Title\n\nbody\n\n```\ncode\n```\n\n| a |\n| --- |\n| 1 |\n";
    let mut rt = Runtime::new(
        state_of(markdown),
        view,
        (600.0, 400.0),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    rt.frame(0.0);
    let elements = rt.elements();
    let text_color = |text: &str| {
        elements
            .iter()
            .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with(text)))
            .unwrap_or_else(|| panic!("missing text {text}"))
            .text_color
    };
    for text in ["Title", "body", "code", "a", "1"] {
        assert_eq!(text_color(text), Some(dark_text()), "dark text {text}");
    }
}

#[test]
fn ui_text_line_height_adds_extra_spacing_over_rune_default() {
    let ratio = |style: tok::TextStyle| style.line_height / style.size;
    for scale in [0.5, 1.0, 1.5, 3.0] {
        assert!((ratio(body_font(scale)) - 1.45).abs() < 1e-4, "body");
        assert!(
            (ratio(table_head_font(scale)) - 1.45).abs() < 1e-4,
            "table head"
        );
        assert!((ratio(code_font(scale)) - 1.45).abs() < 1e-4, "code");
        for level in 1..=6 {
            let style = font(Role::Heading(level), scale);
            assert!(
                (ratio(style) - 1.45).abs() < 1e-4,
                "heading {level}: {}",
                ratio(style)
            );
        }
        assert!(
            (ratio(font(Role::Paragraph, scale)) - 1.45).abs() < 1e-4,
            "paragraph"
        );
    }

    let markdown = "# Title\n\nbody\n\n```\ncode\n```\n\n| a |\n| --- |\n| 1 |\n";
    let mut rt = Runtime::new(state_of(markdown), view, (600.0, 400.0), env());
    rt.frame(0.0);
    let elements = rt.elements();
    let line_height_of = |text: &str| {
        elements
            .iter()
            .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with(text)))
            .unwrap_or_else(|| panic!("missing text {text}"))
            .text_style
            .as_ref()
            .unwrap_or_else(|| panic!("missing style for {text}"))
            .line_height
    };
    for (text, expected) in [
        ("Title", 28.0 * 1.45),
        ("body", 13.0 * 1.45),
        ("code", 13.0 * 1.45),
        ("a", 13.0 * 1.45),
        ("1", 13.0 * 1.45),
    ] {
        let actual = line_height_of(text);
        assert!(
            (actual - expected).abs() < 0.01,
            "{text}: line height {actual} should be {expected}"
        );
    }
}

#[cfg(not(feature = "math"))]
#[test]
fn a_formula_shows_its_source_without_the_engine() {
    let mut s = state_of("a $x$ b\n\n$$\n\\foo\n$$\n");
    s.formulas.start(std::sync::Arc::new(|| {}));
    let mut rt = Runtime::new(s, view, (480.0, 320.0), env());
    settle(&mut rt);
    assert!(has_text(&rt, "a $x$ b") && has_text(&rt, "$$\n\\foo\n$$"));
    assert!(!rt.state.formulas.take_arrived());
}
