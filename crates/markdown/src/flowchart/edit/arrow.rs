//! Changes at an arrow: its text and its kind. One that shares its link gets a statement of its own for them.

use nagira_core::ByteRange;

use super::cut::with_own_link;
use super::delete::{changes, has_unclear_name};
use super::faults::with_single_quotes;
use super::numbers::are_uncertain;
use super::text::{is_blank, is_quoted, written};
use super::wanted::Meaning;
use super::{CodeChange, Link, Made, Plan, Refused, between_marks, line_break, old_at, slice};
use crate::flowchart::label::{Site, shown};
use crate::flowchart::statement::{LinkText, run_length};
use crate::flowchart::{Arrow, ArrowKind, Chart, ChartPart, Head, Line};

/// How the arrow `number` gets the kind `kind`. `None` if it has it already.
pub(super) fn plan<'a>(
    code: &str,
    chart: &'a Chart,
    number: u32,
    kind: ArrowKind,
    before: Meaning<'a>,
) -> Result<Option<Plan<'a>>, Refused> {
    let own = chart.arrows.get(number as usize);
    let own = own.ok_or(Refused::Unwritable)?;
    if own.kind == kind {
        return Ok(None);
    }
    let ways = with_kind(code, chart, own, kind).ok_or(Refused::Unwritable)?;
    Ok(Some(Plan {
        ways: for_one(code, chart, own, ways)?,
        wanted: before.with_kind(number, kind),
        made: Made::Part(ChartPart::Arrow(number)),
    }))
}

/// `ways` to change the link of `own`, for this arrow alone. If others share the link, its statement becomes several, and
/// this one has a link of its own there. The order of the arrows stays.
pub(super) fn for_one(
    code: &str,
    chart: &Chart,
    own: &Arrow,
    ways: Vec<Vec<CodeChange>>,
) -> Result<Vec<Vec<CodeChange>>, Refused> {
    let mut arrows = chart.arrows.iter();
    if arrows.all(|other| other.link != own.link || other.members == own.members) {
        return Ok(ways);
    }
    if has_unclear_name(code, chart) {
        return Err(Refused::Unwritable);
    }
    if are_uncertain(chart) {
        return Err(Refused::Counted);
    }
    let stays = ways
        .iter()
        .filter_map(|way| with_own_link(code, chart, own, way));
    Ok(stays
        .map(|stays| changes(code, chart, &stays, None))
        .collect())
}

/// The ways to write the text of an arrow, with those that share its link.
pub(super) fn with_text(
    code: &str,
    chart: &Chart,
    own: &Arrow,
    text: &str,
) -> Option<Vec<Vec<CodeChange>>> {
    let link = chart.link(own.link)?;
    if text.is_empty() {
        return Some(vec![without_text(code, link)]);
    }
    let has_text = own.text.is_some();
    let range = if has_text {
        Some(own.place)
    } else {
        link.bars.map(|bars| bars.text)
    };
    let is_inner = has_text && link.inner.is_some_and(|inner| inner.text == own.place);
    let site = if is_inner { Site::Link } else { Site::Marks };
    let mut old = range.map(|range| old_at(code, range)).unwrap_or_default();
    // Mermaid reads the dashes with the blank before them. A letter that would be a head gets one from `apart`.
    old.is_apart |= is_inner
        && (code[..link.marks.start as usize].ends_with(is_blank)
            || text.starts_with(HEADS) && !old.source.starts_with('`'));
    let texts = written(text, old, site, line_break(old.source, code));
    let way = |text: String| match range {
        Some(range) if is_inner => CodeChange {
            range,
            text: apart(code, range, &text),
        },
        Some(range) => between_marks(code, range, text),
        None => CodeChange {
            range: spare_blanks(code, link.marks.end),
            text: format!("|{text}|"),
        },
    };
    Some(texts.into_iter().map(|text| vec![way(text)]).collect())
}

/// The blanks from `start` on without the last one. Mermaid 11 refuses more than one behind the text of an arrow.
fn spare_blanks(code: &str, start: u32) -> ByteRange {
    let behind = &code[start as usize..];
    let is_spare = |sign: char| is_blank(sign) && !matches!(sign, '\n' | '\r');
    let blanks = &behind[..behind.len() - behind.trim_start_matches(is_spare).len()];
    let last = blanks.char_indices().next_back().map_or(0, |(at, _)| at);
    ByteRange::new(start, start + last as u32)
}

/// The letters that are a head of an arrow beside its dashes.
const HEADS: [char; 2] = ['o', 'x'];

/// `text`, which comes in place of `range` within an arrow, with a blank where it begins or ends with a letter that would
/// be a head of the arrow for Mermaid.
fn apart(code: &str, range: ByteRange, text: &str) -> String {
    let is_blank = char::is_whitespace;
    let is_before = text.starts_with(HEADS) && !code[..range.start as usize].ends_with(is_blank);
    let is_behind = text.ends_with(HEADS) && !code[range.end as usize..].starts_with(is_blank);
    let blank = |is_there| if is_there { " " } else { "" };
    [blank(is_before), text, blank(is_behind)].concat()
}

/// Takes the texts of an arrow away with their marks.
fn without_text(code: &str, link: &Link) -> Vec<CodeChange> {
    let mut changes = Vec::new();
    if let Some(inner) = link.inner {
        // `-- text -->` keeps its end, and `-. text .->` its first dash too.
        let is_dotted = slice(code, inner.marks) == "-.";
        let end = inner.text.end as usize;
        let blanks = code[end..].len() - code[end..].trim_start().len();
        let start = inner.marks.start + u32::from(is_dotted);
        changes.push(CodeChange {
            range: ByteRange::new(start, (end + blanks) as u32),
            text: String::new(),
        });
    }
    if let Some(bars) = link.bars {
        // The next name must not touch a head that is a letter, nor give the arrow one.
        let behind = &code[bars.marks.end as usize..];
        let is_close = match link.kind.end {
            Head::Arrow => false,
            Head::Round | Head::Cross => !behind.starts_with(char::is_whitespace),
            Head::None => behind.starts_with(['o', 'x']),
        };
        changes.push(CodeChange {
            range: ByteRange::new(link.marks.end, bars.marks.end),
            text: if is_close { " " } else { "" }.to_owned(),
        });
    }
    changes
}

/// The ways to draw the arrow `own` as `kind`, with those that share its link. `None` if Mermaid has no such arrow.
fn with_kind(
    code: &str,
    chart: &Chart,
    own: &Arrow,
    kind: ArrowKind,
) -> Option<Vec<Vec<CodeChange>>> {
    let link = chart.link(own.link)?;
    // Mermaid knows a head at the start only with the same one at the end. Others can be there already.
    let is_known = kind.start == Head::None || kind.start == kind.end;
    let is_there = (kind.start, kind.end) == (link.kind.start, link.kind.end);
    if kind.line == Line::Unseen || !is_known && !is_there {
        return None;
    }
    let ByteRange { start, end } = link.marks;
    let [head, tail] = heads(code, link, kind);
    let put = |start, end, text| CodeChange {
        range: ByteRange::new(start, end),
        text,
    };
    let Some(inner) = link.inner else {
        let dash = if kind.line == Line::Dotted { "-" } else { "" };
        let run = run(slice(code, link.marks), link.kind, kind);
        return Some(vec![vec![put(
            start,
            end,
            format!("{head}{dash}{run}{tail}"),
        )]]);
    };
    let opener = match kind.line {
        Line::Dotted => "-.",
        Line::Thick => "==",
        Line::Solid | Line::Unseen => "--",
    };
    let closer = slice(code, ByteRange::new(inner.text.end, end)).trim_start();
    let run = run(closer, link.kind, kind);
    let around = |text: Option<String>| {
        let opener = put(start, inner.marks.end, format!("{head}{opener}"));
        let text = text.map(|text| put(inner.text.start, inner.text.end, text));
        let closer = put(end - closer.len() as u32, end, format!("{run}{tail}"));
        let all = [Some(opener), text, Some(closer)];
        all.into_iter().flatten().collect()
    };
    let old = slice(code, inner.text);
    // The engine takes the first dots of a long one for a part of a text before them.
    if kind.line == Line::Dotted && run.starts_with("..") && link.bars.is_none() {
        let arrow = format!("{head}-{run}{}", tail.trim_end());
        return Some(with_text_behind(code, link, inner, &arrow));
    }
    let single = with_single_quotes(old);
    // Mermaid reads what is behind the second quote mark as a text without quotes. Those in a tag do not count.
    let is_whole = is_quoted(old) && single.matches('"').count() == 2;
    if kind.line == link.kind.line || is_whole {
        return Some(vec![around(None)]);
    }
    // A tag with `="a"` cannot be in quotes. A single `=` ends only a thick arrow, and a `<` behind a blank is no head.
    let is_apart = code[..inner.text.start as usize].ends_with(is_blank);
    let rest = single.strip_prefix('<').filter(|_| is_apart);
    let rest = rest.unwrap_or(&single).replace('=', "");
    let is_tag = kind.line != Line::Thick && single != old && fits(&rest);
    if is_tag || fits(old) {
        let text = apart(code, inner.text, old);
        return Some(vec![around((text != old).then_some(text))]);
    }
    let text = shown(old, Site::Marks);
    let old = old_at(code, inner.text);
    let line_break = line_break(old.source, code);
    let texts = written(text.trim_end(), old, Site::Link, line_break);
    let quoted = texts.into_iter().filter(|text| is_quoted(text));
    Some(quoted.map(|text| around(Some(text))).collect())
}

/// The ways to write `arrow` in place of `link`, with its `inner` text behind it.
fn with_text_behind(code: &str, link: &Link, inner: LinkText, arrow: &str) -> Vec<Vec<CodeChange>> {
    let old = old_at(code, inner.text);
    let texts = if old.is_quoted {
        vec![old.source.to_owned()]
    } else {
        let text = shown(old.source, Site::Marks);
        let line_break = line_break(old.source, code);
        written(text.trim_end(), old, Site::Marks, line_break)
    };
    // Between bars Mermaid takes these for the name of an arrow or for an arrow, and within one it does not.
    let needs_quotes = old.source.contains('@') || old.source.contains("~~~");
    let texts = texts
        .into_iter()
        .filter(|text| !needs_quotes || is_quoted(text));
    let end = spare_blanks(code, link.marks.end).end;
    let way = |text| CodeChange {
        range: ByteRange::new(link.marks.start, end),
        text: format!("{arrow}|{text}|"),
    };
    texts.map(|text| vec![way(text)]).collect()
}

/// The heads of `link` once it is of this `kind`, with a blank where a letter would touch another one.
fn heads(code: &str, link: &Link, kind: ArrowKind) -> [String; 2] {
    let sign = |head, arrow| match head {
        Head::None => "",
        Head::Arrow => arrow,
        Head::Round => "o",
        Head::Cross => "x",
    };
    let is_letter = |head| matches!(head, Head::Round | Head::Cross);
    let before = &code[..link.marks.start as usize];
    let is_apart = before.ends_with(|sign: char| sign.is_whitespace() || sign == '@');
    let first = if is_letter(kind.start) && !is_apart {
        " "
    } else {
        ""
    };
    let behind = &code[link.marks.end as usize..];
    let is_apart = behind.starts_with(|sign: char| sign.is_whitespace() || sign == '|');
    let is_close =
        is_letter(kind.end) && !is_apart || kind.end == Head::None && behind.starts_with(HEADS);
    let last = if is_close { " " } else { "" };
    [
        format!("{first}{}", sign(kind.start, "<")),
        format!("{}{last}", sign(kind.end, ">")),
    ]
}

/// The signs of an arrow before its last head once it is of the kind `new`, as long as in `marks`. The first `-` of a
/// dotted one is not there.
fn run(marks: &str, old: ArrowKind, new: ArrowKind) -> String {
    let old_run = marks.trim_matches(['<', '>', 'o', 'x']);
    let length = run_length(old_run, old.line, old.end).max(1);
    let length_with_end = length + if new.end == Head::None { 2 } else { 1 };
    match new.line {
        Line::Dotted => format!("{}-", ".".repeat(length)),
        Line::Thick => "=".repeat(length_with_end),
        Line::Solid | Line::Unseen => "-".repeat(length_with_end),
    }
}

/// Whether `text` within an arrow means the same without quotes for each kind of line. Each sign and each two were tried at
/// both ends and in the middle, in Mermaid 10.9.8, 11.12.2 and 12.2.0.
fn fits(text: &str) -> bool {
    !text.contains(['.', '=', '"'])
        && !text.contains("--")
        && !text.starts_with(['-', '<', '>'])
        && !text.ends_with(['-', '<'])
}
