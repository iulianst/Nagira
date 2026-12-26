//! Each byte range of a chart is the text that it names, for random charts too.

use nagira_core::ByteRange;
use proptest::prelude::*;

use super::{LIMITS, name, parts_of, slice};
use crate::flowchart::label::{Site, shown};
use crate::flowchart::statement::{Kind, Link, Marks, Mention};
use crate::flowchart::{Chart, ChartPart, MentionAt, Shape, read};

#[path = "../../../tests/common/charts.rs"]
mod charts;

use charts::{changed_charts, charts};

/// Checks that `parts` are in order within `whole`, and gives what is between them.
#[track_caller]
fn gaps(code: &str, whole: ByteRange, parts: &[ByteRange]) -> String {
    let mut at = whole.start;
    let mut gaps = String::new();
    for part in parts {
        assert!(
            at <= part.start && part.start <= part.end,
            "{parts:?} in {code:?}"
        );
        gaps += slice(code, ByteRange::new(at, part.start));
        at = part.end;
    }
    assert!(at <= whole.end, "{parts:?} in {code:?}");
    gaps + slice(code, ByteRange::new(at, whole.end))
}

fn check_marks(code: &str, own: &Marks) {
    let all = slice(code, own.range);
    if let Some((open, close)) = own.shape.marks() {
        let inner = all
            .strip_prefix(open)
            .and_then(|all| all.strip_suffix(close));
        let text = own.text.map(|text| slice(code, text));
        assert_eq!(inner.map(str::trim), text, "{code:?}");
        return;
    }
    let mut parts: Vec<_> = own.text.into_iter().chain(own.shape_name).collect();
    parts.sort_by_key(|part| part.start);
    let gaps = gaps(code, own.range, &parts);
    if let Shape::Named(name) = &own.shape {
        assert!(gaps.starts_with("@{") && gaps.ends_with('}'), "{code:?}");
        let written = own.shape_name.map_or("", |name| slice(code, name));
        assert_eq!(written.trim_matches('"').to_ascii_lowercase(), *name);
    }
}

fn check_mention(code: &str, own: &Mention) {
    let marks = own.marks.as_ref().map(|marks| marks.range);
    let parts: Vec<_> = [Some(own.name), marks, own.class]
        .into_iter()
        .flatten()
        .collect();
    let between = if own.class.is_some() { ":::" } else { "" };
    assert_eq!(gaps(code, own.range, &parts), between, "{code:?}");
    if let Some(marks) = &own.marks {
        check_marks(code, marks);
    }
}

fn check_link(code: &str, own: &Link) {
    let bars = own.bars.map(|bars| bars.marks);
    let parts: Vec<_> = [own.name, Some(own.marks), bars]
        .into_iter()
        .flatten()
        .collect();
    let between = if own.name.is_some() { "@" } else { "" };
    assert_eq!(gaps(code, own.range, &parts).trim(), between, "{code:?}");
    if let Some(inner) = own.inner {
        let marks = gaps(code, own.marks, &[inner.marks, inner.text]);
        assert!(["--", "==", "-."].contains(&slice(code, inner.marks)));
        assert!(
            marks.chars().all(|c| "<ox-=.~> \t\u{a0}".contains(c)),
            "{marks:?} in {code:?}"
        );
    }
    if let Some(bars) = own.bars {
        let around = gaps(code, bars.marks, &[bars.text]);
        assert_eq!(around.split_whitespace().collect::<String>(), "||");
    }
}

/// Checks each range of the chart against the code.
fn check_ranges(code: &str, chart: &Chart) {
    let ranges: Vec<_> = chart.statements.iter().map(|own| own.range).collect();
    gaps(code, ByteRange::new(0, code.len() as u32), &ranges);
    for own in &chart.statements {
        let text = slice(code, own.range);
        assert!(!text.is_empty() && text.trim() == text && !text.contains(['\r', '\n']));
        match &own.kind {
            Kind::Chain { groups, links } => {
                assert_eq!(groups.len(), links.len() + 1);
                let mut parts: Vec<_> = links.iter().map(|link| link.range).collect();
                parts.extend(groups.iter().flatten().map(|mention| mention.range));
                parts.sort_by_key(|part| part.start);
                let ands = gaps(code, own.range, &parts);
                let ands = ands.split_whitespace().collect::<String>();
                assert_eq!(ands.len(), groups.iter().map(|group| group.len() - 1).sum());
                for own in groups.iter().flatten() {
                    check_mention(code, own);
                }
                for own in links {
                    check_link(code, own);
                }
            }
            Kind::Names(names) => {
                gaps(code, own.range, names);
            }
            Kind::LinkStyle(numbers) => {
                let ranges: Vec<_> = numbers.iter().map(|number| number.0).collect();
                gaps(code, own.range, &ranges);
                assert!(
                    numbers
                        .iter()
                        .all(|(at, n)| slice(code, *at).parse() == Ok(*n))
                );
            }
            Kind::Subgraph { name, title } => {
                // Without brackets, the name is the title too.
                let name = name.filter(|name| name != title);
                let parts: Vec<_> = name.into_iter().chain([*title]).collect();
                gaps(code, own.range, &parts);
            }
            Kind::LinkSettings(name) => assert!(text.starts_with(slice(code, *name))),
            Kind::Direction(word, _) => assert!(text.ends_with(slice(code, *word))),
            Kind::End => assert_eq!(text, "end"),
            Kind::Other | Kind::Unknown => {}
        }
    }
}

/// Where the text of the box named at `at` is.
fn site_of(chart: &Chart, at: MentionAt) -> Site {
    let Kind::Chain { groups, .. } = &chart.statements[at.statement as usize].kind else {
        panic!("a box is in a chain");
    };
    let marks = &groups[at.group as usize][at.member as usize].marks;
    marks.as_ref().expect("the marks of a text").shape.site()
}

/// Checks what the parts of the chart say of themselves.
fn check_parts(code: &str, chart: &Chart) {
    for (number, own) in (0..).zip(chart.boxes()) {
        assert_eq!(slice(code, own.name_at), own.name);
        let place = slice(code, chart.place(ChartPart::Box(number)));
        match own.text_at {
            Some((at, _)) => assert_eq!(shown(place, site_of(chart, at)), own.text),
            None => assert!(place == own.name && own.text == own.name),
        }
        for at in &own.mentions {
            let Kind::Chain { groups, .. } = &chart.statements[at.statement as usize].kind else {
                panic!("a box is in a chain");
            };
            let mention = &groups[at.group as usize][at.member as usize];
            assert_eq!(slice(code, mention.name), own.name);
        }
    }
    for (number, own) in (0..).zip(chart.arrows()) {
        let place = slice(code, chart.place(ChartPart::Arrow(number)));
        match &own.text {
            Some(text) => assert_eq!(shown(place, Site::Marks), *text),
            None => assert!(place.len() >= 2, "{place:?}"),
        }
        let Kind::Chain { groups, .. } = &chart.statements[own.link.statement as usize].kind else {
            panic!("an arrow is in a chain");
        };
        for ((end, member), group) in [own.from, own.to].into_iter().zip(own.members).zip(0..) {
            let mention = &groups[own.link.link as usize + group][member as usize];
            assert_eq!(slice(code, mention.name), name(chart, end));
        }
    }
    for own in chart.subgraphs() {
        let start = &chart.statements[own.start as usize];
        assert!(matches!(start.kind, Kind::Subgraph { .. }) && start.subgraph == own.parent);
        let end = own.end.map(|end| &chart.statements[end as usize]);
        assert!(end.is_none_or(|end| end.kind == Kind::End && end.subgraph == own.parent));
    }
}

proptest! {
    #[test]
    fn the_ranges_cover_the_code(code in charts(false)) {
        // A box can have the text `"C:\\dir"`, which nothing is wrong with, so each chart reads.
        let chart = read(&code, &LIMITS);
        prop_assert!(chart.is_ok(), "{chart:?}");
        let chart = chart.expect("it was asked");
        prop_assert_eq!(chart.unknown_lines(), []);
        check_ranges(&code, &chart);
        check_parts(&code, &chart);
    }

    #[test]
    fn reading_never_panics(code in prop_oneof![charts(true), changed_charts(), any::<String>()]) {
        if let Ok(chart) = read(&code, &LIMITS) {
            check_ranges(&code, &chart);
            check_parts(&code, &chart);
        }
    }

    /// The kind of line break changes no more than the places.
    #[test]
    fn line_breaks_are_all_the_same(code in changed_charts()) {
        let code = code.replace("\r\n", "\n").replace('\r', "\n");
        let told = |ending: &str| {
            let code = code.replace('\n', ending);
            read(&code, &LIMITS).map(|_| parts_of(&code))
        };
        prop_assert_eq!(told("\n"), told("\r\n"));
        prop_assert_eq!(told("\n"), told("\r"));
    }
}
