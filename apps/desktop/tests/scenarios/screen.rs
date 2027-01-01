//! What is seen on the screen, from the tree of elements that Rune writes, and what of it should not be there.

mod tests;

use rune::rune_json::Value;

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

/// How many points two texts may share. The boxes of letters are a little larger than what is drawn.
const TOUCH: f64 = 1.0;

/// How the key of a dialog over the window ends.
const DIALOG: &str = "-scrim";

/// How the key of a panel over the page begins.
const PANEL: &str = "page-float-";

/// How a warning ends of an element that is wider than the one around it, or beside it.
const PAST_PARENT: &str = " past its parent";

/// A place on the screen: `[x, y, width, height]`.
type Area = [f64; 4];

/// A text or an icon on the screen.
pub struct Seen<'a> {
    path: &'a str,
    /// Empty for an icon.
    text: &'a str,
    /// Where it is drawn, without what is clipped. Rune does not tell it of each part of a text.
    ink: Option<Area>,
    /// Whether the end of the text is left out.
    is_cut: bool,
}

/// The texts and icons that a person can see: in the window, not clipped, and neither transparent nor of size 0. Panics
/// if there is no text or if one has no color, since then the tree has other names than this test knows.
pub fn seen(tree: &Value) -> Vec<Seen<'_>> {
    let [width, height] = numbers(&tree["viewport"]);
    let window = [0.0, 0.0, width, height];
    let elements = elements(tree);
    let is_clip = |element: &&Value| element["clips"] == true;
    let clips: Vec<_> = elements.iter().filter(is_clip).collect();
    let all = elements.iter().filter_map(|element| {
        let text = text_of(element);
        let is_icon = element["role"] == "icon";
        if text.is_empty() && !is_icon || !is_drawn(element) {
            return None;
        }
        let path = path_of(element);
        let unclipped = |area: Area| {
            let is_around = |clip: &str| clip == path || is_in(path, clip);
            let around = clips.iter().filter(|clip| is_around(path_of(clip)));
            let around = around.map(|clip| numbers(&clip["rect"]));
            around.fold(shared(area, window), shared)
        };
        let rect = unclipped(numbers(&element["rect"]));
        let ink = if is_icon {
            Some(rect)
        } else {
            let ink = element.get("inkBounds");
            ink.map(|ink| unclipped(whole(numbers(ink), element)))
        };
        is_some(ink.unwrap_or(rect)).then_some(Seen {
            path,
            text,
            ink,
            is_cut: element["textCut"] == true,
        })
    });
    let all: Vec<_> = all.collect();
    assert!(
        all.iter().any(|seen| !seen.text.is_empty()),
        "no text is seen"
    );
    all
}

impl Seen<'_> {
    /// What it is and where, for a message.
    fn name(&self) -> String {
        match self.text {
            "" => format!("an icon at {}", self.path),
            text => format!("{text:?} at {}", self.path),
        }
    }

    /// The dialog or the panel that it is in. `None` for the window with the page.
    fn layer(&self) -> Option<&str> {
        let is_layer = |key: &&str| key.ends_with(DIALOG) || key.starts_with(PANEL);
        self.path.split('/').find(is_layer)
    }

    /// Whether one is a part of the other.
    fn is_one_with(&self, other: &Self) -> bool {
        is_in(self.path, other.path) || is_in(other.path, self.path)
    }
}

/// The texts and icons that are drawn over each other. A layer may cover what is below it. Panics if no text has ink.
pub fn overlaps(tree: &Value) -> Vec<String> {
    let all = seen(tree);
    let has_ink = |seen: &Seen| !seen.text.is_empty() && seen.ink.is_some();
    assert!(all.iter().any(has_ink), "no text has ink");
    let mut found = Vec::new();
    for (i, one) in all.iter().enumerate() {
        for other in &all[i + 1..] {
            let (Some(ink), Some(over)) = (one.ink, other.ink) else {
                continue;
            };
            let area = shared(ink, over);
            let is_over = area[2] > TOUCH && area[3] > TOUCH;
            if is_over && one.layer() == other.layer() && !one.is_one_with(other) {
                found.push(format!(
                    "{} and {} share {area:.1?}",
                    one.name(),
                    other.name()
                ));
            }
        }
    }
    found
}

/// The texts whose end is left out, and what Rune tells of what goes past its box. Panics if the tree does not say.
pub fn cut(tree: &Value) -> Vec<String> {
    let seen = seen(tree);
    let warnings = tree["warnings"].as_array().expect("no warnings");
    let is_unseen = |element: &&Value| {
        let path = path_of(element);
        !text_of(element).is_empty() && seen.iter().all(|seen| seen.path != path)
    };
    let unseen: Vec<_> = elements(tree)
        .iter()
        .filter(is_unseen)
        .map(path_of)
        .collect();
    // The path is a word of the message.
    let is_of_unseen = |warning: &&str| warning.split(' ').any(|word| unseen.contains(&word));
    let warnings = warnings
        .iter()
        .map(|warning| warning.as_str().expect("a text"));
    let warnings = warnings.filter(|warning| !is_of_unseen(warning) && !fits_scaled(warning, tree));
    let texts = seen.iter().filter(|seen| seen.is_cut).map(Seen::name);
    texts.chain(warnings.map(str::to_owned)).collect()
}

/// Whether a warning tells of an element that goes past its parent only before it is scaled. Rune measures it then, and a
/// drawing that is shrunk to fit has its full size there. It also tells of nothing in that element, so all of that has to
/// fit too.
fn fits_scaled(warning: &str, tree: &Value) -> bool {
    let path = warning
        .strip_suffix(PAST_PARENT)
        .and_then(|warning| warning.split(' ').nth(1));
    let Some((path, parent)) = path.and_then(|path| Some((path, path.rsplit_once('/')?.0))) else {
        return false;
    };
    let find = |path: &str| elements(tree).iter().find(|other| path_of(other) == path);
    let (Some(element), Some(parent)) = (find(path), find(parent)) else {
        return false;
    };
    let [left, _, width, _] = numbers(&parent["rect"]);
    let fits = |element: &Value| {
        let [x, _, own, _] = numbers(&element["rect"]);
        x >= left - TOUCH && x + own <= left + width + TOUCH
    };
    let mut all = elements(tree)
        .iter()
        .filter(|other| path_of(other) == path || is_in(path_of(other), path));
    number(&element["scale"]) != 1.0 && all.all(fits)
}

/// The texts of the page that are Markdown, Mermaid or TeX, and those of `allow` that are none. Only for Edit mode: Read
/// mode has the source of its formulas in the tree. Panics if no text of the page is seen.
pub fn code(tree: &Value, allow: &[String]) -> Vec<String> {
    let is_block = |element: &&Value| element["role"] == "code";
    let blocks = elements(tree).iter().filter(is_block).map(path_of);
    let blocks: Vec<_> = blocks.collect();
    let is_on_page = |seen: &Seen| seen.path.split('/').any(|key| key == PAGE);
    let mut texts = seen(tree);
    texts.retain(|seen| !seen.text.is_empty() && is_on_page(seen));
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
    let found = found.map(Seen::name);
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

/// The text of an element. Empty if it has none.
fn text_of(element: &Value) -> &str {
    let text = element.get("text").and_then(Value::as_str);
    text.unwrap_or_default()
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

/// Whether a text or an icon has a color, a size and opacity. An icon has no style of text.
fn is_drawn(element: &Value) -> bool {
    let color = element["color"].as_str();
    let color = color.unwrap_or_else(|| panic!("no color: {element}"));
    let style = element.get("textStyle");
    // It is `#rrggbbaa`.
    !color.ends_with("00")
        && style.is_none_or(|style| number(&style["size"]) > 0.0)
        && number(&element["opacity"]) > 0.0
        && number(&element["layerOpacity"]) > 0.0
}

/// The ink of a text with what goes past the bottom of its box. Rune ends the ink there, and does not warn of it.
fn whole([x, y, width, height]: Area, element: &Value) -> Area {
    let [_, all] = numbers(&element["textSize"]);
    [x, y, width, height.max(all)]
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
