//! The lines of a chart that count, and how the engine cuts them into statements.

use std::ops::Range;

use nagira_core::ByteRange;

use super::{Direction, Header};

/// A piece of the code, and the byte that it starts at.
#[derive(Clone, Copy, Debug)]
pub(super) struct Span<'a> {
    pub(super) text: &'a str,
    pub(super) start: usize,
}

impl Span<'_> {
    pub(super) fn range(self) -> ByteRange {
        ByteRange::new(self.start as u32, (self.start + self.text.len()) as u32)
    }

    /// These bytes of it.
    pub(super) fn part(self, range: Range<usize>) -> Self {
        Self {
            text: &self.text[range.clone()],
            start: self.start + range.start,
        }
    }

    /// All of it from byte `at` on.
    pub(super) fn from(self, at: usize) -> Self {
        self.part(at..self.text.len())
    }

    /// Without the spaces around it.
    pub(super) fn trimmed(self) -> Self {
        let start = self.text.len() - self.text.trim_start().len();
        self.part(start..start + self.text.trim().len())
    }

    /// Its first word, and what is behind the sign that ends it: a space or a `;`.
    fn first_word(self) -> (Self, Self) {
        let is_end = |char: char| char.is_whitespace() || char == ';';
        let end = self.text.find(is_end).unwrap_or(self.text.len());
        let sign = self.text[end..].chars().next().map_or(0, char::len_utf8);
        (self.part(0..end), self.from(end + sign))
    }
}

/// A line of the code.
pub(super) struct NumberedLine<'a> {
    /// Counted from 1.
    pub(super) number: u32,
    /// Without the spaces around it.
    pub(super) span: Span<'a>,
}

/// The header of a chart and the lines behind it. Blank lines, comments, init directives and front matter are left out.
/// Then the line of the directive or front matter that has no end, or that Mermaid takes out of lines which the engine
/// reads, if there is one, or that has a sign which cuts lines for Mermaid alone. What the engine skips behind it is left
/// out too.
pub(super) fn body(code: &str) -> (impl Iterator<Item = NumberedLine<'_>>, Option<u32>) {
    let (lines, mut unclosed) = without_comments(code);
    let mut lines = lines.into_iter().peekable();
    if let Some(first) = lines.next_if(|line| line.span.text == "---")
        && !lines.any(|line| line.span.text == "---")
    {
        unclosed = Some(first.number);
    }
    (lines, unclosed)
}

const DIRECTIVE_START: &str = "%%{";
const DIRECTIVE_END: &str = "}%%";

/// A line ends at the first two for some of Mermaid's rules, and the last one is a space there.
const ODD_SPACES: [char; 3] = ['\u{2028}', '\u{2029}', '\u{feff}'];

/// The lines that count, and the line of the first directive that hides one of them, is within one, has no end, or is
/// none for Mermaid. A line with one of [`ODD_SPACES`] counts like these.
fn without_comments(code: &str) -> (Vec<NumberedLine<'_>>, Option<u32>) {
    let mut lines = Vec::new();
    let mut start = 0;
    // The line of the directive that is open. The second one is not at the start of its line, as in a comment, where
    // only Mermaid sees it.
    let (mut directive, mut inner) = (None, None);
    let mut unclosed = None;
    for (number, text) in (1..).zip(crate::lines(code)) {
        let mut span = Span { text, start }.trimmed();
        start += text.len();
        let is_directive = directive.is_none() && span.text.starts_with(DIRECTIVE_START);
        if text.contains(ODD_SPACES)
            || is_directive && !is_read_to_end(&code[span.start + DIRECTIVE_START.len()..])
        {
            unclosed = unclosed.or(Some(number));
        }
        if directive.is_some() || span.text.starts_with(DIRECTIVE_START) {
            let Some(end) = span.text.find(DIRECTIVE_END) else {
                directive = directive.or(Some(number));
                continue;
            };
            directive = None;
            span = span.from(end + DIRECTIVE_END.len()).trimmed();
        }
        let before = inner;
        let last_start = span.text.rfind(DIRECTIVE_START);
        let last_end = span.text.rfind(DIRECTIVE_END);
        if last_start > last_end {
            inner = inner.or(Some(number));
        } else if last_end.is_some() {
            inner = None;
        }
        if span.text.starts_with("%%") {
            let is_open = !is_whole_comment(span.text);
            unclosed = unclosed.or(is_open.then_some(number));
        } else if !span.text.is_empty() {
            unclosed = unclosed.or(before).or(last_start.map(|_| number));
            lines.push(NumberedLine { number, span });
        }
    }
    (lines, unclosed.or(directive))
}

/// Whether a comment is one for Mermaid too, which first takes the directives out. One at its start has to be all of it,
/// and one that shares a `%` with it leaves the rest of the line.
fn is_whole_comment(text: &str) -> bool {
    match text.find(DIRECTIVE_START) {
        None => true,
        Some(0) => {
            let end = text.len() - DIRECTIVE_END.len();
            is_read_to_end(&text[DIRECTIVE_START.len()..]) && text.find(DIRECTIVE_END) == Some(end)
        }
        Some(at) => at > "%%".len(),
    }
}

/// Whether Mermaid takes out all of the directive with `text` behind its start. It has a name, and behind it either a
/// single word or something that begins with a sign.
fn is_read_to_end(text: &str) -> bool {
    let without_word = |text: &str| {
        let is_letter = |char: char| char.is_ascii_alphanumeric() || char == '_';
        text.trim_start_matches(is_letter).len()
    };
    let text = text.trim_start();
    let name = text.len() - without_word(text);
    let rest = text[name..].trim_start();
    let value = rest.strip_prefix(':').unwrap_or(rest).trim_start();
    let word = value.len() - without_word(value);
    name > 0 && (word == 0 || value[word..].trim_start().starts_with(DIRECTIVE_END))
}

/// The header in the first line, its direction if that is one, and what is behind it. `None` if it is no flowchart.
pub(super) fn header(line: Span<'_>) -> Option<(Header, Option<Direction>, Span<'_>)> {
    let (keyword, rest) = line.first_word();
    if !matches!(keyword.text, "graph" | "flowchart") {
        return None;
    }
    let (word, rest) = rest.trimmed().first_word();
    let header = Header {
        keyword: keyword.range(),
        direction: (!word.text.is_empty()).then(|| word.range()),
    };
    Some((header, Direction::named(word.text), rest))
}

/// The statements of a line: what is between each `;` outside quotes and brackets, without the spaces around it.
pub(super) fn statements(line: Span<'_>) -> Vec<Span<'_>> {
    let mut all = Vec::new();
    let mut start = 0;
    let (mut is_quoted, mut is_escaped, mut brackets) = (false, false, 0_usize);
    for (at, char) in line.text.char_indices() {
        if is_escaped {
            is_escaped = false;
            continue;
        }
        match char {
            '\\' if is_quoted => is_escaped = true,
            '"' => is_quoted = !is_quoted,
            _ if is_quoted => {}
            '[' | '(' | '{' => brackets += 1,
            ']' | ')' | '}' => brackets = brackets.saturating_sub(1),
            ';' if brackets == 0 && !ends_with_sign(&line.text[start..at]) => {
                all.push(line.part(start..at));
                start = at + 1;
            }
            _ => {}
        }
    }
    all.push(line.from(start));
    let trimmed = all.into_iter().map(Span::trimmed);
    trimmed.filter(|own| is_statement(own.text)).collect()
}

/// Whether anything is read in `text`, the trimmed text between two `;`.
fn is_statement(text: &str) -> bool {
    !text.is_empty() && !text.starts_with("%%")
}

/// Whether the `;` behind `text` belongs to a sign, such as `&amp;` or `#92;`, and ends no statement.
fn ends_with_sign(text: &str) -> bool {
    const NAMED: [&str; 7] = ["&amp", "&lt", "&gt", "&quot", "&apos", "#quot", "#apos"];
    if NAMED.iter().any(|sign| has_suffix(text, sign)) {
        return true;
    }
    let before = text.trim_end_matches(|char: char| char.is_ascii_digit());
    let digits = text.len() - before.len();
    let Some(before) = before.strip_suffix('#') else {
        return false;
    };
    let can_be_color = matches!(digits, 3 | 4 | 6) && ends_with_color_property(before);
    (1..=6).contains(&digits) && !can_be_color && !is_style(text)
}

/// Whether `text` ends with `suffix`, in small or capital letters.
fn has_suffix(text: &str, suffix: &str) -> bool {
    let start = text.len().checked_sub(suffix.len());
    let end = start.and_then(|start| text.get(start..));
    end.is_some_and(|end| end.eq_ignore_ascii_case(suffix))
}

/// Whether a color comes next, as behind `fill:`.
fn ends_with_color_property(text: &str) -> bool {
    const PROPERTIES: [&str; 5] = ["fill", "stroke", "color", "background", "background-color"];
    let Some(text) = text.trim_end().strip_suffix(':').map(str::trim_end) else {
        return false;
    };
    let is_in_word = |char: char| char.is_alphanumeric() || matches!(char, '_' | '-');
    PROPERTIES.iter().any(|property| {
        has_suffix(text, property) && !text[..text.len() - property.len()].ends_with(is_in_word)
    })
}

/// Whether the statement sets colors, where `#333` is one.
fn is_style(text: &str) -> bool {
    let text = text.trim_start();
    ["style", "classdef", "linkstyle"].iter().any(|keyword| {
        let start = text.get(..keyword.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(keyword))
            && text[keyword.len()..].starts_with(char::is_whitespace)
    })
}

/// The first word of a statement, up to a space or a `:`.
pub(super) fn keyword(statement: &str) -> &str {
    let is_end = |char: char| char.is_whitespace() || char == ':';
    statement.split(is_end).next().unwrap_or_default()
}

/// How long the quoted text is that a text begins with, with its quotes. `None` if it has no end.
pub(super) type QuoteLen = fn(&str) -> Option<usize>;

/// Where `closer` is in `text`, but not in quotes. Each `nested` needs a `closer` of its own.
pub(super) fn close(
    text: &str,
    nested: Option<&str>,
    closer: &str,
    quote: QuoteLen,
) -> Option<usize> {
    let mut at = 0;
    let mut depth = 0_usize;
    while let Some(char) = text[at..].chars().next() {
        let rest = &text[at..];
        at += if char == '"' {
            quote(rest)?
        } else if rest.starts_with(closer) {
            if depth == 0 {
                return Some(at);
            }
            depth -= 1;
            closer.len()
        } else {
            depth += usize::from(nested.is_some_and(|nested| rest.starts_with(nested)));
            char.len_utf8()
        };
    }
    None
}
