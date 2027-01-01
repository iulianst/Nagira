//! What assistive tools are told of a flowchart and of its parts.

use nagira_i18n::{Localizer, Message};
use nagira_markdown::flowchart::{Chart, ChartPart, End};

use crate::diagrams::end_name;

/// How many boxes and arrows a flowchart has.
pub(in crate::page) fn chart_name(chart: &Chart, localizer: &Localizer) -> String {
    let boxes = chart.boxes().len();
    let counts = [("boxes", boxes), ("arrows", chart.parts().count() - boxes)];
    localizer.text_with_counts(Message::FlowchartName, &[], &counts)
}

/// The name and the description of a part: for a box its text, its place among the boxes and where its arrows go, and for
/// an arrow its ends. `None` if the chart, which has the code `code`, has no such part.
pub(in crate::page) fn part_name(
    code: &str,
    chart: &Chart,
    part: ChartPart,
    localizer: &Localizer,
) -> Option<[String; 2]> {
    let number = match part {
        ChartPart::Box(number) => number,
        ChartPart::Arrow(number) => {
            let arrow = chart.arrows().get(number as usize)?;
            let [from, to] = [arrow.from, arrow.to].map(|end| end_text(code, chart, end));
            let args = [("from", &*from?), ("to", &*to?)];
            return Some([
                localizer.text_with(Message::ArrowName, &args),
                String::new(),
            ]);
        }
    };
    let name = end_text(code, chart, End::Box(number))?;
    let goes_to = chart.parts().filter_map(|other| match other {
        ChartPart::Arrow(other) => {
            let arrow = &chart.arrows()[other as usize];
            (arrow.from == End::Box(number)).then(|| end_text(code, chart, arrow.to))?
        }
        ChartPart::Box(_) => None,
    });
    let goes_to: Vec<_> = goes_to.collect();
    let counts = [
        ("number", number as usize + 1),
        ("count", chart.boxes().len()),
    ];
    let mut description = localizer.text_with_counts(Message::BoxPlace, &[], &counts);
    if !goes_to.is_empty() {
        let names = goes_to.join(", ");
        description.push(' ');
        description += &localizer.text_with_counts(
            Message::ArrowsTo,
            &[("names", &names)],
            &[("count", goes_to.len())],
        );
    }
    let name = localizer.text_with(Message::BoxName, &[("name", &name)]);
    Some([name, description])
}

/// The text at an end of an arrow, in one line. A box or a subgraph without a text has its name in the code.
pub(super) fn end_text(code: &str, chart: &Chart, end: End) -> Option<String> {
    let text = match end {
        End::Box(number) => chart.boxes().get(number as usize)?.text.clone(),
        End::Subgraph(number) => chart.subgraphs().get(number as usize)?.text(code),
    };
    let words: Vec<_> = text.split_whitespace().collect();
    if words.is_empty() {
        return end_name(chart, end).map(String::from);
    }
    Some(words.join(" "))
}
