//! The `\` in a text, which the engine leaves out or shows as `#92;`. It gets a copy of the code with a sign that it
//! keeps in place of each one, and the drawing gets the `\` back.

use std::iter::repeat_n;

use nagira_markdown::flowchart::{Chart, read};

use super::LIMITS;

/// Stands for a `\`. The first sign is about as wide, does not mean anything to the engine, and a line does not break at
/// it, as at a `\`. The second is not seen and has no width. No line breaks between the two, and no text has them in
/// this order.
pub(super) const STAND_IN: &str = "\u{2020}\u{2060}";

/// The types whose texts in quotes lose a `\`. In others it stays, and a name can be in quotes in one place and
/// without them in another.
const QUOTING_TYPES: [&str; 4] = ["graph", "flowchart", "block", "block-beta"];

/// The types that the reader takes.
const FLOWCHARTS: [&str; 2] = ["graph", "flowchart"];

/// A copy of `source` that has [`STAND_IN`] for each `\` that would not be drawn, with the same lines. `None` if there
/// is none, or if the code has [`STAND_IN`] itself.
pub(super) fn hide(source: &str) -> Option<String> {
    if source.contains(STAND_IN) || !(source.contains('\\') || source.contains("#92;")) {
        return None;
    }
    let own_type = type_of(source);
    let chart = FLOWCHARTS
        .contains(&own_type)
        .then(|| read(source, &LIMITS));
    let copy = if let Some(Ok(chart)) = chart {
        without_backslashes_in_texts(source, &chart)
    } else if QUOTING_TYPES.contains(&own_type) {
        let lines: Vec<String> = split_directives(source)
            .map(|(directive, text)| directive.to_owned() + &without_backslashes(text))
            .collect();
        lines.join("\n")
    } else {
        source.to_owned()
    };
    let copy = copy
        .replace("#92;#8203;", STAND_IN)
        .replace("#92;", STAND_IN);
    (copy != source).then_some(copy)
}

/// Puts each `\` back into what the engine made of the copy.
pub(super) fn show(text: &str) -> String {
    text.replace(STAND_IN, "\\")
}

/// `source` with [`STAND_IN`] for the `\` in the texts of `chart`: for each one in quotes, and for that of a `\n` in a text
/// with a formula and without quotes. Where a text ends that has quotes in it, only the reader knows.
fn without_backslashes_in_texts(source: &str, chart: &Chart) -> String {
    let titles = chart.subgraphs().iter().map(|own| own.title);
    let parts = chart.parts().map(|part| chart.place(part));
    let mut places: Vec<_> = parts.chain(titles).collect();
    // The arrows of a list have the same text.
    places.sort_unstable_by_key(|place| place.start);
    places.dedup();
    let mut copy = String::with_capacity(source.len());
    let mut from = 0;
    for place in places {
        let text = &source[place.start as usize..place.end as usize];
        // The place of a title has the blanks around it.
        let start = place.start as usize + text.len() - text.trim_start().len();
        let text = text.trim();
        let quoted = text
            .strip_prefix('"')
            .and_then(|text| text.strip_suffix('"'));
        if quoted.is_none() && !has_formula(text) {
            continue;
        }
        copy.push_str(&source[from..start]);
        if let Some(text) = quoted {
            copy.push('"');
            push_quoted(&mut copy, text, is_label(&source[..start]));
            copy.push('"');
        } else {
            copy.push_str(&text.replace("\\n", &format!("{STAND_IN}n")));
        }
        from = start + text.len();
    }
    copy + &source[from..]
}

/// Whether `before` ends with `label:`, whose text is YAML for Mermaid. There two `\` are one and `\n` is a line break
/// before all else.
fn is_label(before: &str) -> bool {
    let name = before.trim_end().strip_suffix(':');
    name.is_some_and(|name| name.trim_end().ends_with("label"))
}

/// Whether Mermaid reads a part of `text` as TeX, where `\n` is the start of a word such as `\neq`.
fn has_formula(text: &str) -> bool {
    text.matches("$$").nth(1).is_some()
}

/// The lines of `source`, each as what of it is in a directive, and the rest behind that.
fn split_directives(source: &str) -> impl Iterator<Item = (&str, &str)> {
    const END: &str = "}%%";
    let mut is_in_directive = false;
    source.split('\n').map(move |line| {
        if !is_in_directive && !line.trim_start().starts_with("%%{") {
            return ("", line);
        }
        let end = line.find(END).map(|at| at + END.len());
        is_in_directive = end.is_none();
        line.split_at(end.unwrap_or(line.len()))
    })
}

/// The first word of `source` behind comments, directives and front matter, as the engine finds it.
fn type_of(source: &str) -> &str {
    let mut texts = split_directives(source)
        .map(|(_, text)| text.trim())
        .filter(|text| !text.is_empty() && !text.starts_with("%%"));
    let first = texts.next();
    let header = if first == Some("---") {
        texts.find(|text| *text == "---");
        texts.next()
    } else {
        first
    };
    let mut words = header
        .unwrap_or_default()
        .split(|c: char| c.is_whitespace() || c == ';');
    words.next().unwrap_or_default()
}

/// `line` with [`STAND_IN`] for each `\` in quotes. The engine keeps those in quotes without an end.
fn without_backslashes(line: &str) -> String {
    let mut copy = String::with_capacity(line.len());
    let mut rest = line;
    while let Some((before, text, after)) = first_quotes(rest) {
        copy.push_str(before);
        let is_label = is_label(before.strip_suffix('"').unwrap_or(before));
        push_quoted(&mut copy, text, is_label);
        copy.push('"');
        rest = after;
    }
    copy + rest
}

/// Adds the `text` of a pair of quotes, which is that of a [label](is_label) or not.
fn push_quoted(copy: &mut String, text: &str, is_label: bool) {
    let has_formula = has_formula(text);
    // Whether so many `\` before an `n` end with a line break.
    let breaks_line = |count: usize| !has_formula || is_label && count % 2 == 1;
    let mut rest = text;
    while let Some((before, from)) = rest.find('\\').map(|at| rest.split_at(at)) {
        let after = from.trim_start_matches('\\');
        let count = from.len() - after.len();
        copy.push_str(before);
        // The last one of an odd number makes the quote mark a sign of the text, or the `n` a line break.
        let (stand_ins, last, after) = if after.starts_with('"') && count % 2 == 1 {
            (count - 1, "\\", after)
        } else if let Some(after) = after.strip_prefix('n').filter(|_| breaks_line(count)) {
            (count - 1, "<br>", after)
        } else {
            (count, "", after)
        };
        copy.extend(repeat_n(STAND_IN, stand_ins));
        copy.push_str(last);
        rest = after;
    }
    copy.push_str(rest);
}

/// `line` up to its first `"` and with it, the text in these quotes, and the rest behind the other `"`.
fn first_quotes(line: &str) -> Option<(&str, &str, &str)> {
    let start = line.find('"')? + 1;
    let mut is_escaped = false;
    let len = line[start..].find(|sign| {
        let is_end = sign == '"' && !is_escaped;
        is_escaped = sign == '\\' && !is_escaped;
        is_end
    })?;
    let (before, rest) = line.split_at(start);
    Some((before, &rest[..len], &rest[len + 1..]))
}
