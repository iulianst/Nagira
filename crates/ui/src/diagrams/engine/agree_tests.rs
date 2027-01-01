//! The reader of flowcharts finds the boxes, the arrows and the texts that the engine draws.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use nagira_markdown::flowchart::{Action, Chart, ChartPart, Line, Unread, change, read};
use nagira_markdown::{Block, parse};
use proptest::prelude::*;
use proptest::sample::Index;
use proptest::test_runner::TestRunner;
use rune::El;
use rune_mermaid::{Hover, prepare_drawing, try_prepare_drawing, try_render_svg_bare};

use super::super::places::drawn_end;
use super::{LIMITS, Look, MAX_ITEMS, backslash, draw, style};

#[path = "../../../../markdown/tests/common/charts.rs"]
mod charts;
#[path = "../../../../markdown/tests/common/steps.rs"]
mod steps;
#[path = "../../../../markdown/tests/common/texts.rs"]
mod texts;

use charts::{changed_charts, charts};
use steps::steps;
use texts::text;

/// What a chart shows. The texts have single spaces, since the engine breaks long lines.
#[derive(Debug, Default, Eq, PartialEq)]
struct Shown {
    /// The name and the text of each box.
    boxes: Vec<(String, String)>,
    /// The boxes at both ends of each arrow, and its text. Sorted by the boxes, since the engine draws those in a
    /// subgraph with its own direction first.
    arrows: Vec<(String, String, String)>,
}

impl Shown {
    fn sort_arrows(&mut self) {
        // Arrows between the same boxes stay in their order.
        self.arrows
            .sort_by(|(from, to, _), (other_from, other_to, _)| {
                (from, to).cmp(&(other_from, other_to))
            });
    }
}

const LOOK: Look = Look {
    dark: false,
    narrow: false,
};

/// What the engine draws for `code`. `None` if that is nothing.
fn drawn(code: &str) -> Option<Shown> {
    let code = code.replace("\r\n", "\n").replace('\r', "\n");
    let given = backslash::hide(&code).unwrap_or(code);
    let style = style(LOOK).max_items(MAX_ITEMS);
    let model = prepare_drawing(&given, &style, Hover::Off, style.text)?;
    let mut texts: HashMap<String, String> = HashMap::new();
    for (key, text) in model.labels() {
        // The first label of a part has `.t0` behind its key, and so on.
        let part = key.rsplit_once(".t").map_or(key, |(part, _)| part);
        let own = texts.entry(part.to_owned()).or_default();
        own.push(' ');
        own.push_str(&backslash::show(text));
    }
    let mut keys = Vec::new();
    add_keys(&model.draw(|_| Vec::new()).el, &mut keys);
    let mut shown = Shown::default();
    let mut seen = HashSet::new();
    // A part can be drawn in several pieces.
    for key in keys.into_iter().filter(|key| seen.insert(key.clone())) {
        let text = spaced(&texts.remove(&key).unwrap_or_default());
        if let Some(name) = key.strip_prefix("n:") {
            shown.boxes.push((name.to_owned(), text));
        } else if let Some((from, to)) = ends(&key) {
            shown.arrows.push((from, to, text));
        }
    }
    let left = texts.iter().filter_map(|(key, text)| {
        let (from, to) = ends(key)?;
        Some((from, to, spaced(text)))
    });
    shown.arrows.extend(left);
    shown.sort_arrows();
    Some(shown)
}

/// The boxes at the ends of the arrow with this key.
fn ends(key: &str) -> Option<(String, String)> {
    let (from, to) = key.strip_prefix("e:")?.split_once('>')?;
    // The second arrow with the same ends has `~1` behind them.
    let to = to.split('~').next().unwrap_or_default();
    Some((from.to_owned(), to.to_owned()))
}

/// The keys of the parts in `el`, in the order in which they are drawn.
fn add_keys(el: &El, keys: &mut Vec<String>) {
    if let Some(key) = el.key.as_deref().filter(|key| !is_label(key)) {
        keys.push(key.to_owned());
    }
    for child in &el.children {
        add_keys(child, keys);
    }
}

/// Whether `key` is of a label, as `n:A.t0`. No name in the charts here ends like this.
fn is_label(key: &str) -> bool {
    let number = key.rsplit_once(".t").map(|(_, number)| number);
    number.is_some_and(|number| number.parse::<u32>().is_ok())
}

/// What the reader finds, as the engine draws it.
fn found(chart: &Chart) -> Shown {
    let boxes = chart.boxes().iter();
    let boxes = boxes.map(|own| (own.name.clone(), spaced(&own.text)));
    let mut shown = Shown {
        boxes: boxes.collect(),
        ..Shown::default()
    };
    for arrow in chart.arrows() {
        let text = spaced(arrow.text.as_deref().unwrap_or_default());
        let [from, to] = [(arrow.from, false), (arrow.to, true)].map(|(end, is_first)| {
            let own = drawn_end(chart, end, is_first).expect("a box for each end");
            own.name.clone()
        });
        // Of an unseen arrow only the text is drawn, and not that of one from a box to itself.
        if arrow.kind.line != Line::Unseen || !text.is_empty() && from != to {
            shown.arrows.push((from, to, text));
        }
    }
    shown.sort_arrows();
    shown
}

/// `text` with one space for all blanks and line breaks in a row, and none at its ends. It has no backticks: what is
/// between two of them is drawn as code, without them.
fn spaced(text: &str) -> String {
    let text = text.replace('`', "");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Compares what both make of `code`. `Ok(false)` if there is nothing to compare: the chart is not edited or not drawn.
fn compare(code: &str) -> Result<bool, String> {
    let chart = match read(code, &LIMITS) {
        Ok(chart) => chart,
        Err(Unread::Open(_)) => return Ok(false),
        Err(why) => {
            return match drawn(code) {
                None => Ok(false),
                Some(drawn) => Err(format!(
                    "{why:?} for the reader, and the engine has {drawn:?}"
                )),
            };
        }
    };
    let mut found = found(&chart);
    let Some(mut drawn) = drawn(code) else {
        let is_empty = found.boxes.is_empty();
        return if is_empty {
            Ok(false)
        } else {
            Err(format!("only the reader has {found:?}"))
        };
    };
    // The start, the stop and the like are too small for their text.
    for (number, (found, drawn)) in (0..).zip(found.boxes.iter_mut().zip(&mut drawn.boxes)) {
        if !chart.takes_text(ChartPart::Box(number)) && drawn.1.is_empty() {
            found.1.clear();
        }
    }
    if found != drawn {
        return Err(format!(
            "the reader has {found:?}, and the engine {drawn:?}"
        ));
    }
    // The app draws some of them not at all, such as those with too many lines.
    if draw(code, LOOK).is_ok_and(|picture| picture.places.is_none()) {
        return Err("the parts have no places".to_owned());
    }
    Ok(true)
}

/// The code of each flowchart in the document `text`.
fn flowcharts(text: &str) -> Vec<String> {
    let mut codes = diagrams(text);
    codes.retain(|code| read(code, &LIMITS) != Err(Unread::Other));
    codes
}

/// The code of each diagram in the document `text`.
fn diagrams(text: &str) -> Vec<String> {
    let blocks = parse(text);
    let codes = blocks.iter().filter_map(|block| match block {
        Block::CodeBlock {
            info: Some(info),
            text,
            ..
        } if info == "mermaid" => Some(text),
        _ => None,
    });
    codes.map(Cow::to_string).collect()
}

#[test]
fn reader_and_engine_agree() {
    let usual = flowcharts(include_str!(
        "../../../../../tests/fixtures/markdown/flowcharts.md"
    ));
    assert_eq!(usual.len(), 43);
    let others = flowcharts(include_str!(
        "../../../../../tests/fixtures/markdown/diagrams.md"
    ));
    assert_ne!(others.len(), 0);
    let mut left_out = Vec::new();
    for code in usual.iter().chain(&others) {
        match compare(code) {
            Ok(true) => {}
            Ok(false) => left_out.push(&**code),
            Err(why) => panic!("{why} in {code}"),
        }
    }
    // One has a text over two lines, which is not edited, and the other no box that either of them understands.
    let is_expected = matches!(left_out[..], [over_lines, unknown]
        if over_lines.contains("The **cat**\n") && unknown.contains("node.one"));
    assert!(is_expected, "{left_out:?}");
}

/// Each way to write a text that the reader and the engine have to see alike.
#[test]
fn texts_agree() {
    let mut left_out = Vec::new();
    for text in [
        "a",
        "a\\nb",
        "a<br>b",
        "\"C:\\temp\"",
        "\"a\\\\nb\"",
        "\"#92;new\"",
        "#35;1",
        "\"&amp;lt;\"",
        "\"`**a**`\"",
        "$$a \\neq b$$",
        "\"$$a \\neq b$$ c\\nd\"",
        "\" \"",
        "\"run `x` now\"",
        "a `b",
        "\"say \\\"a\\\"\"",
    ] {
        for code in [
            format!("graph TD\nA[{text}] --> B"),
            format!("graph TD\nA@{{ label: {text} }} --> B"),
            format!("graph TD\nA -->|{text}| B"),
            format!("graph TD\nA -- {text} --> B"),
        ] {
            match compare(&code) {
                Ok(true) => {}
                Ok(false) => left_out.push(code),
                Err(why) => panic!("{why} in {code}"),
            }
        }
    }
    // Mermaid reads these in another way, so they are not edited.
    let expected = [
        "A@{ label: #35;1 } --> B",
        "A -- \" \" --> B",
        "A@{ label: \"say \\\"a\\\"\" } --> B",
        "A@{ label: $$a \\neq b$$ } --> B",
    ];
    let mut left_out: Vec<_> = left_out
        .iter()
        .map(|code| &code["graph TD\n".len()..])
        .collect();
    left_out.sort_unstable();
    let mut expected = expected.to_vec();
    expected.sort_unstable();
    assert_eq!(left_out, expected);
}

/// The elements come with the SVG, which has to be the one that is made without them.
#[test]
fn the_svg_is_the_same_with_elements() {
    let fixtures = [
        include_str!("../../../../../tests/fixtures/markdown/flowcharts.md"),
        include_str!("../../../../../tests/fixtures/markdown/diagrams.md"),
    ];
    let style = style(LOOK);
    for fixture in fixtures {
        for code in diagrams(fixture) {
            let svg = try_render_svg_bare(&code, &style).ok();
            let model = try_prepare_drawing(&code, &style, Hover::Off, style.text).ok();
            assert_eq!(model.map(|model| model.to_svg_bare()), svg, "{code}");
        }
    }
}

#[test]
fn unseen_arrows_agree() {
    for code in [
        "A ~~~|a b| A",
        "A ~~~|x| A\nA ~~~|y| A --> A",
        "A ~~~|x| B ~~~ C",
    ] {
        assert_eq!(compare(&format!("graph TD\n{code}")), Ok(true), "{code}");
    }
}

/// At least 80 % of the charts have to be there for both, or the test says little.
#[test]
fn generated_charts_agree() {
    let mut runner = TestRunner::default();
    let (count, compared) = (Cell::new(0_u32), Cell::new(0_u32));
    let made = runner.run(&charts(false), |code| {
        let is_compared = compare(&code).map_err(TestCaseError::fail)?;
        count.set(count.get() + 1);
        compared.set(compared.get() + u32::from(is_compared));
        Ok(())
    });
    assert_eq!(made.map_err(|err| err.to_string()), Ok(()));
    assert!(
        compared.get() * 5 >= count.get() * 4,
        "{compared:?} of {count:?}"
    );
}

/// `code` after `action`. `None` if it is refused.
fn edited(code: &str, chart: &Chart, action: &Action) -> Option<String> {
    let changed = change(code, chart, action, &LIMITS).ok()?;
    let mut after = code.to_owned();
    for own in changed.changes.iter().rev() {
        after.replace_range(own.range.start as usize..own.range.end as usize, &own.text);
    }
    Some(after)
}

proptest! {
    /// An edit is checked with the reader alone, so what it gives has to be drawn as the reader reads it.
    #[test]
    fn edited_charts_agree(
        mut code in prop_oneof![3 => charts(false), 1 => charts(true)],
        actions in prop::collection::vec((any::<Index>(), text()), 1..4),
    ) {
        for (pick, text) in actions {
            let Ok(chart) = read(&code, &LIMITS) else { return Ok(()) };
            let parts: Vec<_> = chart.parts().collect();
            if parts.is_empty() {
                return Ok(());
            }
            let Some(after) = edited(&code, &chart, &Action::Text(*pick.get(&parts), text)) else {
                continue;
            };
            let compared = compare(&after);
            prop_assert!(compared.is_ok(), "{} in {after:?} from {code:?}", compared.unwrap_err());
            code = after;
        }
    }

    /// The same for new boxes and arrows.
    #[test]
    fn charts_with_new_parts_agree(
        mut code in prop_oneof![3 => charts(false), 1 => charts(true)],
        steps in steps(),
    ) {
        for step in steps {
            let Ok(chart) = read(&code, &LIMITS) else { return Ok(()) };
            let after = step.action(&chart).and_then(|action| edited(&code, &chart, &action));
            let Some(after) = after else { continue };
            let compared = compare(&after);
            prop_assert!(compared.is_ok(), "{} in {after:?} from {code:?}", compared.unwrap_err());
            code = after;
        }
    }

    #[test]
    fn faulty_charts_agree(code in prop_oneof![charts(true), changed_charts()]) {
        let compared = compare(&code);
        prop_assert!(compared.is_ok(), "{}", compared.unwrap_err());
    }
}
