//! Random clicks on the parts of charts, with keys and the menu between them. What is deleted is gone from the chart,
//! all else of the document keeps its bytes, and Undo brings each step back.

use nagira_markdown::flowchart::{Chart, ChartPart, End};
use proptest::prelude::*;
use proptest::sample::{Index, select};
use rune::{Key, KeyPlatform, Runtime};

use super::super::on_block::{self, tests::repeat};
use super::super::tests::{page, text};
use super::back_tests::reload;
use super::new_tests::{add_key, marked, on_any_platform};
use super::plus_tests::{click_plus, has_plus};
use super::tests::{click_part, drawn_in, open_menu, usable, wait};
use super::*;
use crate::document::undo::Way;
use crate::tests::acts::{Act, go, has_open_row, make, pressed, steps};
use crate::tests::helpers::{primary, settle};

/// Large enough for all of a chart.
const WINDOW: (f32, f32) = (1_600.0, 3_000.0);

const LINES: [&str; 18] = [
    "A[One] --> B{Two}",
    "B -->|yes| C",
    "B -- no --> D((Four))",
    "A & B --> C & D",
    "C -.-> A --> E",
    "D ==> D",
    "E[\"f(x) #quot;\"]",
    "subgraph s [Group]",
    "end",
    "s --> A",
    "A ~~~ E",
    "style B fill:#eee",
    "class A,B hot",
    "linkStyle 1 stroke:red",
    "click B \"https://example.com\"",
    "%% a note",
    "a.b --> c",
    "",
];

/// A document with a chart as its second block, in one of several surroundings.
fn document() -> impl Strategy<Value = String> {
    let lines = prop::collection::vec(select(&LINES[..]), 0..9);
    let around = select(vec![("", ""), ("> ", ">"), ("  ", "")]);
    (lines, around, any::<bool>()).prop_map(|(lines, (start, blank), has_crlf)| {
        let mut all = vec!["a", "", "```mermaid", "flowchart LR"];
        all.extend(lines);
        all.extend(["```", "", "b", ""]);
        let mut text = String::new();
        for (number, line) in all.iter().enumerate() {
            // The first line of an item has its marker.
            let start = if number == 0 && start == "  " {
                "- "
            } else {
                start
            };
            text += if line.is_empty() { blank } else { start };
            text += line;
            text += if has_crlf { "\r\n" } else { "\n" };
        }
        text
    })
}

#[derive(Clone, Debug)]
enum Step {
    Click(Index),
    /// A key that deletes, and how often it is repeated.
    Delete(Key, usize),
    /// The key for a new box.
    New,
    /// The plus on the selected box, if there is one.
    Plus,
    /// A new box with the menu.
    MenuNew,
    /// The menu deletes the part that is selected.
    MenuDelete,
    /// The theme of the system. Whether it is dark.
    Theme(bool),
    Undo,
    Redo,
    Press(Key),
    Type(&'static str),
    /// A sign of an input method, and whether it is written.
    Compose(&'static str, bool),
    Break,
    Cut,
    Paste(&'static str),
    /// Another program changes the file. Whether it writes another text into a box.
    Reload(bool),
}

const PASTED: [&str; 5] = ["two\r\nlines", " ", "[x](y) `z`", "\\n\n\n", "```\n-->|\"|"];

const SIGNS: [&str; 14] = [
    "x", "e", "o", " ", "\"", "|", "`", "\\", "]", "n", "#", ";", "日", "-->",
];

fn step() -> impl Strategy<Value = Step> {
    let other = vec![
        Key::Escape,
        Key::Enter,
        Key::Tab,
        Key::Down,
        Key::Up,
        Key::Left,
        Key::Right,
        Key::Home,
        Key::End,
    ];
    prop_oneof![
        4 => any::<Index>().prop_map(Step::Click),
        4 => (select(vec![Key::Backspace, Key::Delete]), 0..3_usize)
            .prop_map(|(key, count)| Step::Delete(key, count)),
        2 => Just(Step::New),
        2 => Just(Step::Plus),
        1 => Just(Step::MenuNew),
        1 => Just(Step::MenuDelete),
        1 => any::<bool>().prop_map(Step::Theme),
        2 => Just(Step::Undo),
        1 => Just(Step::Redo),
        3 => select(other).prop_map(Step::Press),
        6 => select(&SIGNS[..]).prop_map(Step::Type),
        1 => (select(&SIGNS[..]), any::<bool>())
            .prop_map(|(sign, is_written)| Step::Compose(sign, is_written)),
        1 => Just(Step::Break),
        1 => Just(Step::Cut),
        1 => select(&PASTED[..]).prop_map(Step::Paste),
        1 => any::<bool>().prop_map(Step::Reload),
    ]
}

/// The boxes of a chart, and the ends of its arrows.
#[derive(Debug, Eq, PartialEq)]
struct Drawn {
    boxes: Vec<String>,
    arrows: Vec<[String; 2]>,
}

impl Drawn {
    fn of(chart: &Chart) -> Self {
        let name = |end| match end {
            End::Box(number) => chart.boxes()[number as usize].name.clone(),
            // One that has lost its last box is drawn as a box with its name.
            End::Subgraph(number) => {
                let name = &chart.subgraphs()[number as usize].name;
                name.clone().expect("the name of an end")
            }
        };
        let arrows = chart.arrows().iter();
        Self {
            boxes: chart.boxes().iter().map(|own| own.name.clone()).collect(),
            arrows: arrows.map(|own| [name(own.from), name(own.to)]).collect(),
        }
    }

    fn without(mut self, part: ChartPart) -> Self {
        match part {
            ChartPart::Box(number) => {
                let name = self.boxes.remove(number as usize);
                self.arrows.retain(|ends| !ends.contains(&name));
            }
            ChartPart::Arrow(number) => {
                self.arrows.remove(number as usize);
            }
        }
        self
    }

    /// Without what the order says. A box that stands for a subgraph without one comes and goes with its arrows.
    fn sorted(mut self) -> Self {
        self.boxes.retain(|name| name != "s");
        self.boxes.sort();
        self.arrows.sort();
        self
    }
}

/// The chart, and the document without its code.
fn read_chart(rt: &Runtime<State>) -> Option<(Chart, String)> {
    let own = page(rt).split.pieces.get(1)?;
    let source = text(rt);
    let code = code_of(source, &page(rt).split.pieces, 1);
    let content = own.content.start as usize..own.content.end as usize;
    let rest = [&source[..content.start], &source[content.end..]].concat();
    Some((read(&code, &LIMITS).ok()?, rest))
}

/// The parts of the second block that the mouse can select.
fn seen_parts(rt: &Runtime<State>) -> Vec<ChartPart> {
    let Some(own) = page(rt).split.pieces.get(1) else {
        return Vec::new();
    };
    if !own.is_diagram(text(rt)) {
        return Vec::new();
    }
    let code = code_of(text(rt), &page(rt).split.pieces, 1);
    let picture = rt.state.diagrams.picture(&code);
    let Some(places) = picture.as_ref().and_then(|picture| picture.places.as_ref()) else {
        return Vec::new();
    };
    let boxes = (0..).zip(&places.boxes);
    let boxes = boxes.filter_map(|(number, own)| own.as_ref().map(|_| ChartPart::Box(number)));
    let arrows = (0..).zip(&places.arrows);
    let arrows = arrows.filter(|(_, own)| !own.line.is_empty());
    let arrows = arrows.map(|(number, _)| ChartPart::Arrow(number));
    boxes.chain(arrows).collect()
}

fn delete(rt: &mut Runtime<State>, key: &Key, repeats: usize) -> Result<(), TestCaseError> {
    if page(rt).is_text_open() {
        for _ in 0..=repeats {
            write(rt, &Act::Press(pressed(key.clone(), false)))?;
        }
        return Ok(());
    }
    let has_part = has_own(rt);
    take(rt, |rt| {
        make(rt, &Act::Press(pressed(key.clone(), false)));
        let after = text(rt).to_owned();
        for _ in 0..repeats {
            repeat(rt, key.clone());
        }
        prop_assert!(!has_part || *text(rt) == after, "a held key takes one part");
        Ok(())
    })
}

/// Does what deletes the part that is selected. All else of the chart stays.
fn take(
    rt: &mut Runtime<State>,
    how: impl FnOnce(&mut Runtime<State>) -> Result<(), TestCaseError>,
) -> Result<(), TestCaseError> {
    let own = page(rt).own_part();
    let before = read_chart(rt);
    let (source, count) = (text(rt).to_owned(), steps(rt, Way::Undo));
    how(rt)?;
    let after = text(rt).to_owned();
    // Without the block above it the diagram is the first one, and the chart is not read there.
    let Some(own) = own.filter(|own| own.piece == 1) else {
        return Ok(());
    };
    if after == source {
        prop_assert_eq!(page(rt).own_part(), Some(own), "refused");
        prop_assert_eq!(steps(rt, Way::Undo), count);
        return Ok(());
    }
    prop_assert_eq!(steps(rt, Way::Undo), count + 1);
    let (chart, rest) = before.expect("a chart before");
    let (chart_after, rest_after) = read_chart(rt).expect("a chart after");
    prop_assert_eq!(rest_after, rest, "all around the code stays");
    let wanted = Drawn::of(&chart).without(own.part).sorted();
    prop_assert_eq!(
        Drawn::of(&chart_after).sorted(),
        wanted,
        "{:?} of {:?}",
        own.part,
        source
    );
    prop_assert!(
        page(rt).own_part().is_some() || matches!(page(rt).active.place, Where::On(1)),
        "the caret stays in the diagram"
    );
    Ok(())
}

/// Whether a part of the second block is selected.
fn has_own(rt: &Runtime<State>) -> bool {
    page(rt).own_part().is_some_and(|own| own.piece == 1)
}

/// Opens the menu, and picks this entry if it can be.
fn pick(rt: &mut Runtime<State>, id: &str) {
    open_menu(rt);
    let is_there = usable(rt).iter().any(|own| own == id);
    rt.resolve_popup(is_there.then_some(id)).expect("the menu");
    settle(rt);
}

/// Does what makes a new box. Nothing of the chart that was there changes, and the new box is selected.
fn add(
    rt: &mut Runtime<State>,
    how: impl FnOnce(&mut Runtime<State>),
) -> Result<(), TestCaseError> {
    let own = page(rt).own_part();
    let is_here = own.is_some() || matches!(page(rt).active.place, Where::On(_));
    let before = read_chart(rt);
    let (source, count) = (text(rt).to_owned(), steps(rt, Way::Undo));
    how(rt);
    if text(rt) == source {
        prop_assert_eq!(page(rt).own_part(), own);
        prop_assert_eq!(steps(rt, Way::Undo), count);
        return Ok(());
    }
    prop_assert!(is_here, "only in a diagram");
    prop_assert_eq!(steps(rt, Way::Undo), count + 1);
    // Without the block above it the diagram is the first one, and the chart is not read there.
    let Some(new) = page(rt).own_part().filter(|own| own.piece == 1) else {
        return Ok(());
    };
    let (chart, rest) = before.expect("a chart before");
    let (after, rest_after) = read_chart(rt).expect("a chart after");
    prop_assert_eq!(rest_after, rest, "all around the code stays");
    let ChartPart::Box(number) = new.part else {
        return Err(TestCaseError::fail("no box is selected"));
    };
    let made = &after.boxes()[number as usize];
    prop_assert_eq!(&*made.text, "New");
    let mut wanted = Drawn::of(&chart);
    wanted.boxes.push(made.name.clone());
    if let Some(PartPlace {
        part: ChartPart::Box(from),
        ..
    }) = own
    {
        let old = &chart.boxes()[from as usize];
        wanted.arrows.push([old.name.clone(), made.name.clone()]);
        prop_assert_eq!(made.subgraph, old.subgraph);
    }
    prop_assert_eq!(Drawn::of(&after).sorted(), wanted.sorted());
    for old in chart.boxes() {
        let now = after.boxes().iter().find(|own| own.name == old.name);
        prop_assert_eq!(now.map(|own| &own.text), Some(&old.text));
    }
    Ok(())
}

/// The lines of a text without the blanks around them, and without empty ones at its ends.
fn lines_of(text: &str) -> Vec<&str> {
    text.trim().lines().map(str::trim).collect()
}

/// Makes an act that can change the text of the part that is selected, and nothing else of its chart.
fn write(rt: &mut Runtime<State>, act: &Act) -> Result<(), TestCaseError> {
    let own = page(rt).own_part();
    let before = read_chart(rt);
    let count = steps(rt, Way::Undo);
    let writes = match act {
        Act::Press(key) => matches!(key.key, Key::Text(_)) && !key.mods.cmd,
        Act::Compose { .. } | Act::Paste(_) => true,
        _ => false,
    };
    let is_closed = own.is_some() && !page(rt).is_text_open();
    let only_adds = writes && is_closed && marked(rt).is_none();
    make(rt, act);
    let (Some(own), Some((chart, rest))) = (own, before) else {
        return Ok(());
    };
    let (after, rest_after) = read_chart(rt).expect("a chart after");
    prop_assert_eq!(rest_after, rest, "all around the code stays");
    prop_assert_eq!(Drawn::of(&after), Drawn::of(&chart));
    let texts = |chart: &Chart| -> Vec<_> {
        let boxes = chart.boxes().iter().map(|own| own.text.clone());
        let arrows = chart.arrows().iter();
        boxes
            .chain(arrows.map(|own| own.text.clone().unwrap_or_default()))
            .collect()
    };
    let index = match own.part {
        ChartPart::Box(number) => number as usize,
        ChartPart::Arrow(number) => chart.boxes().len() + number as usize,
    };
    let (mut old, mut new) = (texts(&chart), texts(&after));
    let is_same = old == new;
    if only_adds {
        let (old, new) = (lines_of(&old[index]), lines_of(&new[index]));
        let (old, new) = (old.join("\n"), new.join("\n"));
        prop_assert!(new.starts_with(&old), "{old:?} became {new:?}");
    }
    for texts in [&mut old, &mut new] {
        texts.remove(index);
    }
    prop_assert_eq!(new, old, "the other texts stay");
    prop_assert!(
        !is_same || steps(rt, Way::Undo) == count,
        "a step without an edit"
    );
    if page(rt).is_text_open() {
        prop_assert_eq!(page(rt).own_part(), Some(own));
    }
    check_open(rt)
}

/// What the open text shows is that of its part, and the keys go there.
fn check_open(rt: &Runtime<State>) -> Result<(), TestCaseError> {
    let page = page(rt);
    if !page.is_text_open() {
        return Ok(());
    }
    let own = page.own_part().expect("the part of the text");
    let now = page.text_of_part(text(rt), own);
    let now = now.expect("a part with a text");
    prop_assert_eq!(lines_of(&page.active.edit.text), lines_of(&now));
    let elements = rt.elements();
    let focused = elements.iter().find(|e| e.focused);
    let key = focused.and_then(|e| e.key.clone());
    prop_assert_eq!(key, Some(page.active_key()));
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn parts_are_deleted_and_brought_back(
        mut source in document(),
        all in prop::collection::vec(step(), 1..20),
        is_mac in any::<bool>(),
    ) {
        let mut rt = drawn_in(&source, WINDOW);
        rt.use_clipboard(&rune::clipboard::memory());
        let platform = if is_mac { KeyPlatform::Mac } else { KeyPlatform::Windows };
        rt.set_key_platform(platform);
        // `go` presses the shortcut of the system the test runs on.
        let has_shortcut = is_mac == cfg!(target_os = "macos");
        let go_back = |rt: &mut Runtime<State>, way| {
            if has_shortcut {
                go(rt, way, false);
            } else {
                on_block::tests::go(rt, way);
            }
        };
        for step in all {
            match step {
                Step::Click(pick) => {
                    let parts = seen_parts(&rt);
                    if !parts.is_empty() {
                        click_part(&mut rt, 1, *pick.get(&parts));
                    }
                }
                Step::Delete(key, repeats) => delete(&mut rt, &key, repeats)?,
                // Elsewhere they can take the diagram, or put a block above it. The menu has other entries, and Tab would
                // leave the page, so that the next keys would press buttons of the app.
                Step::Break | Step::Cut | Step::Paste(_) | Step::MenuNew | Step::MenuDelete
                | Step::Press(Key::Tab) if page(&rt).own_part().is_none() => {}
                Step::New => add(&mut rt, |rt| make(rt, &Act::Press(on_any_platform(&add_key()))))?,
                Step::Plus if has_own(&rt) && has_plus(&rt) => add(&mut rt, click_plus)?,
                Step::MenuNew => add(&mut rt, |rt| pick(rt, "add-box"))?,
                Step::MenuDelete => take(&mut rt, |rt| {
                    pick(rt, "delete-element");
                    Ok(())
                })?,
                Step::Theme(is_dark) => {
                    let before = text(&rt).to_owned();
                    rt.set_system_dark(is_dark);
                    settle(&mut rt);
                    prop_assert_eq!(text(&rt), &before);
                }
                Step::Undo if steps(&rt, Way::Undo) > 0 => go_back(&mut rt, Way::Undo),
                Step::Redo if steps(&rt, Way::Redo) > 0 => go_back(&mut rt, Way::Redo),
                Step::Undo | Step::Redo | Step::Plus => {}
                Step::Press(key) => write(&mut rt, &Act::Press(pressed(key, false)))?,
                Step::Type(sign) => {
                    write(&mut rt, &Act::Press(pressed(Key::Text(sign.to_owned()), false)))?;
                }
                Step::Compose(sign, is_written) => {
                    let written = is_written.then_some(sign);
                    write(&mut rt, &Act::Compose { draft: "か", written })?;
                }
                Step::Break => write(&mut rt, &Act::Press(pressed(Key::Enter, true)))?,
                Step::Cut => write(&mut rt, &Act::Press(on_any_platform(&primary('x'))))?,
                Step::Paste(pasted) => write(&mut rt, &Act::Paste(pasted))?,
                Step::Reload(is_other) => {
                    source = text(&rt).to_owned();
                    if is_other {
                        source = source.replace("A[One]", "A[First]");
                    }
                    let last = page(&rt).own_part().and(read_chart(&rt));
                    reload(&mut rt, source.clone());
                    prop_assert_eq!(text(&rt), &source);
                    prop_assert_eq!(steps(&rt, Way::Undo), 0);
                    if last.is_some() {
                        prop_assert!(page(&rt).own_part().is_some(), "the part is there still");
                    }
                }
            }
            wait(&mut rt);
            check_open(&rt)?;
        }
        // A new row that is not written yet goes without a step, and so do blanks that wait.
        let left = |rt: &Runtime<State>| {
            (steps(rt, Way::Undo), has_open_row(rt), page(rt).has_blanks(text(rt)))
        };
        while left(&rt) != (0, false, false) {
            let before = left(&rt);
            go_back(&mut rt, Way::Undo);
            prop_assert_ne!(left(&rt), before);
        }
        prop_assert_eq!(text(&rt), source);
    }
}

/// The usual flowcharts of documents.
const FLOWCHARTS: &str = include_str!("../../../../../tests/fixtures/markdown/flowcharts.md");

#[test]
fn selecting_all_parts_changes_nothing() {
    let mut rt = drawn_in(FLOWCHARTS, (1_000.0, 800.0));
    let pieces = page(&rt).split.pieces.len();
    let mut count = 0;
    for piece in 0..pieces {
        if !page(&rt).split.pieces[piece].is_diagram(FLOWCHARTS) {
            continue;
        }
        let code = code_of(FLOWCHARTS, &page(&rt).split.pieces, piece);
        let Ok(chart) = read(&code, &LIMITS) else {
            continue;
        };
        let parts: Vec<_> = chart.parts().collect();
        count += parts.len();
        rt.update(move |s: &mut State, _| {
            for part in parts {
                s.on_page(|page, doc| {
                    let id = page.ids[piece];
                    page.select_part(doc.text(), id, part);
                    assert_eq!(page.own_part(), Some(PartPlace { piece, part }));
                    page.open_text(doc, None);
                    page.close_text(doc);
                });
            }
        });
        settle(&mut rt);
    }
    assert!(count > 100, "{count} parts");
    assert_eq!(text(&rt), FLOWCHARTS);
    assert_eq!(steps(&rt, Way::Undo), 0);
}
