//! Random edits of flowcharts in documents: the chart is the wanted one after each, and all else is as it was.

use nagira_core::ByteRange;
use nagira_core::newline::{LineEnding, normalize};
use nagira_markdown::edit::CodeChange;
use nagira_markdown::flowchart::{
    Action, Chart, ChartPart, End, Limits, Refused, Shape, change, read,
};
use proptest::prelude::*;
use proptest::sample::{Index, select};

#[allow(dead_code, reason = "only what is around a block is used")]
#[path = "common/blocks.rs"]
mod blocks;
#[path = "common/chart_documents.rs"]
mod chart_documents;
#[path = "common/charts.rs"]
mod charts;
#[path = "common/loops.rs"]
mod loops;
#[path = "common/texts.rs"]
mod texts;

use chart_documents::{applied, blocks_of, check, document};
use charts::{changed_charts, charts};
use loops::has_loop;
use texts::text;

/// Those of the app.
const LIMITS: Limits = Limits {
    bytes: 32 * 1024,
    line: 1_000,
    items: 400,
    depth: 8,
};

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
        let name = |end| match end {
            End::Box(number) => chart.boxes()[number as usize].name.clone(),
            End::Subgraph(number) => format!("subgraph {number}"),
        };
        let ends = [name(own.from), name(own.to)];
        format!("{ends:?} {text:?} {:?}", own.kind)
    });
    let others = [format!(
        "{:?} {:?} {:?}",
        chart
            .subgraphs()
            .iter()
            .map(|own| (&own.name, own.parent))
            .collect::<Vec<_>>(),
        // A list of arrows can become several lines.
        chart.unknown_lines().len(),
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

/// Whether other arrows have the same link in the code.
fn is_shared(chart: &Chart, part: ChartPart) -> bool {
    let place = chart.place(part);
    let arrows = 0..chart.arrows().len() as u32;
    let same = arrows.filter(|&number| chart.place(ChartPart::Arrow(number)) == place);
    matches!(part, ChartPart::Arrow(_)) && same.count() > 1
}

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
    let is_shared = is_shared(chart, part);
    let has_number = |line: &str| {
        let numbers = line.trim_start().strip_prefix("linkStyle ");
        numbers.is_some_and(|own| {
            own.trim_start()
                .starts_with(|sign: char| sign.is_ascii_digit())
        })
    };
    if why == Refused::Counted {
        return is_shared && !chart.unknown_lines().is_empty() && code.lines().any(has_number);
    }
    // The name of an arrow may not be clear then.
    let has_name_of_arrow = is_shared && (code.contains("e1@") || code.contains("e2@"));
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
    has_loop(chart)
        || !chart.takes_text(part)
        || has_name_of_arrow
        || NOT_EVERYWHERE.iter().any(|odd| text.contains(odd))
        || odd_lines.any(|odd| {
            let is_setting = |line: &str| line.trim_start().starts_with(odd);
            line.contains(odd) || others().any(|line| line.contains(odd) && !is_setting(line))
        })
        || code.lines().any(is_odd)
}

/// Gives a part of the chart a text, and checks what comes out. `None` if nothing is changed.
fn act(code: &str, (pick, new): &(Index, String)) -> Result<Option<Vec<CodeChange>>, String> {
    let Ok(chart) = read(code, &LIMITS) else {
        return Ok(None);
    };
    let parts: Vec<_> = chart.parts().collect();
    if parts.is_empty() {
        return Ok(None);
    }
    let part = *pick.get(&parts);
    let action = Action::Text(part, new.clone());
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
    if has_loop(&chart) {
        return Err("an edit beside an arrow to itself".to_owned());
    }
    let mut wanted = drawn(&chart, Some((part, &trimmed(new))));
    let mut made = drawn(&changed.chart, None);
    if is_shared(&chart, part) {
        // A box that is there for an empty subgraph can come at another place.
        wanted.sort();
        made.sort();
    }
    if made != wanted {
        return Err(format!("{made:?} for {wanted:?}"));
    }
    let after = applied(code, &changed.changes);
    if !is_shared(&chart, part) {
        check_line(code, &after, changed.chart.place(part))?;
    }
    Ok(Some(changed.changes))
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

/// Texts around a `\`, and where they can stand.
const BESIDE_BACKSLASH: [&str; 19] = [
    "\\", "\\", "\\", "\\", "a", "n", "N", "1", ".", "*", "-", " ", "日", "#92;", "<br>", "&lt;",
    "<b>", "\u{a0}", "\t",
];
const PLACES: [&str; 10] = [
    "A[_]",
    "A[\"_\"]",
    "A(_)",
    "A[/_/]",
    "A[/\"_\"\\]",
    "A>_]",
    "A[\"`_`\"]",
    "B -->|_| C",
    "B -->|\"_\"| C",
    "B -- _ --> C",
];

/// How many `\` in the text `code` are before a letter, a digit or a space, where each Mermaid shows them.
fn safe_backslashes(code: &str) -> usize {
    let is_safe = |sign: char| {
        !sign.is_ascii() && sign != '\u{a0}'
            || matches!(sign, ' ' | '\t')
            || sign.is_ascii_alphanumeric()
    };
    let places = code.match_indices('\\');
    let behind = places.filter_map(|(at, _)| code[at + 1..].chars().next());
    let behind = behind.filter(|&sign| is_safe(sign) && !matches!(sign, 'n' | 'N'));
    behind.count()
}

/// Puts a `z` into the text of `code` at `pick`. Nothing else changes but a `\` before a sign, which can be `#92;` then.
fn put_letter(code: &str, pick: Index) -> Result<(), String> {
    // With a line break in the text, `#92;n` is one for Mermaid too, and is always written anew.
    let is_misread = code.contains("#92;n");
    let Some(chart) = read(code, &LIMITS).ok().filter(|_| !is_misread) else {
        return Ok(());
    };
    let part = match chart.boxes() {
        [own] if own.shape != Shape::Loose => ChartPart::Box(0),
        [_, _] if chart.arrows().len() == 1 => ChartPart::Arrow(0),
        _ => return Ok(()),
    };
    let old = text_of(&chart, part);
    // A line break at the end does not show.
    let old = old.trim_end();
    let ends = old.char_indices().map(|(at, _)| at).chain([old.len()]);
    // A `<b>` with a letter in it is no tag any more.
    let is_in_tag = |at: usize| {
        let tags = old
            .match_indices("<b>")
            .map(|(start, tag)| start + 1..start + tag.len());
        tags.into_iter().any(|tag| tag.contains(&at))
    };
    let ends = ends.filter(|&at| !is_in_tag(at));
    let (before, behind) = old.split_at(*pick.get(&ends.collect::<Vec<_>>()));
    let text = format!("{before}z{behind}");
    let changed = change(code, &chart, &Action::Text(part, text.clone()), &LIMITS)
        .map_err(|why| format!("{why:?} for {text:?} in {code:?}"))?;
    let after = applied(code, &changed.changes);
    let plain = |code: &str| {
        let code = code.replace("#92;#8203;", "\\").replace("#92;", "\\");
        // New quotes take the place of the blanks before them.
        code.replace(['"', ' ', '\t', '\u{a0}'], "")
    };
    let (own, new) = (plain(code), plain(&after));
    let is_only = |(at, _)| own == format!("{}{}", &new[..at], &new[at + 1..]);
    let count = |code: &str, chart: &Chart| {
        let ByteRange { start, end } = chart.place(part);
        // Before the end it depends on the tags of the text.
        safe_backslashes(
            code[start as usize..end as usize].trim_end_matches(['"', '`', ' ', '\t', '\u{a0}']),
        )
    };
    let is_kept = count(&after, &changed.chart) >= count(code, &chart);
    if old.is_empty() || is_kept && new.match_indices('z').any(is_only) {
        Ok(())
    } else {
        Err(format!("{after:?} for {text:?} in {code:?}"))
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
        let made = check(&text, &actions, act);
        prop_assert!(made.is_ok(), "{}", made.unwrap_err());
    }

    #[test]
    fn a_letter_beside_a_backslash(
        place in select(&PLACES[..]),
        text in prop::collection::vec(select(&BESIDE_BACKSLASH[..]), 1..8),
        pick in any::<Index>(),
    ) {
        let made = put_letter(&format!("graph TD\n{}", place.replace('_', &text.concat())), pick);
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
            let mut wanted = drawn(&chart, Some((part, &trimmed(&new))));
            let mut made = drawn(&changed.chart, None);
            if is_shared(&chart, part) {
                wanted.sort();
                made.sort();
            }
            prop_assert_eq!(made, wanted);
        }
    }
}
