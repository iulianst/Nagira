//! How a new text is written in the place of an old one.
//!
//! The parts of the old text that stay in the new one keep their bytes. They can mean more than the engine shows: for
//! Mermaid `&nbsp;` is a blank and `<b>` a tag, and nobody sees that they are gone. All else is written so that it means
//! nothing but itself.

mod backslash;
mod old;

use std::borrow::Cow;
use std::ops::Range;

use crate::flowchart::label::{Site, has_formula, without_backticks};
use old::{Part, Reading, Sign, aligned, seen};

/// The text that is in the place of the new one.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Old<'a> {
    /// With its quotes.
    pub(super) source: &'a str,
    /// Its first and last sign are quote marks around it.
    pub(super) is_quoted: bool,
    /// There is a blank before it, or before the marks of its arrow, which stays if the new text has no quotes.
    pub(super) is_apart: bool,
    /// The rest of the code behind it, up to a blank or a quote mark.
    pub(super) behind: &'a str,
}

impl<'a> Old<'a> {
    /// The text `source`, with what is before and behind it in the code.
    pub(super) fn new([before, source, behind]: [&'a str; 3]) -> Self {
        let end = behind.find(|sign| is_blank(sign) || sign == '"');
        Self {
            source,
            is_quoted: is_quoted(source),
            is_apart: before.ends_with(is_blank),
            behind: &behind[..end.unwrap_or(behind.len())],
        }
    }

    /// The text without its quotes, and without a pair of backticks, which does not show. Those are before and behind it.
    fn inner(self) -> [&'a str; 3] {
        let quoted = self.source.get(1..self.source.len().saturating_sub(1));
        let text = quoted.filter(|_| self.is_quoted).unwrap_or(self.source);
        let trimmed = text.trim();
        let inner = without_backticks(trimmed);
        if inner.len() == trimmed.len() {
            return ["", text, ""];
        }
        let start = text.len() - text.trim_start().len() + 1;
        let (before, rest) = text.split_at(start);
        let (inner, behind) = rest.split_at(inner.len());
        [before, inner, behind]
    }
}

/// Whether the first and the last sign of `source` are quote marks around it.
pub(super) fn is_quoted(source: &str) -> bool {
    source.len() > 1 && source.starts_with('"') && source.ends_with('"')
}

/// How an empty text is written.
const EMPTY: &str = "\" \"";

/// The ways to write `text`, the best first: as it is if that is safe, else in quotes, else with each `\` as a code, since
/// one can be a part of what Mermaid takes for an open comment. It has `\n` for a line break, which
/// becomes `line_break`. Quotes and the marks for Markdown stay. There can be no way.
pub(super) fn written(text: &str, old: Old<'_>, site: Site, line_break: &str) -> Vec<String> {
    if text.is_empty() {
        return vec![EMPTY.to_owned()];
    }
    let [before, inner, behind] = match old.source {
        // An empty text, as above.
        EMPTY => [""; 3],
        _ => old.inner(),
    };
    let reading = Reading {
        is_quoted: old.is_quoted,
        // YAML reads a `\` in quotes only.
        site: if old.is_quoted { site } else { Site::Marks },
        has_formula: has_formula(inner),
    };
    let signs = reading.signs(inner);
    let new = New {
        text,
        parts: aligned(text, &signs),
        formulas: formulas(text),
        old: inner,
        was_quoted: old.is_quoted,
        signs,
        site,
        line_break,
    };
    let joined = |pieces: Vec<Piece<'_>>| -> String {
        let sources = pieces.iter().map(|own| &*own.source);
        sources.collect()
    };
    let bare = (!old.is_quoted).then(|| new.pieces(behind, true)).flatten();
    let bare = bare.filter(|pieces| new.is_plain(pieces));
    let bare = bare.map(|pieces| format!("{before}{}{behind}", joined(pieces)));
    let names_an_arrow = |text: &str| names_an_arrow(&format!("{text}{}", old.behind));
    let bare = bare.filter(|bare| old.is_apart || !names_an_arrow(bare) || names_an_arrow(inner));
    // For Mermaid a backtick behind the quote mark begins a text with Markdown, and the next one ends it. A pair without
    // quotes would turn into that, so it goes.
    let [before, behind] = if old.is_quoted {
        [before, behind]
    } else {
        [""; 2]
    };
    let is_open = text.starts_with('`') || !before.is_empty() && text.contains('`');
    let end = format!("{behind}\"");
    let quoted = |keeps_backslashes| {
        let joined = joined(new.pieces(&end, keeps_backslashes)?);
        let is_safe = !is_open && !joined.contains('"');
        is_safe.then(|| format!("\"{before}{joined}{end}"))
    };
    let mut ways: Vec<String> = bare.into_iter().chain(quoted(true)).collect();
    ways.extend(quoted(false).filter(|_| new.has_backslash()));
    ways
}

/// Whether Mermaid takes what is before an `@` in `text`, with the marks around the text, for the name of an arrow, as in
/// `e1@-->`. With a blank before it, which can also be before the text, or in quotes, it does not. `@{` is another mark.
fn names_an_arrow(text: &str) -> bool {
    let mut names = text.match_indices('@');
    let name = names.find(|(at, _)| !text[at + 1..].starts_with(['{', '"']));
    name.is_some_and(|(at, _)| !text[..at].contains(is_blank))
}

/// Whether `sign` is a blank for Mermaid. The next line (U+0085) is none in JavaScript.
pub(super) fn is_blank(sign: char) -> bool {
    sign.is_whitespace() && sign != '\u{85}'
}

/// How long the formula is that `text` begins with, with its marks.
fn formula_len(text: &str) -> Option<usize> {
    let inner = text.strip_prefix("$$")?;
    Some(inner.find("$$")? + 2 * "$$".len())
}

/// The formulas of the new text, with their marks.
fn formulas(text: &str) -> Vec<Range<usize>> {
    let mut all = Vec::new();
    let mut start = 0;
    // One over two lines would have the line break in it.
    for line in text.split('\n') {
        let mut at = 0;
        while let Some(before) = line[at..].find("$$") {
            let from = at + before;
            let Some(len) = formula_len(&line[from..]) else {
                break;
            };
            all.push(start + from..start + from + len);
            at = from + len;
        }
        start += line.len() + 1;
    }
    all
}

/// How many formulas of `text` have a `$` in them or right behind them that is an error in TeX. Mermaid draws nothing of the
/// chart then.
fn unclear(text: &str) -> usize {
    let formulas = formulas(text).into_iter();
    formulas
        .filter(|own| {
            let tex = &text[own.start + 2..own.end - 2];
            has_bare_dollar(tex) || text[own.end..].starts_with('$')
        })
        .count()
}

/// Whether `tex` has a `$` that is not `\$`, and not in braces, where it can begin a formula in a text.
fn has_bare_dollar(tex: &str) -> bool {
    let mut depth = 0_usize;
    let mut signs = tex.chars();
    while let Some(sign) = signs.next() {
        match sign {
            '\\' => {
                signs.next();
            }
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            '$' if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

/// A new text that is about to be written.
struct New<'a> {
    text: &'a str,
    parts: Vec<Part>,
    formulas: Vec<Range<usize>>,
    /// The old text, without its marks.
    old: &'a str,
    was_quoted: bool,
    signs: Vec<Sign<'a>>,
    site: Site,
    line_break: &'a str,
}

/// How a part of the text is written.
struct Piece<'a> {
    /// `None` for a formula that is written anew.
    part: Option<Part>,
    source: Cow<'a, str>,
    /// It is the source of the old sign, or the new sign itself.
    is_same: bool,
}

impl<'a> New<'a> {
    /// The text before `end`, which has the quote mark if there is one. `None` if a formula in it has something that cannot
    /// be there, or if one more has a `$` that is an error. A `\` that is as it was stays so where it can if
    /// `keeps_backslashes` says so.
    fn pieces(&self, end_mark: &str, keeps_backslashes: bool) -> Option<Vec<Piece<'a>>> {
        let seen = seen(&self.signs);
        // One that was there stays.
        if unclear(self.text) > unclear(&seen.concat()) {
            return None;
        }
        // With a tag in the text, Mermaid turns some codes into their signs before it looks for line breaks and formulas.
        let has_tag = self.parts.iter().any(|&part| match part {
            Part::Kept(number) => self.signs[number].is_tag(),
            Part::New(sign) => sign == '\n',
        });
        let mut formulas = &self.formulas[..];
        let mut pieces = Vec::new();
        // What is behind a sign decides what it means, so the last one is first.
        let mut behind = String::new();
        let mut end = self.text.len();
        let mut parts = self.parts.iter().rev().copied();
        while let Some(part) = parts.next() {
            let len = |part: Part| match part {
                Part::Kept(number) => seen[number].len(),
                Part::New(sign) => sign.len_utf8(),
            };
            let mut start = end - len(part);
            let next = pieces.last();
            let stays = keeps_backslashes
                && self
                    .bare_backslash(part)
                    .is_some_and(|number| self.backslash_stays(number, next, &behind, end_mark));
            let piece = match formulas.split_last() {
                Some((own, others)) if start < own.end && start < end => {
                    let is_whole = start == own.start;
                    while start > own.start {
                        start -= len(parts.next()?);
                    }
                    if end != own.end || start != own.start {
                        return None;
                    }
                    formulas = others;
                    self.formula(own.clone(), part, is_whole, has_tag)?
                }
                _ => match part {
                    Part::Kept(number) if stays => Piece {
                        part: Some(part),
                        source: self.signs[number].source.into(),
                        is_same: true,
                    },
                    _ => self.piece(part, &behind, has_tag)?,
                },
            };
            behind.insert_str(0, &piece.source);
            pieces.push(piece);
            end = start;
        }
        pieces.reverse();
        Some(pieces)
    }

    /// The formula at `range`. It is `part` if that is all of it.
    fn formula(
        &self,
        range: Range<usize>,
        part: Part,
        is_whole: bool,
        has_tag: bool,
    ) -> Option<Piece<'a>> {
        let can_be = |text: &str, has_tag| can_be_tex(&text[2..text.len() - 2], self.site, has_tag);
        if is_whole && let Part::Kept(number) = part {
            let source = self.signs[number].source;
            // One that stays in the same surroundings stays as it is, whatever is in it.
            let is_as_before = !has_tag || self.signs.iter().any(Sign::is_tag);
            let stays = self.was_quoted && is_as_before || can_be(source, has_tag);
            return stays.then_some(Piece {
                part: Some(part),
                source: source.into(),
                is_same: true,
            });
        }
        let source = &self.text[range];
        // To Mermaid a `<` that is no tag is the same here. It was there, since a new one is written as a code.
        let has_tag = has_tag
            || self.parts.iter().any(
                |&part| matches!(part, Part::Kept(number) if self.signs[number].source == "<"),
            );
        can_be(source, has_tag).then_some(Piece {
            part: None,
            source: source.into(),
            is_same: false,
        })
    }

    /// How `part` is written before `behind`.
    fn piece(&self, part: Part, behind: &str, has_tag: bool) -> Option<Piece<'a>> {
        let backslash = if has_tag { "#92;#8203;" } else { "#92;" };
        let (is_same, source) = match part {
            Part::New(sign) => {
                let source = self.sign(sign, behind, backslash);
                (sign == '\n' || source.chars().eq([sign]), source)
            }
            Part::Kept(number) => {
                let own = &self.signs[number];
                if self.stays(own, behind, backslash) {
                    // YAML would read a `\` that comes into quotes.
                    if self.site == Site::Settings && !self.was_quoted && own.source.contains('\\')
                    {
                        return None;
                    }
                    (true, own.source.into())
                } else {
                    let mut shown = own.shown.chars();
                    let first = shown.next()?;
                    let behind = format!("{}{behind}", shown.as_str());
                    let first = self.sign(first, &behind, backslash);
                    (false, format!("{first}{}", shown.as_str()).into())
                }
            }
        };
        Some(Piece {
            part: Some(part),
            source,
            is_same,
        })
    }

    /// A new `sign` before `behind`, so that it means nothing else.
    fn sign(&self, sign: char, behind: &str, backslash: &'static str) -> Cow<'a, str> {
        match sign {
            '\n' => self.line_break.into(),
            '\\' => backslash.into(),
            '"' => "#quot;".into(),
            '<' => "&lt;".into(),
            '#' if begins_code(behind) => "#35;".into(),
            '&' if begins_name(behind) => "&amp;".into(),
            _ => sign.to_string().into(),
        }
    }

    /// Whether the source of `own` still means the same before `behind`.
    fn stays(&self, own: &Sign<'_>, behind: &str, backslash: &str) -> bool {
        let old_behind = &self.old[own.at + own.source.len()..];
        let is_name = own.source.starts_with(['#', '&']) && !own.source.ends_with(';');
        match &*own.shown {
            // In this Mermaid a single one stays, but others drop it or read it with the next letter.
            "\\" if own.source == "#92;" => backslash == "#92;" || !behind.starts_with('n'),
            "\\" => own.source.ends_with("#8203;"),
            // In a text with a formula it is none, but for one that YAML reads first. It does so in quotes only.
            "\n" if own.source.starts_with('\\') => match self.site {
                Site::Settings => self.was_quoted,
                Site::Marks | Site::Link => !has_formula(self.text),
            },
            "\"" => own.source.len() > "\\\"".len(),
            "<" => own.source.len() > 1 || !begins_tag(behind) || tag(behind) == tag(old_behind),
            _ if !is_name || name(behind) == name(old_behind) => true,
            "#" => !begins_code(behind),
            "&" => !begins_name(behind),
            // `&copy` ends where no letter comes.
            _ => !behind.starts_with(|sign: char| sign.is_ascii_alphanumeric() || sign == ';'),
        }
    }

    /// Whether the text means the same without quotes, for Mermaid and for the engine. What was there without quotes can
    /// stay, and of the new signs only those that were seen to be safe are.
    fn is_plain(&self, pieces: &[Piece<'_>]) -> bool {
        let is_known = |piece: &Piece<'_>| {
            let own = &*piece.source;
            piece.is_same
                && match piece.part {
                    Some(Part::Kept(number)) => {
                        let sign = &self.signs[number];
                        let has_marks = own.contains(['(', ')', '[', ']', '{', '}', '|', '"']);
                        !has_marks || sign.is_tag()
                    }
                    // Between the marks of an arrow Mermaid takes some dots for their end.
                    Some(Part::New('.')) => self.site != Site::Link,
                    Some(Part::New(sign)) => {
                        sign == '\n' || is_harmless(sign) || SINGLE.contains(&sign)
                    }
                    None => false,
                }
        };
        // Two signs next to each other can mean something, but not if they were there.
        let is_beside = |pair: &[Piece<'_>]| {
            let numbers = [pair[0].part, pair[1].part];
            matches!(numbers, [Some(Part::Kept(a)), Some(Part::Kept(b))] if a + 1 == b)
        };
        let is_apart = |pair: &[Piece<'_>]| {
            is_beside(pair) || self.is_harmless_end(&pair[0]) || self.is_harmless_start(&pair[1])
        };
        let is_first = |piece: &Piece<'_>| matches!(piece.part, Some(Part::Kept(0)));
        let last = self.signs.len();
        let is_last =
            |piece: &Piece<'_>| matches!(piece.part, Some(Part::Kept(own)) if own + 1 == last);
        let is_lone = |piece: &Piece<'_>| matches!(&*piece.source, ":" | "." | "%");
        self.site != Site::Settings
            && (!has_end(self.text) || has_end(self.old))
            && pieces.iter().all(is_known)
            && pieces.windows(2).all(is_apart)
            && pieces
                .first()
                .is_none_or(|own| is_first(own) || is_lone(own) || self.is_harmless_start(own))
            && pieces
                .last()
                .is_none_or(|own| is_last(own) || is_lone(own) || self.is_harmless_end(own))
    }

    fn is_harmless_start(&self, piece: &Piece<'_>) -> bool {
        self.is_settled(piece) || piece.source.starts_with(is_harmless)
    }

    fn is_harmless_end(&self, piece: &Piece<'_>) -> bool {
        self.is_settled(piece) || piece.source.ends_with(is_harmless)
    }

    /// Whether `piece` is a line break, or was there without quotes and is safe beside all that can be there.
    fn is_settled(&self, piece: &Piece<'_>) -> bool {
        match piece.part {
            Some(Part::Kept(number)) => {
                self.signs[number].shown == "\n" || piece.source.starts_with(SETTLED)
            }
            Some(Part::New(sign)) => sign == '\n',
            None => false,
        }
    }
}

/// They are safe alone without quotes, but not two of them.
const SINGLE: [char; 5] = ['-', '/', ':', '.', '%'];

/// Signs, and the first ones of tags, codes and formulas, that are safe without quotes where they were without them. With
/// Mermaid 12.2.0 each was seen at both ends of a text and beside each other, in all shapes and arrows.
const SETTLED: [char; 11] = ['=', '*', '$', '&', '~', '^', '#', ';', '<', '>', '\\'];

/// Whether `sign` is safe without quotes, whatever is beside it.
fn is_harmless(sign: char) -> bool {
    let is_letter = if sign.is_ascii() {
        sign.is_ascii_alphanumeric()
    } else {
        !sign.is_whitespace() && !sign.is_control()
    };
    is_letter || matches!(sign, ' ' | ',' | '!' | '?' | '\'' | '+' | '_' | '`')
}

/// Whether Mermaid gives `text`, between two `$$`, to TeX as it is. There is no other way to write a sign there. With a
/// tag in the label, such as a line break, it turns an `&` and a `>` into their codes first, which are errors in TeX.
fn can_be_tex(text: &str, site: Site, has_tag: bool) -> bool {
    let unsafe_signs: &[char] = if has_tag {
        &['"', '<', '&', '>']
    } else {
        &['"', '<']
    };
    let mut codes = text.match_indices('#').map(|(at, _)| &text[at + 1..]);
    // YAML makes one `\` of two, and something else of a single one.
    let mut backslashes = text.split(|sign| sign != '\\').map(str::len);
    !text.contains(unsafe_signs)
        && !codes.any(begins_code)
        && (site != Site::Settings || backslashes.all(|count| count % 2 == 0))
}

/// Whether `text`, behind a `#`, is a code for Mermaid: a word and a `;`.
fn begins_code(text: &str) -> bool {
    let rest = text.trim_start_matches(|sign: char| sign.is_ascii_alphanumeric() || sign == '_');
    rest.len() < text.len() && rest.starts_with(';')
}

/// Whether `text`, behind an `&`, can be the name of a sign in HTML. Some need no `;`, but none has only one letter.
fn begins_name(text: &str) -> bool {
    let is_letter = |sign: &char| sign.is_ascii_alphanumeric();
    text.starts_with('#') || text.chars().take_while(is_letter).nth(1).is_some()
}

/// Whether `text`, behind a `<`, can be a tag or a comment.
fn begins_tag(text: &str) -> bool {
    text.starts_with(|sign: char| sign.is_ascii_alphabetic() || matches!(sign, '/' | '!' | '?'))
}

/// All of `text`, behind a `<`, that can belong to the tag or the comment which the two begin.
fn tag(text: &str) -> &str {
    let end = if text.starts_with("!--") {
        text.find("-->").map(|at| at + "-->".len())
    } else {
        text.find(['<', '>']).map(|at| at + 1)
    };
    end.map_or(text, |end| &text[..end])
}

/// Whether `text` has the word `end`, which ends a subgraph.
fn has_end(text: &str) -> bool {
    let mut words = text.split(|sign: char| !sign.is_alphanumeric());
    words.any(|word| word.eq_ignore_ascii_case("end"))
}

/// All of `text` that can belong to a code or a name that begins before it.
fn name(text: &str) -> &str {
    let is_end = |sign: char| !sign.is_ascii_alphanumeric() && sign != '_' && sign != '#';
    let end = text.find(is_end).map(|at| at + 1);
    end.and_then(|end| text.get(..end)).unwrap_or(text)
}
