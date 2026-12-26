//! Random edits of flowcharts in documents: the chart is the wanted one after each, and all else is as it was.

use std::fmt::Write;

use nagira_core::newline::{LineEnding, dominant, normalize};
use nagira_core::{ByteRange, Replacement};
use nagira_markdown::edit::{CodeChange, Fenced, Spot};
use nagira_markdown::flowchart::{Action, Chart, ChartPart, Limits, Refused, Shape, change, read};
use nagira_markdown::{Block, parse, split};
use proptest::prelude::*;
use proptest::sample::{Index, select};

#[path = "common/charts.rs"]
mod charts;

use charts::{changed_charts, charts};

/// Those of the app.
const LIMITS: Limits = Limits {
    bytes: 32 * 1024,
    line: 1_000,
    items: 400,
    depth: 8,
};

/// What a text is made of.
const PIECES: [&str; 46] = [
    "a",
    "One",
    "two words",
    "end",
    "o",
    "x",
    "1",
    "é",
    "日本",
    " ",
    " ",
    "\n",
    "\\",
    "\\n",
    "\"",
    "#",
    ";",
    "#quot;",
    "#92;",
    "&",
    "&amp;",
    "&lt",
    "<",
    "<br>",
    ">",
    "[",
    "]",
    "(",
    ")",
    "{",
    "}",
    "|",
    "/",
    "-",
    "--",
    "-->",
    ".",
    "=",
    "~",
    "%",
    "%%",
    ":",
    "'",
    "@{",
    "+",
    ",",
];

/// The same with what cannot be written everywhere.
const ODD_PIECES: [&str; 12] = [
    "`",
    "$$",
    "$",
    "%%{",
    "}%%",
    "direction ",
    "LR",
    "style",
    "classDef",
    "\t",
    "\u{2028}",
    "\u{0}",
];

fn text() -> impl Strategy<Value = String> {
    let usual = select(&PIECES[..]);
    let odd = prop_oneof![5 => select(&PIECES[..]), 2 => select(&ODD_PIECES[..])];
    let joined = |pieces: Vec<&str>| pieces.concat();
    prop_oneof![
        4 => prop::collection::vec(usual, 0..6).prop_map(joined),
        1 => prop::collection::vec(odd, 0..6).prop_map(joined),
    ]
}

/// What is before each line of the block, and before its first one.
const AROUND: [(&str, &str); 9] = [
    ("", ""),
    ("> ", "> "),
    (">", ">"),
    ("- ", "  "),
    ("1. ", "   "),
    ("> - ", ">   "),
    ("- > ", "  > "),
    ("> > ", "> > "),
    // Five blanks behind the `-` would be indented code, so it is only used without an indent.
    ("-\t", "\t"),
];

/// A document with a chart, which has another one with the same code behind it if `is_twice` says so.
#[derive(Clone, Debug)]
struct Document {
    around: (&'static str, &'static str),
    fence: &'static str,
    indent: &'static str,
    has_text: bool,
    is_twice: bool,
    ending: &'static str,
    has_end: bool,
}

impl Document {
    fn text(&self, code: &str) -> String {
        let (first, others) = self.around;
        let mut lines = Vec::new();
        let code = normalize(code, LineEnding::Lf);
        let blocks = if self.is_twice { 2 } else { 1 };
        for _ in 0..blocks {
            let mut start = first;
            if self.has_text {
                lines.extend([format!("{first}a *b*"), others.trim_end().to_owned()]);
                start = others;
            }
            lines.push(format!("{start}{}{}mermaid", self.indent, self.fence));
            // A blank after a bare `>` would be a part of it.
            let line = |line: &str| format!("{others}{}{line}", self.indent);
            lines.extend(code.split('\n').map(line));
            lines.push(format!("{others}{}{}", self.indent, self.fence));
            lines.push(String::new());
        }
        if self.has_text {
            lines.push("below [c](d)".to_owned());
        } else {
            lines.pop();
        }
        lines.join(self.ending) + if self.has_end { self.ending } else { "" }
    }
}

fn document() -> impl Strategy<Value = Document> {
    (
        select(&AROUND[..]),
        select(vec!["```", "~~~", "`````"]),
        select(vec!["", "", " ", "  "]),
        any::<[bool; 3]>(),
        select(vec!["\n", "\r\n", "\r"]),
    )
        .prop_map(
            |(around, fence, indent, [has_text, is_twice, has_end], ending)| Document {
                around,
                fence,
                indent: if around.1 == "\t" { "" } else { indent },
                has_text,
                is_twice,
                ending,
                has_end,
            },
        )
}

/// The code of each diagram of `text`, and all that is around them, without places.
fn blocks_of(text: &str) -> (Vec<String>, String) {
    let mut codes = Vec::new();
    let mut around = String::new();
    describe(&parse(text), &mut codes, &mut around);
    (codes, around)
}

fn describe(blocks: &[Block<'_>], codes: &mut Vec<String>, around: &mut String) {
    for block in blocks {
        match block {
            Block::CodeBlock {
                info, closed, text, ..
            } => {
                let _ = write!(around, "code {info:?} {closed};");
                codes.push(plain(text));
            }
            Block::Quote { blocks, .. } => {
                around.push_str("quote(");
                describe(blocks, codes, around);
                around.push(')');
            }
            Block::List { items, ordered, .. } => {
                let _ = write!(around, "list {ordered:?}(");
                for item in items {
                    describe(&item.blocks, codes, around);
                    around.push(',');
                }
                around.push(')');
            }
            Block::Paragraph { inlines, .. } => {
                let _ = write!(around, "paragraph of {};", inlines.len());
            }
            _ => around.push_str("other;"),
        }
    }
}

/// `code` with `\n` for each line break, and nothing in its blank lines, whose blanks can be of the item around it.
fn plain(code: &str) -> String {
    let code = normalize(code, LineEnding::Lf);
    let own = |line: &'_ str| {
        if line.trim().is_empty() {
            String::new()
        } else {
            line.to_owned()
        }
    };
    code.lines()
        .map(own)
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end()
        .to_owned()
}

/// `text` as a chart shows it, without the line breaks at its ends.
fn trimmed(text: &str) -> String {
    let text = normalize(text, LineEnding::Lf);
    let lines: Vec<_> = text.trim().lines().map(str::trim).collect();
    lines.join("\n")
}

/// What is drawn of each box and arrow, with `text` for `part`.
fn drawn(chart: &Chart, part: Option<(ChartPart, &str)>) -> Vec<String> {
    let text_of = |own: ChartPart, old: &str| match part {
        Some((part, text)) if part == own => text.to_owned(),
        _ => old.to_owned(),
    };
    let is_changed = |own| part.is_some_and(|(part, _)| part == own);
    let boxes = (0..).zip(chart.boxes()).map(|(number, own)| {
        let part = ChartPart::Box(number);
        // An opener without its closer is drawn as a rectangle, and gets one with its text.
        let shape = match &own.shape {
            Shape::Loose if is_changed(part) => &Shape::Rectangle,
            shape => shape,
        };
        let text = trimmed(&text_of(part, &own.text));
        format!("{} {text:?} {shape:?} {:?}", own.name, own.subgraph)
    });
    let arrows = (0..).zip(chart.arrows()).map(|(number, own)| {
        let text = text_of(ChartPart::Arrow(number), own.text.as_deref().unwrap_or(""));
        let text = trimmed(&text);
        format!("{:?} {:?} {text:?} {:?}", own.from, own.to, own.kind)
    });
    let others = [format!(
        "{:?} {:?} {:?}",
        chart
            .subgraphs()
            .iter()
            .map(|own| (&own.name, own.parent))
            .collect::<Vec<_>>(),
        chart.unknown_lines(),
        chart.direction()
    )];
    boxes.chain(arrows).chain(others).collect()
}

/// Texts with one of these cannot be written in all places.
const NOT_EVERYWHERE: [&str; 8] = [
    "`",
    "$$",
    "%%",
    "direction",
    "style",
    "classDef",
    "\u{2028}",
    "\u{0}",
];

/// Whether `text` can be refused, although nothing is wrong with the chart.
fn can_be_refused(why: Refused, code: &str, chart: &Chart, part: ChartPart, text: &str) -> bool {
    let place = chart.place(part);
    if why == Refused::TooLarge {
        // One sign can become a code of twelve.
        let most = text.len() * "#92;#8203;br".len();
        let mut lines = code.lines();
        return code.len() + most > LIMITS.bytes
            || lines.any(|line| line.len() + most > LIMITS.line);
    }
    let is_shared = || {
        let arrows = 0..chart.arrows().len() as u32;
        let same = arrows.filter(|&number| chart.place(ChartPart::Arrow(number)) == place);
        matches!(part, ChartPart::Arrow(_)) && same.count() > 1
    };
    let start = code[..place.start as usize]
        .rfind(['\n', '\r'])
        .map_or(0, |at| at + 1);
    let line = code[start..].split(['\n', '\r']).next().unwrap_or_default();
    // A word and a sign on the line of the text can mean something together. A box can have its text on another line than
    // its first one.
    let name = match part {
        ChartPart::Box(number) => chart.boxes().get(number as usize).map(|own| &*own.name),
        ChartPart::Arrow(_) => None,
    };
    let has_name = |line: &str| name.is_some_and(|name| line.contains(name));
    let others = || code.lines().filter(|line| has_name(line));
    let mut odd_lines = ["style", "classDef", "direction", "<"].iter();
    let is_odd = |line: &str| line.contains("%%") && line.contains('{');
    !chart.takes_text(part)
        || is_shared()
        || NOT_EVERYWHERE.iter().any(|odd| text.contains(odd))
        || odd_lines.any(|odd| {
            let is_setting = |line: &str| line.trim_start().starts_with(odd);
            line.contains(odd) || others().any(|line| line.contains(odd) && !is_setting(line))
        })
        || code.lines().any(is_odd)
}

/// Makes the action in the first diagram of `text`, and checks all that comes out. `None` if nothing is changed.
fn act(text: &str, pick: Index, new: &str) -> Result<Option<Replacement>, String> {
    let pieces = split(text);
    let ending = dominant(text);
    let spot = |piece| Spot {
        text,
        ending,
        split: &pieces,
        piece,
    };
    let fenced = (0..pieces.pieces.len()).find_map(|piece| Fenced::new(spot(piece)));
    let fenced = fenced.ok_or("no closed block")?;
    let code = fenced.code();
    let Ok(chart) = read(code, &LIMITS) else {
        return Ok(None);
    };
    let parts: Vec<_> = chart.parts().collect();
    if parts.is_empty() {
        return Ok(None);
    }
    let part = *pick.get(&parts);
    let action = Action::Text(part, new.to_owned());
    let changed = match change(code, &chart, &action, &LIMITS) {
        Ok(changed) => changed,
        Err(why) if can_be_refused(why, code, &chart, part, new) => return Ok(None),
        Err(why) => return Err(format!("{why:?}: {new:?} for {part:?}")),
    };
    if changed.changes.is_empty() {
        let is_same = trimmed(text_of(&chart, part)) == trimmed(new);
        return if is_same {
            Ok(None)
        } else {
            Err("nothing is changed".to_owned())
        };
    }
    let wanted = drawn(&chart, Some((part, &trimmed(new))));
    if drawn(&changed.chart, None) != wanted {
        return Err(format!("{:?} for {wanted:?}", drawn(&changed.chart, None)));
    }
    let mut after = code.to_owned();
    for CodeChange { range, text } in changed.changes.iter().rev() {
        after.replace_range(range.start as usize..range.end as usize, text);
    }
    check_line(code, &after, changed.chart.place(part))?;
    let made = fenced
        .write(&changed.changes, 0)
        .ok_or("the block does not take it")?
        .made;
    let whole = made.apply(text).ok_or("no text")?;
    let (mut codes, around) = blocks_of(text);
    codes[0] = plain(&after);
    if blocks_of(&whole) != (codes, around) {
        return Err(format!("another document: {whole:?}"));
    }
    Ok(Some(made))
}

fn text_of(chart: &Chart, part: ChartPart) -> &str {
    let text = match part {
        ChartPart::Box(number) => Some(chart.boxes()[number as usize].text.as_str()),
        ChartPart::Arrow(number) => chart.arrows()[number as usize].text.as_deref(),
    };
    text.unwrap_or_default()
}

/// Checks that the changes of `code` are on the line where the part has its text in `after`, and leave the other lines.
fn check_line(code: &str, after: &str, place: ByteRange) -> Result<(), String> {
    const BREAKS: [char; 2] = ['\n', '\r'];
    let start = after[..place.start as usize]
        .rfind(BREAKS)
        .map_or(0, |at| at + 1);
    let end = after[place.end as usize..]
        .find(BREAKS)
        .map_or("", |at| &after[place.end as usize + at..]);
    let own = code
        .strip_prefix(&after[..start])
        .and_then(|own| own.strip_suffix(end));
    match own {
        Some(own) if !own.contains(BREAKS) => Ok(()),
        _ => Err(format!("another line is changed: {after:?}")),
    }
}

/// `text` after each of the actions, which are then all turned around.
fn check(text: &str, actions: &[(Index, String)]) -> Result<(), String> {
    let mut now = text.to_owned();
    let mut back = Vec::new();
    for (pick, new) in actions {
        let Some(made) = act(&now, *pick, new).map_err(|why| format!("{why} in {now:?}"))? else {
            continue;
        };
        let (start, end) = (made.range.start as usize, made.range.end as usize);
        let end_after = made.range.start + made.text.len() as u32;
        back.push(Replacement {
            range: ByteRange::new(made.range.start, end_after),
            text: now[start..end].to_owned(),
        });
        now = made.apply(&now).ok_or("no text")?;
    }
    while let Some(made) = back.pop() {
        now = made.apply(&now).ok_or("no text")?;
    }
    if now == text {
        Ok(())
    } else {
        Err(format!("{now:?} is not {text:?}"))
    }
}

fn actions() -> impl Strategy<Value = Vec<(Index, String)>> {
    prop::collection::vec((any::<Index>(), text()), 1..6)
}

proptest! {
    #[test]
    fn flowcharts_in_documents(
        code in prop_oneof![3 => charts(false), 1 => charts(true)],
        document in document(),
        actions in actions(),
    ) {
        let text = document.text(&code);
        prop_assert!(!blocks_of(&text).0.is_empty());
        let made = check(&text, &actions);
        prop_assert!(made.is_ok(), "{}", made.unwrap_err());
    }

    /// Broken code can have texts that no way fits. What is written says what is wanted all the same.
    #[test]
    fn a_change_never_panics(
        code in prop_oneof![changed_charts(), any::<String>()],
        pick in any::<Index>(),
        new in prop_oneof![text(), any::<String>()],
    ) {
        let Ok(chart) = read(&code, &LIMITS) else { return Ok(()) };
        let parts: Vec<_> = chart.parts().collect();
        if parts.is_empty() {
            return Ok(());
        }
        let part = *pick.get(&parts);
        if let Ok(changed) = change(&code, &chart, &Action::Text(part, new.clone()), &LIMITS)
            && !changed.changes.is_empty()
        {
            let wanted = drawn(&chart, Some((part, &trimmed(&new))));
            prop_assert_eq!(drawn(&changed.chart, None), wanted);
        }
    }
}
