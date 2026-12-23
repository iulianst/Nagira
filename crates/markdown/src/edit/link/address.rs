//! The address of a link, as it is written between its brackets.

use std::ops::Range;

use nagira_core::newline::is_break;

/// Where the address is in `close`, the end of an inline link from its `]` on, with the `<` and `>` around it.
/// `None` for the end of any other link.
pub(super) fn address_in(close: &str) -> Option<Range<usize>> {
    let mut at = close.find("](").filter(|&at| at == 0)? + 2;
    // The address can be on the next line, after the markers of the quotes around it.
    let mut is_new_line = false;
    for character in close[at..].chars() {
        is_new_line |= is_break(character);
        let is_marker = is_new_line && character == '>';
        if !(character.is_ascii_whitespace() || is_marker) {
            break;
        }
        at += character.len_utf8();
    }
    let is_in_brackets = close[at..].starts_with('<');
    let mut depth = 0;
    let mut is_escaped = false;
    for (index, character) in close[at..].char_indices().skip(usize::from(is_in_brackets)) {
        if is_escaped {
            is_escaped = false;
            continue;
        }
        match character {
            '\\' => is_escaped = true,
            '>' if is_in_brackets => return Some(at..at + index + 1),
            _ if is_in_brackets => {}
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            ')' => return Some(at..at + index),
            _ if character.is_ascii_whitespace() => return Some(at..at + index),
            _ => {}
        }
    }
    None
}

/// `address` as it is written in a link. One with spaces or brackets, or one that takes the place of an address
/// with them around it, is put in `<` and `>`.
pub(super) fn written(address: &str, is_in_brackets: bool) -> String {
    let needs_brackets = |character: char| {
        character.is_whitespace() || character.is_control() || "()<>".contains(character)
    };
    if is_in_brackets || address.contains(needs_brackets) {
        let address = address.replace('<', "%3C").replace('>', "%3E");
        format!("<{address}>")
    } else {
        address.to_owned()
    }
}

/// `address` with nothing in it that Markdown reads as an escape or an entity.
pub(super) fn without_escapes(address: &str) -> String {
    address.replace('\\', "%5C").replace('&', "&amp;")
}

/// Whether the address that Markdown reads, `found`, is `address`. The signs that cannot be written count as
/// their codes.
pub(super) fn is_same(found: &str, address: &str) -> bool {
    let coded = |address: &str| {
        let address = address.replace('<', "%3C").replace('>', "%3E");
        address.replace('\\', "%5C")
    };
    coded(found) == coded(address)
}
