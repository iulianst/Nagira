//! Documents with formulas in place of code, and formulas without the signs that an edit can change.

#![allow(dead_code, reason = "each test program uses only a part")]

use nagira_markdown::{InlineKind, inlines, split};

/// `text` with the language `math` for the closed code of [`super::common::nested`].
pub fn with_math(text: &str) -> String {
    let text = text.replace("~~~ rs", "~~~ math");
    let mut out = String::new();
    let mut parts = text.split("```").peekable();
    while let Some(part) = parts.next() {
        out.push_str(part);
        if let Some(next) = parts.peek() {
            let code = next.trim_start_matches(['\r', '\n', ' ', '\t', '>']);
            let is_opening = next.starts_with(['\r', '\n']) && code.starts_with("code");
            out.push_str(if is_opening { "```math" } else { "```" });
        }
    }
    out
}

/// `text` with `$` around each formula of a paragraph or heading, and only the letters of its TeX. An edit beside one can
/// change its signs.
pub fn with_plain_formulas(text: &str) -> String {
    let split = split(text);
    let mut out = String::new();
    let mut at = 0;
    let found = |piece| inlines(text, piece, &split.definitions);
    for inline in split.pieces.iter().flat_map(found) {
        if let InlineKind::Math { tex, .. } = inline.kind {
            out.push_str(&text[at..inline.range.start as usize]);
            out.push('$');
            out.extend(tex.chars().filter(|c| c.is_alphanumeric()));
            out.push('$');
            at = inline.range.end as usize;
        }
    }
    out.push_str(&text[at..]);
    out
}
