//! Finds plain web addresses, such as `https://a.b` and `www.a.b`, in the source of a paragraph, heading or table cell.
//! The rules are those of "Autolinks (extension)" in the GFM specification, with the differences that GitHub has.

use std::ops::Range;

use nagira_core::signs::is_word_sign;
use rune_markdown::{Event, Tag, TagEnd};

use crate::math::Leaf;
use crate::math::again::{FORMULA, Source};

const SCHEMES: [&str; 2] = ["http://", "https://"];
const WWW: &str = "www.";
/// The signs that an address does not end with. A full stop there ends the sentence.
const END_SIGNS: &str = "?!.,:*_~\"'\\";

/// A plain web address.
#[derive(Clone)]
pub(crate) struct WebAddress {
    /// Where it is in the source.
    pub(crate) range: Range<usize>,
    pub(crate) dest: String,
    /// Its text.
    pub(crate) shown: String,
}

/// Whether `written` can have an address at all.
pub(crate) fn may_have_address(written: &str) -> bool {
    written.contains("://") || written.contains(WWW)
}

/// The addresses in the texts of `leaf` that are in no link, image, code or HTML. In order.
pub(crate) fn web_addresses(source: &Source<'_>, leaf: &Leaf<'_>) -> Vec<WebAddress> {
    let mut found = Vec::new();
    let mut stops = stops(source, leaf).into_iter().peekable();
    let mut at = 0;
    for line in source.lines() {
        at = line.start.max(at);
        while let Some(stop) = stops.next_if(|stop| stop.start < line.end) {
            find(source, at..stop.start, line.start, &mut found);
            at = at.max(stop.end);
        }
        find(source, at..line.end, line.start, &mut found);
    }
    found
}

/// What an address in `leaf` ends at: the links, images, code, HTML, line breaks and names of formulas, in order
/// and apart.
fn stops(source: &Source<'_>, leaf: &Leaf<'_>) -> Vec<Range<usize>> {
    let mut stops = Vec::new();
    let mut depth = 0;
    for (event, range) in &leaf.events {
        let is_stop = match event {
            Event::Start(Tag::Link { .. } | Tag::Image { .. }) => {
                depth += 1;
                depth == 1
            }
            Event::End(TagEnd::Link | TagEnd::Image) => {
                depth -= 1;
                false
            }
            Event::Code(_) | Event::InlineHtml(_) | Event::SoftBreak | Event::HardBreak => {
                depth == 0
            }
            Event::Text(_) if depth == 0 => {
                let names = source.text[range.clone()].match_indices(FORMULA);
                stops.extend(names.map(|(at, name)| {
                    let start = range.start + at;
                    start..start + name.len()
                }));
                false
            }
            _ => false,
        };
        if is_stop {
            stops.push(range.clone());
        }
    }
    stops
}

/// Adds the addresses in `piece`, a part of the line whose text starts at `line`, to `found`.
fn find(source: &Source<'_>, piece: Range<usize>, line: usize, found: &mut Vec<WebAddress>) {
    let Some(text) = source.text.get(..piece.end) else {
        return;
    };
    let mut at = piece.start;
    while let Some(offset) = text.get(at..).and_then(|rest| rest.find(['h', 'H', 'w'])) {
        let start = at + offset;
        at = match address_at(text, start, line) {
            Ok(end) => {
                found.push(address(source, start..end));
                end
            }
            Err(next) => next,
        };
    }
}

/// Where the address that starts at `start` in `text` ends, or where to search on if there is none.
fn address_at(text: &str, start: usize, line: usize) -> Result<usize, usize> {
    let rest = &text[start..];
    let before = text[line..start].chars().next_back();
    let scheme = SCHEMES.iter().find(|scheme| {
        let own = rest.as_bytes().get(..scheme.len());
        own.is_some_and(|own| own.eq_ignore_ascii_case(scheme.as_bytes()))
    });
    let (prefix, can_start) = match scheme {
        Some(scheme) => (
            scheme.len(),
            !before.is_some_and(|c| c.is_ascii_alphabetic()),
        ),
        None if rest.starts_with(WWW) => {
            let can_start = before.is_none_or(|c| c.is_whitespace() || "*_~(".contains(c));
            (WWW.len(), can_start)
        }
        None => return Err(start + 1),
    };
    let site = &rest[prefix..];
    if !can_start || site.starts_with('.') {
        return Err(start + prefix);
    }
    let site = &site[..site.find(|c| !is_site_sign(c)).unwrap_or(site.len())];
    if !site.contains(is_word_sign) {
        return Err(start + prefix);
    }
    // The dot of `www.` itself does not count.
    let needs_dot = scheme.is_none();
    let site_start = start + if needs_dot { 0 } else { prefix };
    let site_end = start + prefix + site.len();
    let site = &text[site_start..site_end];

    let after = &text[site_end..];
    let signs = end_signs_len(after);
    let ends_in_site = after[signs..].chars().next().is_none_or(is_end);
    let own_site = if ends_in_site {
        site.trim_end_matches(['.', '_'])
    } else {
        site
    };
    let has_dot = !needs_dot || own_site[prefix..].trim_end_matches('.').contains('.');
    if !has_dot || own_site.rsplit('.').take(2).any(|part| part.contains('_')) {
        return Err(site_end);
    }
    if ends_in_site {
        return Ok(site_start + own_site.len());
    }
    Ok(start + without_end_signs(&text[start..site_end + whole_len(after)]).len())
}

fn is_site_sign(c: char) -> bool {
    is_word_sign(c) || "-._".contains(c)
}

/// Whether an address ends before `c`, if no `[` in it belongs to that.
fn is_end(c: char) -> bool {
    c.is_whitespace() || c == '<' || c == ']'
}

/// How long the signs at the start of `after` are that an address does not end with. There is no `(` before them.
fn end_signs_len(after: &str) -> usize {
    let mut len = 0;
    loop {
        let rest = &after[len..];
        len += match rest.chars().next() {
            Some(c) if c == ')' || END_SIGNS.contains(c) => 1,
            Some('&') => match entity_len(rest) {
                Some(entity) => entity,
                None => return len,
            },
            _ => return len,
        };
    }
}

/// How long the entity at the start of `text` is, such as `&amp;`. It need not be one that exists.
fn entity_len(text: &str) -> Option<usize> {
    let name = text.strip_prefix('&')?;
    let len = name.find(|c: char| !c.is_ascii_alphanumeric())?;
    (len > 0 && name[len..].starts_with(';')).then_some(len + 2)
}

/// How much of `after`, which follows a site, belongs to its address, with the signs at its end.
fn whole_len(after: &str) -> usize {
    let mut open = 0_usize;
    let end = after.find(|c| match c {
        '[' => {
            open += 1;
            false
        }
        ']' if open > 0 => {
            open -= 1;
            false
        }
        _ => is_end(c),
    });
    end.unwrap_or(after.len())
}

/// `address` without the signs at its end that belong to the text around it.
fn without_end_signs(address: &str) -> &str {
    let count = |sign: u8| address.bytes().filter(|&byte| byte == sign).count();
    let mut closed_too_often = count(b')').saturating_sub(count(b'('));
    let mut address = address;
    while let Some(last) = address.chars().next_back() {
        let len = match last {
            ')' if closed_too_often > 0 => {
                closed_too_often -= 1;
                1
            }
            ';' => match address.rfind('&') {
                Some(at) if entity_len(&address[at..]) == Some(address.len() - at) => {
                    address.len() - at
                }
                _ => break,
            },
            c if END_SIGNS.contains(c) => 1,
            _ => break,
        };
        address = &address[..address.len() - len];
    }
    address
}

/// The address at `range`.
fn address(source: &Source<'_>, range: Range<usize>) -> WebAddress {
    let shown = source.shown(range.clone()).replace("&amp;", "&");
    let dest = if shown.starts_with(WWW) {
        format!("http://{shown}")
    } else {
        shown.clone()
    };
    WebAddress { range, dest, shown }
}

#[cfg(test)]
pub(crate) mod tests;
