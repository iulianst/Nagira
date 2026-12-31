//! What a text of a chart shows.

/// The signs that are written in another way, and what they show.
const SIGNS: [(&str, char); 14] = [
    // A `\` that is safe before a line break in Mermaid. This longer way comes before the next one.
    ("#92;#8203;", '\\'),
    ("#92;", '\\'),
    ("#quot;", '"'),
    ("#59;", ';'),
    ("#35;", '#'),
    ("#apos;", '\''),
    ("&amp;", '&'),
    ("&lt;", '<'),
    ("&gt;", '>'),
    ("&quot;", '"'),
    ("&apos;", '\''),
    ("<br>", '\n'),
    ("<br/>", '\n'),
    ("<br />", '\n'),
];

/// Where a text is, for what a sign means there.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Site {
    /// Between the brackets of a box, or the bars behind an arrow.
    Marks,
    /// Between the marks of an arrow, as in `-- text -->`.
    Link,
    /// In `@{ }`, which is YAML for Mermaid.
    Settings,
}

impl Site {
    /// Whether the last of `count` signs `\` before an `n` makes it a line break. In a text with a formula they are TeX,
    /// as in `\neq`. YAML has made one of each two before Mermaid looks for a formula, and a line break of one that is left.
    pub(super) fn breaks_line(self, count: usize, has_formula: bool) -> bool {
        !has_formula || self == Self::Settings && count % 2 == 1
    }
}

/// Whether Mermaid reads a part of `text` as TeX: what is between two `$$`.
pub(super) fn has_formula(text: &str) -> bool {
    text.matches("$$").nth(1).is_some()
}

/// The text that `source` shows, with `\n` for a line break. `source` has its quotes, if there are any.
pub(super) fn shown(source: &str, site: Site) -> String {
    let source = source.trim();
    let quoted = source
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'));
    let text = without_backticks(quoted.unwrap_or(source).trim());
    let has_formula = has_formula(text);
    // YAML reads a `\` in quotes only.
    let site = quoted.map_or(Site::Marks, |_| site);
    let out = signs_of(text, quoted.is_some(), |count| {
        site.breaks_line(count, has_formula)
    });
    joined(out.lines())
}

/// Whether `sign` is a blank that shows nowhere beside a line break: a space, or a control sign such as a tab or U+0085. No
/// new text can have most of those, so one that showed would leave the text without edits.
pub(super) fn is_plain_blank(sign: char) -> bool {
    sign == ' ' || sign.is_whitespace() && sign.is_control()
}

/// The lines of a text as they show: without the blanks around each, and around the whole text without no-break and other
/// spaces too. Those show beside a line break, but not before the line breaks at the end.
pub(super) fn joined<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    let mut lines: Vec<&str> = lines
        .map(|line| line.trim_matches(is_plain_blank))
        .collect();
    if let Some(first) = lines.first_mut() {
        *first = first.trim_start();
    }
    for line in lines.iter_mut().rev() {
        *line = line.trim_end();
        if !line.is_empty() {
            break;
        }
    }
    lines.join("\n")
}

/// `text` with the sign that each code stands for, and its blanks as they are. `is_quoted` and `breaks_line` are for
/// [`push_backslashes`].
pub(super) fn signs_of(text: &str, is_quoted: bool, breaks_line: impl Fn(usize) -> bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['\\', '#', '&', '<']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        rest = if rest.starts_with('\\') {
            push_backslashes(&mut out, rest, is_quoted, &breaks_line)
        } else {
            push_sign(&mut out, rest)
        };
    }
    out.push_str(rest);
    out
}

/// Without the pair of backticks around a text with Markdown, whose other marks show.
pub(super) fn without_backticks(text: &str) -> &str {
    let inner = text.strip_prefix('`').and_then(|t| t.strip_suffix('`'));
    inner.filter(|inner| !inner.contains('`')).unwrap_or(text)
}

/// Adds the sign that `text` begins with, and gives what is behind it.
pub(super) fn push_sign<'a>(out: &mut String, text: &'a str) -> &'a str {
    for (written, sign) in SIGNS {
        let start = text.get(..written.len());
        // Only a line break can be in capital letters.
        let is_it = start.is_some_and(|start| match sign {
            '\n' => start.eq_ignore_ascii_case(written),
            _ => start == written,
        });
        if is_it {
            out.push(sign);
            return &text[written.len()..];
        }
    }
    // The four signs that this is called for are one byte long.
    out.push_str(&text[..1]);
    &text[1..]
}

/// Adds the `\` that `text` begins with, and gives what is behind them. Each one shows, but for that of a `\n`, which is
/// a line break if `breaks_line` says so for their number, and in quotes for one that only makes a `"` a sign of the text.
pub(super) fn push_backslashes<'a>(
    out: &mut String,
    text: &'a str,
    is_quoted: bool,
    breaks_line: impl Fn(usize) -> bool,
) -> &'a str {
    let rest = text.trim_start_matches('\\');
    let count = text.len() - rest.len();
    let is_break = rest.starts_with('n') && breaks_line(count);
    let is_before_quote = is_quoted && count % 2 == 1 && rest.starts_with('"');
    let shown = count - usize::from(is_break || is_before_quote);
    out.extend(std::iter::repeat_n('\\', shown));
    if is_break {
        out.push('\n');
        return &rest[1..];
    }
    rest
}

/// Whether `source` is a text with Markdown, which has a backtick at each of its quotes.
pub(super) fn is_markdown(source: &str) -> bool {
    let inner = source.strip_prefix("\"`");
    inner.is_some_and(|inner| inner.ends_with("`\""))
}
