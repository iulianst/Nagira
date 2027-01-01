//! The checks on small trees, cut from those of the app.

use rune::rune_json::{Value, json};

use super::{Area, Seen, code, cut, elements, number, overlaps, seen};
use crate::run::run;

/// Where a small tree has its page.
const IN_PAGE: &str = "app/body/doc-area/doc/page";

/// Where the ink of a text of [`text_at`] is.
const AREA: Area = [268.0, 76.0, 60.2, 18.85];

/// A text as a tree of the app has it, with the fields that are read.
fn text_at(path: &str, text: &str) -> Value {
    json!({
        "path": path,
        "role": "text",
        "rect": [268.0, 76.0, 598.0, 18.85],
        "inkBounds": AREA.to_vec(),
        "textSize": [60.2, 18.85],
        "opacity": 1.0,
        "layerOpacity": 1.0,
        "color": "#bbbebfff",
        "textStyle": { "size": 13.0 },
        "text": text,
    })
}

fn on_page(text: &str) -> Value {
    text_at(&format!("{IN_PAGE}/field-1"), text)
}

fn tree_of(elements: impl Into<Vec<Value>>) -> Value {
    json!({ "viewport": [900.0, 700.0], "elements": elements.into(), "warnings": [] })
}

/// The one element with another field.
fn with(mut element: Value, field: &str, value: impl Into<Value>) -> Value {
    element[field] = value.into();
    element
}

/// The message of the panic of `run`.
fn panic_of<T>(run: impl FnOnce() -> T) -> String {
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    let fault = panicked.err().expect("a panic");
    let text = fault.downcast_ref::<String>().cloned();
    text.unwrap_or_else(|| (*fault.downcast_ref::<&str>().expect("a text")).to_owned())
}

#[test]
fn stars_and_dollars_are_code() {
    let is_code = |text: &str| !code(&tree_of([on_page(text)]), &[]).is_empty();
    for text in [
        "a **b**", "_a_", "`a`", "~a~", "$x$", "a\\b", "x^2", "a{", "b}", "a | b", "a](b", "![a",
        "# A", "a\n> b", "- a", "+ a", "a\n  - b",
    ] {
        assert!(is_code(text), "{text:?}");
    }
    for text in [
        "a # b",
        "a > b",
        "a - b",
        "a+b",
        "-5",
        "[a]",
        "(b)",
        "\u{1a}",
        "[image: a]",
    ] {
        assert!(!is_code(text), "{text:?}");
    }
    // The toolbar and the list of files are not the page.
    let file = text_at("app/body/panel/file-0", "a_b.md");
    assert_eq!(code(&tree_of([file, on_page("a")]), &[]), [""; 0]);
}

#[test]
fn the_unseen_text_of_a_formula_is_no_code() {
    let formula = || on_page("\\frac{x}{2}");
    let others = |element: Value| tree_of([on_page("\u{1a}"), element]);
    assert_eq!(code(&others(formula()), &[]).len(), 1);
    let unseen = [
        with(formula(), "color", "#00000000"),
        with(formula(), "textStyle", json!({ "size": 0.0 })),
        with(formula(), "opacity", 0.0),
        with(formula(), "layerOpacity", 0.0),
    ];
    for element in unseen {
        assert_eq!(code(&others(element), &[]), [""; 0]);
    }
}

/// A code block with its tag.
fn block(tag: &str, text: &str) -> Value {
    let path = format!("{IN_PAGE}/#0");
    tree_of([
        json!({ "path": path.clone(), "role": "code" }),
        text_at(&format!("{path}/field-1"), text),
        text_at(&format!("{path}/#1/tag-1/#0"), tag),
    ])
}

#[test]
fn code_in_a_code_block_is_left_out() {
    assert_eq!(code(&block("rust", "let a = b*c;"), &[]), [""; 0]);
    // Only the tag counts.
    assert_eq!(code(&block("text", "mermaid"), &[]), [""; 0]);
}

#[test]
fn the_source_of_a_drawn_block_is_code() {
    let path = format!("{IN_PAGE}/field-1/#0");
    for key in ["#0", "formula-over/tex-4"] {
        let source = text_at(&format!("{path}/{key}"), "\\frac{x}{2}");
        let tree = |source: Value| {
            let block = json!({ "path": path.clone(), "role": "code" });
            tree_of([on_page("a"), block, source])
        };
        let unseen = with(source.clone(), "color", "#00000000");
        assert_eq!(code(&tree(unseen), &[]), [""; 0], "{key}");
        assert_eq!(code(&tree(source), &[]).len(), 1, "{key}");
    }
}

#[test]
fn a_diagram_as_code_is_code() {
    for tag in ["mermaid", "Mermaid", "math"] {
        let found = code(&block(tag, "graph TD"), &[]);
        assert_eq!(found.len(), 1, "{tag}: {found:?}");
        assert!(found[0].contains(tag));
    }
    // With the caret in the tag, that is the field, and the code has another key.
    let path = format!("{IN_PAGE}/#0");
    let open = tree_of([
        json!({ "path": path.clone(), "role": "code" }),
        text_at(&format!("{path}/code-1"), "graph TD"),
        text_at(&format!("{path}/#1/#0/field-1"), "mermaid theme=x"),
    ]);
    let found = code(&open, &[]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("mermaid"));
}

#[test]
fn a_tree_without_text_fails() {
    let none = tree_of([with(on_page("a"), "color", "#00000000")]);
    assert_eq!(panic_of(|| code(&none, &[])), "no text is seen");
    let toolbar = tree_of([text_at("app/toolbar/#0", "Edit")]);
    assert_eq!(
        panic_of(|| code(&toolbar, &[])),
        "no text of the page is seen"
    );
    let colorless = tree_of([on_page("a"), with(on_page("b"), "color", Value::Null)]);
    assert!(panic_of(|| code(&colorless, &[])).starts_with("no color"));
    let mut inkless = on_page("a");
    inkless
        .as_object_mut()
        .expect("fields")
        .retain(|(name, _)| name != "inkBounds");
    let inkless = tree_of([inkless, icon_at("app/toolbar/#0", AREA)]);
    assert_eq!(panic_of(|| overlaps(&inkless)), "no text has ink");
    let silent = with(tree_of([on_page("a")]), "warnings", Value::Null);
    assert_eq!(panic_of(|| cut(&silent)), "no warnings");
}

#[test]
fn an_allowed_text_that_is_not_there_fails() {
    let tree = tree_of([on_page("It costs $5"), on_page("no code")]);
    let allowed = |texts: &[&str]| {
        let texts: Vec<_> = texts.iter().map(|text| (*text).to_owned()).collect();
        code(&tree, &texts)
    };
    assert_eq!(allowed(&["It costs $5"]), [""; 0]);
    // Only the whole text counts.
    assert_eq!(allowed(&["$5"]).len(), 2);
    let unused = ["allowed, but not there: \"no code\""];
    assert_eq!(allowed(&["It costs $5", "no code"]), unused);
}

/// A text with other ink.
fn text_in(path: &str, ink: Area) -> Value {
    let text = with(text_at(path, "text"), "inkBounds", ink.to_vec());
    with(text, "textSize", ink[2..].to_vec())
}

fn icon_at(path: &str, rect: Area) -> Value {
    json!({
        "path": path,
        "role": "icon",
        "rect": rect.to_vec(),
        "opacity": 1.0,
        "layerOpacity": 1.0,
        "color": "#bbbebfff",
    })
}

#[test]
fn two_texts_on_one_place_overlap() {
    let [x, y, width, height] = AREA;
    let one = || text_in(&format!("{IN_PAGE}/field-1"), AREA);
    let path = format!("{IN_PAGE}/field-2");
    let count = |other: Value| overlaps(&tree_of([one(), other])).len();
    for (right, down, expected) in [
        (0.0, 0.0, 1),
        (width - 2.0, height - 2.0, 1),
        // They touch, or share a point.
        (width, 0.0, 0),
        (width - 1.0, 0.0, 0),
        (0.0, height - 1.0, 0),
    ] {
        let area = [x + right, y + down, width, height];
        assert_eq!(count(text_in(&path, area)), expected, "{area:?}");
        assert_eq!(count(icon_at(&path, area)), expected, "{area:?}");
    }
    let found = overlaps(&tree_of([one(), text_in(&path, AREA)]));
    for part in ["field-1", "field-2", "[268.0, 76.0, 60.2"] {
        assert!(found[0].contains(part), "{found:?}");
    }
}

#[test]
fn text_that_goes_past_its_box_overlaps() {
    let [x, y, width, height] = AREA;
    let below = text_in(
        &format!("{IN_PAGE}/field-2"),
        [x, y + height, width, height],
    );
    // Its second line is below the box, where Rune ends the ink.
    let long = with(on_page("a\nb"), "textSize", vec![width, 2.0 * height]);
    let count = |text: Value| overlaps(&tree_of([text, below.clone()])).len();
    assert_eq!(count(long.clone()), 1);
    // A field that scrolls shows nothing out of its box.
    let scrolled = with(long, "rect", AREA.to_vec());
    assert_eq!(count(with(scrolled, "clips", true)), 0);
}

#[test]
fn a_link_is_a_part_of_its_text() {
    let path = format!("{IN_PAGE}/field-1");
    for part in ["#link-0", "/#0"] {
        let link = text_in(&format!("{path}{part}"), AREA);
        assert_eq!(overlaps(&tree_of([text_in(&path, AREA), link])), [""; 0]);
    }
    // The path only begins in the same way.
    let other = text_in(&format!("{path}0"), AREA);
    assert_eq!(overlaps(&tree_of([text_in(&path, AREA), other])).len(), 1);
}

#[test]
fn a_dialog_covers_the_page() {
    let page = || text_in(&format!("{IN_PAGE}/field-1"), AREA);
    for layer in [
        "app/form-scrim/form",
        "app/body/doc-area/page-float-2/page-float",
    ] {
        let over = |key: &str| text_in(&format!("{layer}/{key}"), AREA);
        assert_eq!(overlaps(&tree_of([page(), over("#0")])), [""; 0], "{layer}");
        // Within the layer it counts.
        let both = tree_of([page(), over("#0"), over("#1")]);
        assert_eq!(overlaps(&both).len(), 1, "{layer}");
    }
}

#[test]
fn text_out_of_the_scrolled_part_is_not_seen() {
    let list = json!({ "path": "app/list", "clips": true, "rect": [0.0, 60.0, 200.0, 100.0] });
    let tree = |top: f64| {
        let text = |key: &str| text_in(&format!("{key}/#0"), [10.0, top, 50.0, 15.0]);
        tree_of([on_page("a"), list.clone(), text("app/list"), text("app/#1")])
    };
    // In the list, half in it, below it, and below the window.
    for (top, count, shared) in [(100.0, 3, 1), (150.0, 3, 1), (160.0, 2, 0), (700.0, 1, 0)] {
        let tree = tree(top);
        assert_eq!(seen(&tree).len(), count, "{top}");
        assert_eq!(overlaps(&tree).len(), shared, "{top}");
    }
    // What is clipped of the ink counts no more.
    let below = text_in("app/#1", [10.0, 160.0, 50.0, 15.0]);
    let above = text_in("app/list/#0", [10.0, 150.0, 50.0, 15.0]);
    let clipped = tree_of([list, above, below]);
    assert_eq!(overlaps(&clipped), [""; 0]);
}

#[test]
fn cut_text_is_found() {
    let short = || with(on_page("Unsaved changes"), "textCut", true);
    assert_eq!(cut(&tree_of([on_page("a")])), [""; 0]);
    let found = cut(&tree_of([short()]));
    assert_eq!(found, [format!("\"Unsaved changes\" at {IN_PAGE}/field-1")]);
    let unseen = with(short(), "color", "#00000000");
    assert_eq!(
        cut(&tree_of([with(on_page("a"), "path", "app/#0"), unseen])),
        [""; 0]
    );
}

#[test]
fn a_warning_of_unseen_text_is_left_out() {
    let path = format!("{IN_PAGE}/tex-3");
    let warning = |path: &str| format!("overflow: {path} 44.5pt unbreakable word past its box");
    let tree = |text: Value| {
        // One of another text, whose path only begins in the same way.
        let warnings = vec![
            Value::from(warning(&path)),
            warning(&format!("{path}0")).into(),
        ];
        with(tree_of([on_page("a"), text]), "warnings", warnings)
    };
    let text = || text_at(&path, "\\frac{x}{2}");
    let other = warning(&format!("{path}0"));
    assert_eq!(cut(&tree(text())), [warning(&path), other.clone()]);
    assert_eq!(cut(&tree(with(text(), "color", "#00000000"))), [other]);
}

/// The drawing of a diagram that is shrunk to fit, as in the app. Rune measures it before that.
#[test]
fn a_shrunk_drawing_that_fits_is_not_cut() {
    let path = format!("{IN_PAGE}/drawn/#0");
    let warning = |path: &str| format!("overflow: {path} 120.0pt past its parent");
    let element = |path: &str, left: f64, width: f64, scale: f64| {
        let rect = [left, 76.0, width, 40.0];
        json!({ "path": path, "role": "group", "rect": rect.to_vec(), "scale": scale })
    };
    let parent = || element(&format!("{IN_PAGE}/drawn"), 268.0, 598.0, 1.0);
    let found = |elements: &[Value]| {
        let tree = tree_of([&[on_page("a")], elements].concat());
        cut(&with(tree, "warnings", vec![Value::from(warning(&path))]))
    };
    let drawing = |left: f64, width: f64| element(&path, left, width, 0.8);
    let label = |left: f64, width: f64| element(&format!("{path}/#1"), left, width, 0.8);
    assert_eq!(
        found(&[parent(), drawing(268.0, 598.0), label(700.0, 166.0)]),
        [""; 0]
    );
    let cut_off = [
        // It is not shrunk enough, or is too far to the left or right.
        vec![parent(), drawing(268.0, 610.0)],
        vec![parent(), drawing(260.0, 598.0)],
        vec![parent(), drawing(276.0, 598.0)],
        // Something in it goes past it. Rune does not tell of that one by itself.
        vec![parent(), drawing(268.0, 598.0), label(700.0, 180.0)],
        vec![parent(), drawing(268.0, 598.0), label(250.0, 100.0)],
        // It is not scaled, so Rune is right.
        vec![parent(), element(&path, 268.0, 598.0, 1.0)],
        // Nobody knows how wide the parent is.
        vec![drawing(268.0, 598.0)],
    ];
    for elements in cut_off {
        assert_eq!(found(&elements), [warning(&path)], "{elements:?}");
    }
}

/// The chart is so much wider than the page that it is shrunk with the fonts of every system, and not so wide that it
/// scrolls. The caret is above it, as the frame of a block that has it goes past the block on purpose.
#[test]
fn the_app_shrinks_a_wide_chart_to_fit() {
    let chart = "Above it.\n\n```mermaid\nflowchart LR\n  \
                 a[Piece one] --> b[Piece two] --> c[Piece three]\n  \
                 c --> d[Piece four] --> e[Piece five] --> f[Piece six]\n```\n";
    let to_read = json!({ "type": "tap", "key": "mode-read" });
    let to_edit = json!({ "type": "tap", "key": "mode-edit" });
    for step in [to_read, to_edit] {
        let tree = run(chart.as_bytes(), &[step]).tree;
        let is_shrunk = |element: &Value| number(&element["scale"]) < 1.0;
        assert!(elements(&tree).iter().any(is_shrunk), "it is not shrunk");
        assert_eq!(cut(&tree), [""; 0]);
    }
}

/// Small trees have these names from here, so only the app shows that Rune still uses them. Else a check would find
/// nothing without a word.
#[test]
fn the_app_tells_of_icons_and_cut_text() {
    // The word is too long for the page, and the address for the box that shows it.
    let link = format!(
        "[{}](https://example.com/{})\n",
        "a".repeat(200),
        "b".repeat(200)
    );
    let onto_link = json!({ "type": "move", "x": 300.0, "y": 86.0 });
    let tree = run(link.as_bytes(), &[onto_link]).tree;
    let is_icon = |seen: &Seen| seen.text.is_empty() && seen.ink.is_some();
    assert!(seen(&tree).iter().any(is_icon), "no icon is seen");
    let found = cut(&tree);
    for part in ["link-box-rest", "overflow: "] {
        let has_part = found.iter().any(|text| text.contains(part));
        assert!(has_part, "no {part:?} in {found:?}");
    }
    // A block that cannot be drawn, so it shows its code and its tag.
    let to_edit = json!({ "type": "tap", "key": "mode-edit" });
    let tree = run(b"```math\n\\frac{\n```\n", &[to_edit]).tree;
    let found = code(&tree, &[]);
    let has_tag = found.iter().any(|text| text.starts_with("\"math\" at "));
    assert!(has_tag, "no tag in {found:?}");
}
