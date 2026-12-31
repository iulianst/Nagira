//! The parts of the old text, and which of them stay in the new one.

use super::{begins_code, begins_name, begins_tag, formula_len};
use crate::flowchart::label::{Site, is_plain_blank, push_backslashes, push_sign, signs_of};

/// How a text is read.
#[derive(Clone, Copy)]
pub(super) struct Reading {
    pub(super) is_quoted: bool,
    pub(super) site: Site,
    pub(super) has_formula: bool,
}

impl Reading {
    /// The parts of `text`: single signs, codes, line breaks, tags and formulas.
    pub(super) fn signs(self, text: &str) -> Vec<Sign<'_>> {
        let mut all = Vec::new();
        let mut at = 0;
        while at < text.len() {
            for (len, shown) in self.first(&text[at..]) {
                let source = &text[at..at + len];
                all.push(Sign { at, source, shown });
                at += len;
            }
        }
        all
    }

    /// The first parts of `text`, which are several for some `\`. How long each is, and what it shows.
    fn first(self, text: &str) -> Vec<(usize, String)> {
        let Some(first) = text.chars().next() else {
            return Vec::new();
        };
        let breaks_line = |count| self.site.breaks_line(count, self.has_formula);
        let mut shown = String::new();
        match first {
            '\\' => {
                let behind = push_backslashes(&mut shown, text, self.is_quoted, breaks_line);
                let len = text.len() - behind.len();
                let alone = shown.trim_end_matches('\n').len();
                let mut all = vec![(1, "\\".to_owned()); alone];
                if shown.len() > alone {
                    all.push((len - alone, "\n".to_owned()));
                } else if len > alone {
                    // It only makes the quote mark behind it a sign of the text.
                    all.push((2, "\"".to_owned()));
                }
                return all;
            }
            '#' | '&' | '<' | '$' => {
                let known = text.len() - push_sign(&mut shown, text).len();
                let whole = match first {
                    '$' => formula_len(text).filter(|_| self.has_formula),
                    _ => foreign_len(text),
                };
                if known == 1
                    && let Some(len) = whole
                {
                    let inner = signs_of(&text[1..len], self.is_quoted, breaks_line);
                    // One with a line break in it is not kept whole.
                    if !inner.contains('\n') {
                        return vec![(len, shown + &inner)];
                    }
                }
                return vec![(known, shown)];
            }
            _ => shown.push(first),
        }
        vec![(first.len_utf8(), shown)]
    }
}

/// A part of an old text, which stays or goes as a whole.
#[derive(Clone, Debug)]
pub(super) struct Sign<'a> {
    /// Where it is in the text.
    pub(super) at: usize,
    pub(super) source: &'a str,
    pub(super) shown: String,
}

impl Sign<'_> {
    fn is_blank(&self) -> bool {
        self.shown.trim().is_empty()
    }

    /// Whether nobody sees it beside a line break. A no-break space shows there, but not at the ends of the text.
    fn is_plain_blank(&self) -> bool {
        self.shown.chars().all(is_plain_blank)
    }

    /// Whether a tag, a comment or a line break is kept with it.
    pub(super) fn is_tag(&self) -> bool {
        self.source.len() > 1 && self.source.starts_with('<') || self.shown == "\n"
    }
}

/// How long the code, the tag or the comment is that `text` begins with, such as `#9829;`, `&nbsp;`, `&copy` or `<b>`.
/// Only Mermaid reads it. The engine shows it as it is.
fn foreign_len(text: &str) -> Option<usize> {
    let behind = &text[1..];
    if begins_code(behind) && !text.starts_with('<') {
        return Some(text.find(';')? + 1);
    }
    if text.starts_with('&') && !behind.starts_with('#') && begins_name(behind) {
        let rest = behind.trim_start_matches(|sign: char| sign.is_ascii_alphanumeric());
        return Some(text.len() - rest.strip_prefix(';').unwrap_or(rest).len());
    }
    if text.starts_with("<!--") {
        return Some(text.find("-->")? + "-->".len());
    }
    if !text.starts_with('<') || !begins_tag(behind) {
        return None;
    }
    let end = 1 + behind.find(['<', '>'])?;
    text[end..].starts_with('>').then_some(end + 1)
}

/// A part of the new text.
#[derive(Clone, Copy, Debug)]
pub(super) enum Part {
    /// The old sign with this number.
    Kept(usize),
    New(char),
}

/// What each of `signs` shows in a chart, as `joined` has it. That is nothing for the blanks at both ends and beside a
/// line break, and for the line breaks at the end.
pub(super) fn seen<'a>(signs: &'a [Sign<'_>]) -> Vec<&'a str> {
    let mut seen: Vec<&str> = signs.iter().map(|own| &*own.shown).collect();
    let (mut is_line_start, mut is_start) = (true, true);
    for (own, seen) in signs.iter().zip(&mut seen) {
        let is_break = own.shown == "\n";
        is_start &= own.is_blank() && !is_break;
        is_line_start = is_start || is_break || own.is_plain_blank() && is_line_start;
        if is_line_start && own.shown != "\n" {
            *seen = "";
        }
    }
    let (mut is_line_end, mut is_end) = (true, true);
    for (own, seen) in signs.iter().zip(&mut seen).rev() {
        is_end &= own.is_blank();
        is_line_end = own.is_plain_blank() && (is_line_end || own.shown == "\n");
        if is_end || is_line_end && own.shown != "\n" {
            *seen = "";
        }
    }
    seen
}

/// The new `text` as parts, with as much as possible of `signs`.
pub(super) fn aligned(text: &str, signs: &[Sign<'_>]) -> Vec<Part> {
    let seen = seen(signs);
    let mut middle = text;
    // Blanks that are not seen stay with what is before them at the start, and with what is behind them at the end. A line
    // break that is not seen is always at the end.
    let last = |kept: &[&str], count: usize| {
        let len = kept.iter().rposition(|own| !own.is_empty());
        len.map_or(count, |at| at + 1)
    };
    let mut start = 0;
    let is_at_end = |number: usize| seen[number].is_empty() && signs[number].shown == "\n";
    while let Some(rest) = seen.get(start).and_then(|own| middle.strip_prefix(own))
        && !is_at_end(start)
    {
        middle = rest;
        start += 1;
    }
    start = last(&seen[..start], start);
    let mut end = signs.len();
    while end > start
        && let Some(rest) = middle.strip_suffix(seen[end - 1])
    {
        middle = rest;
        end -= 1;
    }
    let first = seen[end..].iter().position(|own| !own.is_empty());
    end += first.unwrap_or(0);
    let mut parts: Vec<Part> = (0..start).map(Part::Kept).collect();
    add_common(&mut parts, middle, start, &seen[start..end]);
    parts.extend((end..signs.len()).map(Part::Kept));
    with_blanks(&parts, signs, &seen)
}

/// `parts` with the blanks that are not seen beside each line break that stays.
fn with_blanks(parts: &[Part], signs: &[Sign<'_>], seen: &[&str]) -> Vec<Part> {
    let is_blank = |number: &usize| seen[*number].is_empty() && signs[*number].shown != "\n";
    let mut all = Vec::with_capacity(parts.len());
    // The first of the signs that can still come.
    let mut next = 0;
    for &part in parts {
        let Part::Kept(number) = part else {
            all.push(part);
            continue;
        };
        if number < next {
            continue;
        }
        let (mut from, mut to) = (number, number + 1);
        if signs[number].shown == "\n" {
            from -= (next..number).rev().take_while(is_blank).count();
            to += (to..signs.len()).take_while(is_blank).count();
        }
        all.extend((from..to).map(Part::Kept));
        next = to;
    }
    all
}

/// Adds the parts of `text` with the longest common part with `seen`, the old signs from number `from` on.
fn add_common(parts: &mut Vec<Part>, text: &str, from: usize, seen: &[&str]) {
    let width = text.len() + 1;
    // The most bytes that can be kept of the signs from a number on, for the text from a place on.
    let mut most = vec![0_u32; (seen.len() + 1) * width];
    let kept = |most: &[u32], number: usize, at: usize| {
        let own = seen[number];
        let is_there = !own.is_empty() && text.as_bytes()[at..].starts_with(own.as_bytes());
        is_there.then(|| own.len() as u32 + most[(number + 1) * width + at + own.len()])
    };
    for number in (0..seen.len()).rev() {
        for at in (0..text.len()).rev() {
            let other = most[(number + 1) * width + at].max(most[number * width + at + 1]);
            most[number * width + at] = kept(&most, number, at).unwrap_or(0).max(other);
        }
    }
    let (mut number, mut at) = (0, 0);
    while let Some(sign) = text[at..].chars().next() {
        if number < seen.len() {
            let best = most[number * width + at];
            if kept(&most, number, at) == Some(best) {
                parts.push(Part::Kept(from + number));
                at += seen[number].len();
                number += 1;
                continue;
            }
            if best == most[(number + 1) * width + at] {
                number += 1;
                continue;
            }
        }
        parts.push(Part::New(sign));
        at += sign.len_utf8();
    }
}
