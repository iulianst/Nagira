//! What is seen on the screen, from the tree of elements that Rune writes, and what of it should not be there.

use rune::rune_json::{Value, json};

/// The key of the page with the panel over it.
const PAGE: &str = "doc-area";

/// Code blocks with these tags are drawn, so they show no code.
const DRAWN: [&str; 2] = ["mermaid", "math"];

/// What only Markdown, Mermaid and TeX have in a text.
const SIGNS: [&str; 12] = [
    "*", "_", "`", "~", "$", "\\", "^", "{", "}", "|", "](", "![",
];

/// What only Markdown has at the start of a line.
const STARTS: [&str; 4] = ["#", ">", "- ", "+ "];

/// A place on the screen: `[x, y, width, height]`.
type Area = [f64; 4];

/// A text on the screen.
pub struct Seen<'a> {
    path: &'a str,
    text: &'a str,
}

/// The texts that a person can see: in the window, not clipped, and neither transparent nor of size 0. Panics if there
/// are none or if one has no color, since then the tree has other names than this test knows.
pub fn seen(tree: &Value) -> Vec<Seen<'_>> {
    let [width, height] = numbers(&tree["viewport"]);
    let window = [0.0, 0.0, width, height];
    let elements = elements(tree);
    let is_clip = |element: &&Value| element["clips"] == true;
    let clips: Vec<_> = elements.iter().filter(is_clip).collect();
    let texts = elements.iter().filter_map(|element| {
        let text = element.get("text").and_then(Value::as_str)?;
        let path = path_of(element);
        if text.is_empty() || !is_drawn(element) {
            return None;
        }
        let ink = element.get("inkBounds").unwrap_or(&element["rect"]);
        let around = clips.iter().filter(|clip| is_in(path, path_of(clip)));
        let around = around.map(|clip| numbers(&clip["rect"]));
        let area = around.fold(shared(numbers(ink), window), shared);
        is_some(area).then_some(Seen { path, text })
    });
    let texts: Vec<_> = texts.collect();
    assert!(!texts.is_empty(), "no text is seen");
    texts
}

/// The texts of the page that are Markdown, Mermaid or TeX, and those of `allow` that are none. Only for Edit mode: Read
/// mode has the source of its formulas in the tree. Panics if no text of the page is seen.
pub fn code(tree: &Value, allow: &[String]) -> Vec<String> {
    let is_block = |element: &&Value| element["role"] == "code";
    let blocks = elements(tree).iter().filter(is_block).map(path_of);
    let blocks: Vec<_> = blocks.collect();
    let mut texts = seen(tree);
    texts.retain(|seen| seen.path.split('/').any(|key| key == PAGE));
    assert!(!texts.is_empty(), "no text of the page is seen");
    let is_code = |seen: &Seen| {
        if let Some(block) = blocks.iter().find(|block| is_in(seen.path, block)) {
            is_drawn_tag(seen, block) || (!is_field(seen.path) && has_signs(seen.text))
        } else {
            has_signs(seen.text)
        }
    };
    texts.retain(is_code);
    let is_unused = |text: &&String| texts.iter().all(|seen| seen.text != **text);
    let unused = allow.iter().filter(is_unused);
    let unused = unused.map(|text| format!("allowed, but not there: {text:?}"));
    let is_allowed = |seen: &&Seen| allow.iter().any(|text| text == seen.text);
    let found = texts.iter().filter(|seen| !is_allowed(seen));
    let found = found.map(|seen| format!("{:?} at {}", seen.text, seen.path));
    found.chain(unused).collect()
}

/// Whether a text in the code block at `block` is a tag of [`DRAWN`]. The code is right in the block, and the tag is in the
/// line at its top. While the caret is in the tag, that is a field with all that is behind the fence.
fn is_drawn_tag(seen: &Seen, block: &str) -> bool {
    let is_in_line = seen.path[block.len()..].matches('/').count() > 1;
    let name = seen.text.split_whitespace().next().unwrap_or_default();
    is_in_line && DRAWN.iter().any(|tag| tag.eq_ignore_ascii_case(name))
}

/// Whether a text is in a field of the page. The source of a drawn formula is in a code block too, but in none.
fn is_field(path: &str) -> bool {
    let key = path.rsplit('/').next().unwrap_or_default();
    key.starts_with("field-") || key.starts_with("code-")
}

fn has_signs(text: &str) -> bool {
    let begins = |line: &str| {
        STARTS
            .iter()
            .any(|start| line.trim_start().starts_with(start))
    };
    SIGNS.iter().any(|sign| text.contains(sign)) || text.lines().any(begins)
}

fn elements(tree: &Value) -> &[Value] {
    tree["elements"].as_array().expect("elements")
}

fn path_of(element: &Value) -> &str {
    element["path"].as_str().expect("a path")
}

fn numbers<const N: usize>(value: &Value) -> [f64; N] {
    let numbers = value.as_array().filter(|numbers| numbers.len() == N);
    let numbers = numbers.unwrap_or_else(|| panic!("not {N} numbers: {value}"));
    std::array::from_fn(|i| number(&numbers[i]))
}

fn number(value: &Value) -> f64 {
    value.as_f64().expect("a number")
}

/// Whether the text of an element has a color, a size and opacity.
fn is_drawn(element: &Value) -> bool {
    let color = element["color"].as_str();
    let color = color.unwrap_or_else(|| panic!("a text without a color: {element}"));
    // It is `#rrggbbaa`.
    !color.ends_with("00")
        && number(&element["textStyle"]["size"]) > 0.0
        && number(&element["opacity"]) > 0.0
        && number(&element["layerOpacity"]) > 0.0
}

/// Whether the element at `path` is in the one at `outer`, or a part of its text.
fn is_in(path: &str, outer: &str) -> bool {
    let rest = path.strip_prefix(outer);
    rest.is_some_and(|rest| rest.starts_with(['/', '#']))
}

/// What two areas share. Its width or height is not above 0 if that is nothing.
fn shared(one: Area, other: Area) -> Area {
    let [x, y] = [one[0].max(other[0]), one[1].max(other[1])];
    let right = (one[0] + one[2]).min(other[0] + other[2]);
    let bottom = (one[1] + one[3]).min(other[1] + other[3]);
    [x, y, right - x, bottom - y]
}

fn is_some(area: Area) -> bool {
    area[2] > 0.0 && area[3] > 0.0
}

/// Where a small tree has its page.
const IN_PAGE: &str = "app/body/doc-area/doc/page";

/// A text as a tree of the app has it, with the fields that are read.
fn text_at(path: &str, text: &str) -> Value {
    json!({
        "path": path,
        "role": "text",
        "rect": [268.0, 76.0, 598.0, 18.85],
        "inkBounds": [268.0, 76.0, 60.2, 18.85],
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
    json!({ "viewport": [900.0, 700.0], "elements": elements.into() })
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
    assert!(panic_of(|| code(&colorless, &[])).starts_with("a text without a color"));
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
